//! Playlist-style live streams (HLS): a playlist of short segments that keeps growing.
//! Segments are MPEG-TS (the audio is pulled out of them) or plain AAC/MP3 chunks; the result
//! is one continuous audio byte stream for the decoder.

use std::io::{self, Read, Seek, SeekFrom};
use std::time::{Duration, Instant};

use symphonia::core::io::MediaSource;

const UNSUPPORTED: &str = "This station streams in a format Finch can't play yet.";

fn get(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, String> {
    let resp = agent.get(url).call().map_err(|e| format!("Couldn't reach the station ({e})."))?;
    resp.into_body().with_config().limit(16 * 1024 * 1024).read_to_vec().map_err(|e| format!("The station stopped sending ({e})."))
}

fn join(base: &str, rel: &str) -> String {
    let rel = rel.trim();
    if rel.starts_with("http://") || rel.starts_with("https://") {
        return rel.to_string();
    }
    let base = base.split(['?', '#']).next().unwrap_or(base);
    if let Some(path) = rel.strip_prefix('/') {
        let scheme_end = base.find("://").map(|i| i + 3).unwrap_or(0);
        let host_end = base[scheme_end..].find('/').map(|i| i + scheme_end).unwrap_or(base.len());
        return format!("{}/{}", &base[..host_end], path);
    }
    match base.rfind('/') {
        Some(i) => format!("{}/{}", &base[..i], rel),
        None => rel.to_string(),
    }
}

struct Playlist {
    target: f64,
    first_seq: u64,
    segments: Vec<String>,
    ended: bool,
}

/// Reads a playlist; a master playlist is followed to its first variant that's audio-friendly.
fn playlist(agent: &ureq::Agent, url: &mut String) -> Result<Playlist, String> {
    for _ in 0..3 {
        let text = String::from_utf8_lossy(&get(agent, url)?).to_string();
        if !text.trim_start().starts_with("#EXTM3U") {
            return Err(UNSUPPORTED.into());
        }
        let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if lines.iter().any(|l| l.starts_with("#EXT-X-STREAM-INF")) {
            // Master playlist: the first variant listed is the station's default.
            let next = lines
                .iter()
                .position(|l| l.starts_with("#EXT-X-STREAM-INF"))
                .and_then(|i| lines[i + 1..].iter().find(|l| !l.starts_with('#')))
                .ok_or(UNSUPPORTED)?;
            *url = join(url, next);
            continue;
        }
        if lines.iter().any(|l| l.starts_with("#EXT-X-KEY") && !l.contains("METHOD=NONE")) {
            return Err("This station's stream is locked, so Finch can't play it.".into());
        }
        if lines.iter().any(|l| l.starts_with("#EXT-X-MAP")) {
            return Err(UNSUPPORTED.into()); // fragmented MP4 segments
        }
        let mut pl = Playlist { target: 6.0, first_seq: 0, segments: Vec::new(), ended: false };
        for l in &lines {
            if let Some(v) = l.strip_prefix("#EXT-X-TARGETDURATION:") {
                pl.target = v.trim().parse().unwrap_or(6.0);
            } else if let Some(v) = l.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
                pl.first_seq = v.trim().parse().unwrap_or(0);
            } else if l.starts_with("#EXT-X-ENDLIST") {
                pl.ended = true;
            } else if !l.starts_with('#') {
                pl.segments.push(join(url, l));
            }
        }
        return Ok(pl);
    }
    Err(UNSUPPORTED.into())
}

/// Pulls the audio stream out of MPEG-TS packets.
#[derive(Default)]
struct TsDemux {
    pmt_pid: Option<u16>,
    audio_pid: Option<u16>,
    kind: Option<&'static str>,
}

impl TsDemux {
    fn section<'a>(payload: &'a [u8], start: bool) -> Option<&'a [u8]> {
        if !start || payload.is_empty() {
            return None;
        }
        let ptr = payload[0] as usize;
        payload.get(1 + ptr..)
    }

    fn feed(&mut self, data: &[u8], out: &mut Vec<u8>) {
        for pkt in data.chunks_exact(188) {
            if pkt[0] != 0x47 {
                continue;
            }
            let start = pkt[1] & 0x40 != 0;
            let pid = (((pkt[1] & 0x1f) as u16) << 8) | pkt[2] as u16;
            let afc = (pkt[3] >> 4) & 3;
            if afc & 1 == 0 {
                continue;
            }
            let mut off = 4;
            if afc & 2 != 0 {
                off += 1 + pkt[4] as usize;
            }
            let Some(payload) = pkt.get(off..) else { continue };
            if pid == 0 {
                if let Some(sec) = Self::section(payload, start) {
                    // Program entries start 8 bytes into the section; take the first real program.
                    let len = (((sec.get(1).copied().unwrap_or(0) & 0x0f) as usize) << 8) | sec.get(2).copied().unwrap_or(0) as usize;
                    let end = (3 + len).saturating_sub(4).min(sec.len());
                    let mut i = 8;
                    while i + 4 <= end {
                        let prog = ((sec[i] as u16) << 8) | sec[i + 1] as u16;
                        if prog != 0 {
                            self.pmt_pid = Some((((sec[i + 2] & 0x1f) as u16) << 8) | sec[i + 3] as u16);
                            break;
                        }
                        i += 4;
                    }
                }
            } else if Some(pid) == self.pmt_pid && self.audio_pid.is_none() {
                if let Some(sec) = Self::section(payload, start) {
                    let len = (((sec.get(1).copied().unwrap_or(0) & 0x0f) as usize) << 8) | sec.get(2).copied().unwrap_or(0) as usize;
                    let end = (3 + len).saturating_sub(4).min(sec.len());
                    let info = if sec.len() > 11 { (((sec[10] & 0x0f) as usize) << 8) | sec[11] as usize } else { 0 };
                    let mut i = 12 + info;
                    while i + 5 <= end {
                        let ty = sec[i];
                        let es = (((sec[i + 1] & 0x1f) as u16) << 8) | sec[i + 2] as u16;
                        let es_len = (((sec[i + 3] & 0x0f) as usize) << 8) | sec[i + 4] as usize;
                        let kind = match ty {
                            0x0f => Some("aac"),
                            0x03 | 0x04 => Some("mp3"),
                            _ => None,
                        };
                        if let Some(k) = kind {
                            self.audio_pid = Some(es);
                            self.kind = Some(k);
                            break;
                        }
                        i += 5 + es_len;
                    }
                }
            } else if Some(pid) == self.audio_pid {
                if start && payload.len() >= 9 && payload[..3] == [0, 0, 1] {
                    let hdr = 9 + payload[8] as usize;
                    if let Some(body) = payload.get(hdr..) {
                        out.extend_from_slice(body);
                    }
                } else if !start {
                    out.extend_from_slice(payload);
                }
            }
        }
    }
}

