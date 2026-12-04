//! Sound shaping between the decoder and the speakers: channel matching, a speed change that
//! keeps voices at their own pitch (WSOLA: overlap-add with a short search for the best fit),
//! and a sample-rate converter.

/// Turns `src_ch`-channel interleaved samples into `out_ch` channels.
pub fn map_channels(input: &[f32], src_ch: usize, out_ch: usize, out: &mut Vec<f32>) {
    out.clear();
    if src_ch == 0 || out_ch == 0 {
        return;
    }
    let frames = input.len() / src_ch;
    out.reserve(frames * out_ch);
    for f in 0..frames {
        let s = &input[f * src_ch..f * src_ch + src_ch];
        let (l, r) = if src_ch == 1 { (s[0], s[0]) } else { (s[0], s[1]) };
        match out_ch {
            1 => out.push((l + r) * 0.5),
            _ => {
                out.push(l);
                out.push(r);
                out.extend(std::iter::repeat_n(0.0, out_ch - 2));
            }
        }
    }
}

/// Changes speed without changing pitch. Speed 1.0 passes sound through untouched.
pub struct Stretch {
    ch: usize,
    w: usize,
    hs: usize,
    search: usize,
    window: Vec<f32>,
    input: Vec<f32>,
    /// Absolute source frame of `input[0]`.
    base: u64,
    /// Ideal analysis position, in frames from `input[0]`.
    pos: f64,
    prev: Option<usize>,
    tail: Vec<f32>,
    active: bool,
}

impl Stretch {
    pub fn new(rate: u32, ch: usize) -> Self {
        let w = ((rate as f64 * 0.03) as usize).max(64) & !1;
        let hs = w / 2;
        let search = (rate as f64 * 0.012) as usize;
        let window = (0..w)
            .map(|i| {
                let x = std::f32::consts::PI * 2.0 * i as f32 / w as f32;
                0.5 - 0.5 * x.cos()
            })
            .collect();
        Self { ch, w, hs, search, window, input: Vec::new(), base: 0, pos: 0.0, prev: None, tail: vec![0.0; hs * ch], active: false }
    }

    /// Starts over at absolute source frame `frame` (after a seek or a new item).
    pub fn reset(&mut self, frame: u64) {
        self.input.clear();
        self.base = frame;
        self.pos = 0.0;
        self.prev = None;
        self.tail.iter_mut().for_each(|v| *v = 0.0);
        self.active = false;
    }

    fn frames(&self) -> usize {
        self.input.len() / self.ch
    }

    fn mono(&self, at: usize, i: usize) -> f32 {
        let s = (at + i) * self.ch;
        if self.ch == 1 { self.input[s] } else { self.input[s] + self.input[s + 1] }
    }

    fn corr(&self, a: usize, b: usize, step: usize) -> f32 {
        let mut acc = 0.0;
        let mut i = 0;
        while i < self.hs {
            acc += self.mono(a, i) * self.mono(b, i);
            i += step;
        }
        acc
    }

    /// Feeds decoded frames in and appends what's ready to `out`. Returns the absolute source
    /// frame the first appended frame stands for.
    pub fn process(&mut self, chunk: &[f32], speed: f32, out: &mut Vec<f32>) -> u64 {
        if (speed - 1.0).abs() < 0.01 && !self.active {
            let start = self.base;
            self.base += (chunk.len() / self.ch) as u64;
            out.extend_from_slice(chunk);
            return start;
        }
        if !self.active {
            self.active = true;
            self.pos = 0.0;
            self.prev = None;
        }
        self.input.extend_from_slice(chunk);
        let speed = speed.clamp(0.5, 3.0) as f64;
        let first = self.base + self.pos as u64;
        let (w, hs, ch, search) = (self.w, self.hs, self.ch, self.search);
        loop {
            let p = self.pos.round() as usize;
            let need = (p + search + w).max(self.prev.map(|q| q + hs + w).unwrap_or(0));
            if self.frames() < need {
                break;
            }
            let start = match self.prev {
                None => p,
                Some(q) => {
                    let target = q + hs;
                    let lo = p.saturating_sub(search);
                    let hi = p + search;
                    let mut best = (p, f32::MIN);
                    let mut d = lo;
                    while d <= hi {
                        let c = self.corr(d, target, 4);
                        if c > best.1 {
                            best = (d, c);
                        }
                        d += 3;
                    }
                    let (mut b, mut bc) = best;
                    for d in best.0.saturating_sub(2)..=(best.0 + 2).min(hi) {
                        let c = self.corr(d, target, 2);
                        if c > bc {
                            bc = c;
                            b = d;
                        }
                    }
                    b
                }
            };
            for i in 0..hs {
                for c in 0..ch {
                    out.push(self.tail[i * ch + c] + self.input[(start + i) * ch + c] * self.window[i]);
                }
            }
            for i in 0..hs {
                for c in 0..ch {
                    self.tail[i * ch + c] = self.input[(start + hs + i) * ch + c] * self.window[hs + i];
                }
            }
            self.prev = Some(start);
            self.pos += hs as f64 * speed;
            // Let go of input nothing will look at again.
            let keep_from = start.min((self.pos as usize).saturating_sub(search));
            if keep_from > w * 4 {
                self.input.drain(..keep_from * ch);
                self.base += keep_from as u64;
                self.pos -= keep_from as f64;
                self.prev = Some(start - keep_from);
            }
        }
        first
    }
}

/// A simple streaming sample-rate converter (linear between neighbouring samples), good enough
/// for speech and music at common rates.
pub struct Resampler {
    ch: usize,
    ratio: f64,
    frac: f64,
    last: Vec<f32>,
    primed: bool,
}

impl Resampler {
    pub fn new(from: u32, to: u32, ch: usize) -> Self {
        Self { ch, ratio: from as f64 / to as f64, frac: 0.0, last: vec![0.0; ch], primed: false }
    }

    pub fn passthrough(&self) -> bool {
        (self.ratio - 1.0).abs() < 1e-9
    }

    pub fn reset(&mut self) {
        self.frac = 0.0;
        self.primed = false;
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.passthrough() {
            out.extend_from_slice(input);
            return;
        }
        let ch = self.ch;
        let frames = input.len() / ch;
        if frames == 0 {
            return;
        }
        if !self.primed {
            self.last.copy_from_slice(&input[..ch]);
            self.primed = true;
        }
        // Position runs over a virtual signal [last, input...], index 0 = last.
        let at = |i: usize, c: usize, last: &[f32]| if i == 0 { last[c] } else { input[(i - 1) * ch + c] };
        let mut t = self.frac;
        while t < frames as f64 {
            let i = t as usize;
            let f = (t - i as f64) as f32;
            for c in 0..ch {
                let a = at(i, c, &self.last);
                let b = at(i + 1, c, &self.last);
                out.push(a + (b - a) * f);
            }
            t += self.ratio;
        }
        self.frac = t - frames as f64;
        self.last.copy_from_slice(&input[(frames - 1) * ch..frames * ch]);
    }
}
