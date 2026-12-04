//! Finch's player: one sound output for the life of the app, and a decoding thread per item.
//!
//! The UI talks to [`Player`] and reads [`Player::status`] each frame. Nothing here blocks the
//! caller: opening addresses, decoding and seeking all happen on the decoding thread.

mod dsp;
mod hls;
mod source;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase};

pub use source::{USER_AGENT, agent};

/// What the player is doing, for the UI.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    Loading,
    Playing,
    Paused,
    Ended,
    Error(String),
}

#[derive(Clone, Debug)]
pub struct Status {
    pub state: State,
    /// Seconds into the item.
    pub position: f64,
    /// Length in seconds when the file says (0 when unknown or live).
    pub duration: f64,
    /// Waiting for the network with nothing left to play.
    pub buffering: bool,
    /// What a radio station says it is playing.
    pub now_playing: Option<String>,
    pub seekable: bool,
}

struct Chunk {
    data: Vec<f32>,
    read: usize,
    /// Source seconds at `data[0]`, and source seconds per output frame.
    pos: f64,
    step: f64,
}

#[derive(Default)]
struct Buffer {
    chunks: VecDeque<Chunk>,
    frames: usize,
}

struct Shared {
    buf: Mutex<Buffer>,
    /// The decode thread allowed to write into `buf`.
    generation: AtomicU64,
    paused: AtomicBool,
    volume: AtomicU32,
    position: AtomicU64,
    out_rate: u32,
    out_ch: usize,
    status: Mutex<Status>,
    eof: AtomicBool,
    /// A seek the decode thread hasn't handled yet: play silence, keep the asked-for position.
    seeking: AtomicBool,
    now_playing: source::NowPlaying,
}

impl Shared {
    fn set_state(&self, generation: u64, state: State) {
        if self.generation.load(Ordering::SeqCst) == generation {
            self.status.lock().unwrap().state = state;
        }
    }
}

enum Cmd {
    Seek(f64),
    Speed(f32),
}

pub struct Player {
    shared: Arc<Shared>,
    _stream: Option<cpal::Stream>,
    cmd: Option<Sender<Cmd>>,
    speed: f32,
    current: Option<(String, bool)>,
    output_error: Option<String>,
}

fn f32_bits(v: f32) -> u32 {
    v.to_bits()
}

impl Player {
    pub fn new() -> Self {
        let host = cpal::default_host();
        let device = host.default_output_device();
        let config = device.as_ref().and_then(|d| d.default_output_config().ok());
        let (out_rate, out_ch, fmt) = match &config {
            Some(c) => (c.sample_rate(), c.channels() as usize, Some(c.sample_format())),
            None => (48_000, 2, None),
        };
        let shared = Arc::new(Shared {
            buf: Mutex::new(Buffer::default()),
            generation: AtomicU64::new(0),
            paused: AtomicBool::new(true),
            volume: AtomicU32::new(f32_bits(0.8)),
            position: AtomicU64::new(0f64.to_bits()),
            out_rate,
            out_ch,
            status: Mutex::new(Status {
                state: State::Idle,
                position: 0.0,
                duration: 0.0,
                buffering: false,
                now_playing: None,
                seekable: false,
            }),
            eof: AtomicBool::new(false),
            seeking: AtomicBool::new(false),
            now_playing: Arc::new(Mutex::new(None)),
        });
        let mut output_error = None;
        let stream = match (device, config, fmt) {
            (Some(dev), Some(cfg), Some(fmt)) => {
                let cfg: cpal::StreamConfig = cfg.config();
                let built = match fmt {
                    cpal::SampleFormat::F32 => build::<f32>(&dev, cfg, shared.clone()),
                    cpal::SampleFormat::I16 => build::<i16>(&dev, cfg, shared.clone()),
                    cpal::SampleFormat::U16 => build::<u16>(&dev, cfg, shared.clone()),
                    cpal::SampleFormat::I32 => build::<i32>(&dev, cfg, shared.clone()),
                    other => Err(format!("Unsupported output format {other:?}")),
                };
                match built {
                    Ok(s) => {
                        let _ = s.play();
                        Some(s)
                    }
                    Err(e) => {
                        output_error = Some(e);
                        None
                    }
                }
            }
            _ => {
                output_error = Some("No sound output was found.".into());
                None
            }
        };
        Self { shared, _stream: stream, cmd: None, speed: 1.0, current: None, output_error }
    }