/// Drops an ID3 tag at the start of a packed-audio segment.
fn strip_id3(data: &[u8]) -> &[u8] {
    if data.len() > 10 && &data[..3] == b"ID3" {
        let size = data[6..10].iter().fold(0usize, |a, b| (a << 7) | (*b as usize & 0x7f));
        let end = 10 + size + if data[5] & 0x10 != 0 { 10 } else { 0 };
        return data.get(end..).unwrap_or(&[]);
    }
    data
}

pub struct HlsStream {
    agent: ureq::Agent,
    url: String,
    next_seq: u64,
    pending: Vec<String>,
    target: f64,
    ended: bool,
    last_refresh: Instant,
    buf: Vec<u8>,
    pos: usize,
    demux: TsDemux,
    /// "aac" or "mp3": what the decoder should expect.
    pub kind: &'static str,
}

impl HlsStream {
    pub fn open(url: &str) -> Result<Self, String> {
        let agent = crate::source::agent();
        let mut url = url.to_string();
        let pl = playlist(&agent, &mut url)?;
        if pl.segments.is_empty() {
            return Err("The station isn't sending anything right now.".into());
        }
        // Start a few segments back from the live edge so there's something buffered.
        let skip = pl.segments.len().saturating_sub(3);
        let mut s = Self {
            agent,
            url,
            next_seq: pl.first_seq + skip as u64,
            pending: pl.segments[skip..].to_vec(),
            target: pl.target,
            ended: pl.ended,
            last_refresh: Instant::now(),
            buf: Vec::new(),
            pos: 0,
            demux: TsDemux::default(),
            kind: "aac",
        };
        // Read the first segment now, to learn what kind of audio it carries.
        s.fill().map_err(|e| e.to_string())?;
        if s.buf.is_empty() {
            return Err(UNSUPPORTED.into());
        }
        if let Some(k) = s.demux.kind {
            s.kind = k;
        } else if s.buf.len() > 2 && s.buf[0] == 0xff && (s.buf[1] & 0xe0) == 0xe0 && (s.buf[1] & 0x06) != 0 {
            s.kind = "mp3";
        }
        Ok(s)
    }

    fn refresh(&mut self) -> Result<(), String> {
        let pl = playlist(&self.agent, &mut self.url)?;
        self.target = pl.target;
        self.ended = pl.ended;
        self.last_refresh = Instant::now();
        for (i, seg) in pl.segments.into_iter().enumerate() {
            let seq = pl.first_seq + i as u64;
            if seq >= self.next_seq {
                self.pending.push(seg);
                self.next_seq = seq + 1;
            }
        }
        Ok(())
    }

    /// Loads the next segment into the buffer, waiting for the playlist to grow if needed.
    fn fill(&mut self) -> io::Result<()> {
        let mut waited = 0;
        while self.pending.is_empty() {
            if self.ended {
                return Ok(());
            }
            let wait = Duration::from_secs_f64((self.target / 2.0).clamp(1.0, 10.0));
            let since = self.last_refresh.elapsed();
            if since < wait {
                std::thread::sleep(wait - since);
            }
            self.refresh().map_err(io::Error::other)?;
            waited += 1;
            if waited > 20 {
                return Err(io::Error::other("The station stopped sending."));
            }
        }
        let seg = self.pending.remove(0);
        let data = get(&self.agent, &seg).map_err(io::Error::other)?;
        self.buf.clear();
        self.pos = 0;
        if data.first() == Some(&0x47) && data.len() >= 188 {
            self.demux.feed(&data, &mut self.buf);
        } else {
            self.buf.extend_from_slice(strip_id3(&data));
        }
        Ok(())
    }
}

impl Read for HlsStream {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.pos >= self.buf.len() {
            if self.ended && self.pending.is_empty() {
                return Ok(0);
            }
            self.fill()?;
        }
        let n = out.len().min(self.buf.len() - self.pos);
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

impl Seek for HlsStream {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::Error::other("A live stream can't be skipped through."))
    }
}

impl MediaSource for HlsStream {
    fn is_seekable(&self) -> bool {
        false
    }
    fn byte_len(&self) -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::join;

    #[test]
    fn joins() {
        assert_eq!(join("https://a.b/x/y/index.m3u8?k=1", "seg1.ts"), "https://a.b/x/y/seg1.ts");
        assert_eq!(join("https://a.b/x/y/index.m3u8", "/z/seg.ts"), "https://a.b/z/seg.ts");
        assert_eq!(join("https://a.b/x/i.m3u8", "https://c.d/s.ts"), "https://c.d/s.ts");
    }
}