    /// Starts an item: a web address or a file path. `live` is for radio streams.
    pub fn load(&mut self, location: &str, start: f64, live: bool) {
        let generation = self.shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
        {
            let mut buf = self.shared.buf.lock().unwrap();
            buf.chunks.clear();
            buf.frames = 0;
        }
        self.shared.eof.store(false, Ordering::SeqCst);
        self.shared.seeking.store(false, Ordering::SeqCst);
        self.shared.position.store(start.to_bits(), Ordering::SeqCst);
        *self.shared.now_playing.lock().unwrap() = None;
        {
            let mut st = self.shared.status.lock().unwrap();
            st.state = if let Some(e) = &self.output_error { State::Error(e.clone()) } else { State::Loading };
            st.position = start;
            st.duration = 0.0;
            st.seekable = false;
        }
        self.shared.paused.store(false, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        self.cmd = Some(tx);
        self.current = Some((location.to_string(), live));
        let shared = self.shared.clone();
        let location = location.to_string();
        let speed = self.speed;
        thread::Builder::new()
            .name("finch-decode".into())
            .spawn(move || decode_thread(shared, generation, location, start, live, speed, rx))
            .ok();
    }

    pub fn play(&mut self) {
        let state = self.shared.status.lock().unwrap().state.clone();
        match state {
            State::Ended | State::Error(_) => {
                if let Some((loc, live)) = self.current.clone() {
                    let start = if state == State::Ended { 0.0 } else { self.position() };
                    self.load(&loc, if live { 0.0 } else { start }, live);
                }
            }
            State::Paused => {
                // A paused radio station picks up live again rather than from a stale buffer.
                if let Some((loc, true)) = self.current.clone() {
                    self.load(&loc, 0.0, true);
                    return;
                }
                self.shared.paused.store(false, Ordering::SeqCst);
                self.shared.status.lock().unwrap().state = State::Playing;
            }
            _ => self.shared.paused.store(false, Ordering::SeqCst),
        }
    }

    pub fn pause(&mut self) {
        self.shared.paused.store(true, Ordering::SeqCst);
        let mut st = self.shared.status.lock().unwrap();
        if matches!(st.state, State::Playing | State::Loading) {
            st.state = State::Paused;
        }
    }

    pub fn toggle(&mut self) {
        if self.is_playing() { self.pause() } else { self.play() }
    }

    pub fn is_playing(&self) -> bool {
        matches!(self.shared.status.lock().unwrap().state, State::Playing | State::Loading)
            && !self.shared.paused.load(Ordering::SeqCst)
    }

    /// Stops and forgets the current item.
    pub fn stop(&mut self) {
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        self.cmd = None;
        self.current = None;
        let mut buf = self.shared.buf.lock().unwrap();
        buf.chunks.clear();
        buf.frames = 0;
        drop(buf);
        let mut st = self.shared.status.lock().unwrap();
        st.state = State::Idle;
        st.position = 0.0;
        st.duration = 0.0;
        st.now_playing = None;
    }

    pub fn seek(&mut self, secs: f64) {
        let secs = secs.max(0.0);
        self.shared.position.store(secs.to_bits(), Ordering::SeqCst);
        if self.shared.status.lock().unwrap().state == State::Ended {
            if let Some((loc, live)) = self.current.clone() {
                self.load(&loc, secs, live);
                self.pause();
            }
            return;
        }
        if let Some(tx) = &self.cmd {
            self.shared.seeking.store(true, Ordering::SeqCst);
            let _ = tx.send(Cmd::Seek(secs));
        }
    }

    pub fn position(&self) -> f64 {
        f64::from_bits(self.shared.position.load(Ordering::SeqCst))
    }

    pub fn set_volume(&self, v: f32) {
        self.shared.volume.store(f32_bits(v.clamp(0.0, 1.5)), Ordering::SeqCst);
    }

    pub fn set_speed(&mut self, speed: f32) {
        let speed = speed.clamp(0.5, 3.0);
        if (speed - self.speed).abs() < 0.001 {
            return;
        }
        self.speed = speed;
        if let Some(tx) = &self.cmd {
            let _ = tx.send(Cmd::Speed(speed));
        }
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn status(&self) -> Status {
        let mut st = self.shared.status.lock().unwrap().clone();
        st.position = self.position();
        st.now_playing = self.shared.now_playing.lock().unwrap().clone();
        if st.state == State::Playing && self.shared.paused.load(Ordering::SeqCst) {
            st.state = State::Paused;
        }
        st
    }
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

fn build<T>(dev: &cpal::Device, cfg: cpal::StreamConfig, shared: Arc<Shared>) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let ch = cfg.channels as usize;
    dev.build_output_stream::<T, _, _>(
        cfg,
        move |data: &mut [T], _| fill(data, ch, &shared),
        |e| eprintln!("finch: sound output error: {e}"),
        None,
    )
    .map_err(|e| format!("Couldn't open the sound output ({e})."))
}

fn fill<T: cpal::FromSample<f32> + cpal::Sample>(data: &mut [T], ch: usize, shared: &Shared) {
    let silence = T::from_sample(0.0f32);
    if shared.paused.load(Ordering::Relaxed) || shared.seeking.load(Ordering::Relaxed) {
        data.iter_mut().for_each(|s| *s = silence);
        return;
    }
    let vol = f32::from_bits(shared.volume.load(Ordering::Relaxed));
    // Gentle curve so the slider feels even.
    let gain = vol * vol;
    let Ok(mut buf) = shared.buf.lock() else {
        data.iter_mut().for_each(|s| *s = silence);
        return;
    };
    let mut written = 0;
    let mut last_pos = None;
    while written < data.len() {
        let Some(chunk) = buf.chunks.front_mut() else { break };
        let avail = chunk.data.len() - chunk.read;
        let n = avail.min(data.len() - written);
        for i in 0..n {
            data[written + i] = T::from_sample((chunk.data[chunk.read + i] * gain).clamp(-1.0, 1.0));
        }
        chunk.read += n;
        written += n;
        last_pos = Some(chunk.pos + (chunk.read / ch) as f64 * chunk.step);
        if chunk.read >= chunk.data.len() {
            buf.chunks.pop_front();
        }
    }
    buf.frames = buf.frames.saturating_sub(written / ch);
    let empty = buf.chunks.is_empty();
    drop(buf);
    data[written..].iter_mut().for_each(|s| *s = silence);
    if let Some(p) = last_pos {
        shared.position.store(p.to_bits(), Ordering::Relaxed);
    }
    if let Ok(mut st) = shared.status.try_lock() {
        if empty && shared.eof.load(Ordering::Relaxed) {
            if st.state == State::Playing {
                st.state = State::Ended;
            }
            st.buffering = false;
        } else {
            st.buffering = empty && st.state == State::Playing;
        }
    }
}

struct Decoding {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
}

fn open_decoding(location: &str, live: bool, shared: &Shared) -> Result<(Decoding, f64, bool), String> {
    let opened = source::open(location, live, shared.now_playing.clone())?;
    let seekable = opened.source.is_seekable();
    let mut hint = Hint::new();
    let ext = location.split(['?', '#']).next().unwrap_or("").rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if ["mp3", "m4a", "mp4", "aac", "ogg", "oga", "flac", "wav", "m4b"].contains(&ext.as_str()) {
        hint.with_extension(&ext);
    }
    let mime = opened.mime.split(';').next().unwrap_or("").trim().to_string();
    if !mime.is_empty() {
        hint.mime_type(&mime);
        match mime.as_str() {
            "audio/mpeg" | "audio/mp3" => {
                hint.with_extension("mp3");
            }
            "audio/aac" | "audio/aacp" | "audio/x-aac" => {
                hint.with_extension("aac");
            }
            "audio/ogg" | "application/ogg" => {
                hint.with_extension("ogg");
            }
            _ => {}
        }
    }
    let mss = MediaSourceStream::new(opened.source, MediaSourceStreamOptions::default());
    let format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| match e {
            SymError::Unsupported(_) => "Finch can't play this kind of audio yet.".to_string(),
            other => format!("Couldn't read the audio ({other})."),
        })?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| "There's no sound in this item.".to_string())?
        .clone();
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| "There's no sound in this item.".to_string())?
        .clone();
    let decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|_| "Finch can't play this kind of audio yet.".to_string())?;
    let mut duration = 0.0;
    if let (Some(tb), Some(d)) = (track.time_base, track.duration) {
        if let Some(t) = tb.calc_duration(d) {
            duration = t.as_secs_f64();
        }
    } else if let (Some(n), Some(rate)) = (track.num_frames, params.sample_rate) {
        duration = n as f64 / rate as f64;
    }
    Ok((Decoding { format, decoder, track_id: track.id, time_base: track.time_base }, duration, seekable))
}

fn decode_thread(shared: Arc<Shared>, generation: u64, location: String, start: f64, live: bool, mut speed: f32, rx: Receiver<Cmd>) {
    let alive = |s: &Shared| s.generation.load(Ordering::SeqCst) == generation;
    let (mut dec, duration, seekable) = match open_decoding(&location, live, &shared) {
        Ok(v) => v,
        Err(e) => {
            shared.set_state(generation, State::Error(e));
            return;
        }
    };
    if !alive(&shared) {
        return;
    }
    {
        let mut st = shared.status.lock().unwrap();
        st.duration = duration;
        st.seekable = seekable && !live;
        if st.state == State::Loading {
            st.state = if shared.paused.load(Ordering::SeqCst) { State::Paused } else { State::Playing };
        }
    }

    let out_rate = shared.out_rate;
    let out_ch = shared.out_ch;
    let mut src_rate = 0u32;
    let mut stretch: Option<dsp::Stretch> = None;
    let mut resampler: Option<dsp::Resampler> = None;
    let mut decoded: Vec<f32> = Vec::new();
    let mut mapped: Vec<f32> = Vec::new();
    let mut stretched: Vec<f32> = Vec::new();
    let mut resampled: Vec<f32> = Vec::new();
    let mut base_secs = 0.0f64;

    let do_seek = |dec: &mut Decoding, secs: f64| -> Option<f64> {
        let time = Time::try_from_secs_f64(secs)?;
        let seeked = dec.format.seek(SeekMode::Coarse, SeekTo::Time { time, track_id: Some(dec.track_id) }).ok()?;
        dec.decoder.reset();
        let actual = dec.time_base.and_then(|tb| tb.calc_time(seeked.actual_ts)).map(|t| t.as_secs_f64()).unwrap_or(secs);
        Some(actual)
    };
    let clear = |shared: &Shared| {
        let mut buf = shared.buf.lock().unwrap();
        buf.chunks.clear();
        buf.frames = 0;
    };

    if start > 0.5 && seekable && !live {
        base_secs = do_seek(&mut dec, start).unwrap_or(0.0);
        shared.position.store(base_secs.to_bits(), Ordering::SeqCst);
    }
    let mut reset_at: Option<f64> = Some(base_secs);

    loop {
        if !alive(&shared) {
            return;
        }
        // Commands, then wait while plenty is buffered.
        let mut pending: Option<Cmd> = rx.try_recv().ok();
        loop {
            match pending.take() {
                Some(Cmd::Seek(s)) => {
                    if seekable && !live {
                        if let Some(actual) = do_seek(&mut dec, s) {
                            clear(&shared);
                            shared.eof.store(false, Ordering::SeqCst);
                            shared.position.store(actual.to_bits(), Ordering::SeqCst);
                            reset_at = Some(actual);
                        }
                    }
                    shared.seeking.store(false, Ordering::SeqCst);
                }
                Some(Cmd::Speed(sp)) => {
                    speed = sp;
                    if !live && seekable {
                        let here = f64::from_bits(shared.position.load(Ordering::SeqCst));
                        if let Some(actual) = do_seek(&mut dec, here) {
                            clear(&shared);
                            reset_at = Some(actual);
                        }
                    } else {
                        reset_at = Some(f64::from_bits(shared.position.load(Ordering::SeqCst)));
                    }
                }
                None => {}
            }
            let buffered = shared.buf.lock().unwrap().frames as f64 / out_rate as f64;
            if buffered < 1.5 {
                break;
            }
            match rx.recv_timeout(Duration::from_millis(25)) {
                Ok(c) => pending = Some(c),
                Err(RecvTimeoutError::Timeout) => {
                    if !alive(&shared) {
                        return;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }

        let packet = match dec.format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymError::ResetRequired) => {
                // A chained stream (some radio) started a new section: make a fresh decoder.
                match open_decoding_reset(&mut dec) {
                    Ok(()) => continue,
                    Err(_) => break,
                }
            }
            Err(SymError::IoError(e)) => {
                if live && alive(&shared) {
                    shared.set_state(generation, State::Error(format!("The station stopped sending ({e}).")));
                    return;
                }
                break;
            }
            Err(e) => {
                shared.set_state(generation, State::Error(format!("Couldn't read the audio ({e}).")));
                return;
            }
        };
        if packet.track_id != dec.track_id {
            continue;
        }
        let buf = match dec.decoder.decode(&packet) {
            Ok(b) => b,
            Err(SymError::DecodeError(_)) => continue,
            Err(e) => {
                shared.set_state(generation, State::Error(format!("Couldn't decode the audio ({e}).")));
                return;
            }
        };
        let rate = buf.spec().rate();
        let src_ch = buf.spec().channels().count().max(1);
        buf.copy_to_vec_interleaved::<f32>(&mut decoded);
        if rate != src_rate || stretch.is_none() {
            src_rate = rate;
            stretch = Some(dsp::Stretch::new(rate, out_ch));
            resampler = Some(dsp::Resampler::new(rate, out_rate, out_ch));
            reset_at.get_or_insert(f64::from_bits(shared.position.load(Ordering::SeqCst)));
        }
        let (st, rs) = (stretch.as_mut().unwrap(), resampler.as_mut().unwrap());
        if let Some(at) = reset_at.take() {
            // Timestamps after a seek come from the packet itself when it has one.
            let pkt_secs = dec.time_base.and_then(|tb| tb.calc_time(packet.pts)).map(|t| t.as_secs_f64());
            base_secs = if live { at } else { pkt_secs.unwrap_or(at) };
            st.reset(0);
            rs.reset();
        }
        dsp::map_channels(&decoded, src_ch, out_ch, &mut mapped);
        stretched.clear();
        let first = st.process(&mapped, speed, &mut stretched);
        if stretched.is_empty() {
            continue;
        }
        resampled.clear();
        rs.process(&stretched, &mut resampled);
        if resampled.is_empty() {
            continue;
        }
        let frames = resampled.len() / out_ch;
        let chunk = Chunk {
            data: std::mem::take(&mut resampled),
            read: 0,
            pos: base_secs + first as f64 / src_rate as f64,
            step: speed as f64 / out_rate as f64,
        };
        if !alive(&shared) {
            return;
        }
        let mut b = shared.buf.lock().unwrap();
        b.chunks.push_back(chunk);
        b.frames += frames;
    }
    if alive(&shared) {
        shared.eof.store(true, Ordering::SeqCst);
        // Nothing was buffered at all: report the end now.
        if shared.buf.lock().unwrap().chunks.is_empty() {
            shared.set_state(generation, State::Ended);
        }
    }
}

fn open_decoding_reset(dec: &mut Decoding) -> Result<(), String> {
    let track = dec.format.default_track(TrackType::Audio).ok_or("no track")?.clone();
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("no audio")?.clone();
    dec.decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|e| e.to_string())?;
    dec.track_id = track.id;
    dec.time_base = track.time_base;
    Ok(())
}
