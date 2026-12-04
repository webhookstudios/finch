//! Where the bytes come from: a local file, a seekable web address (podcast episodes, opened
//! again with a Range request after a far seek), or a live stream (radio) with its
//! "now playing" titles taken out of the byte stream.

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use symphonia::core::io::MediaSource;

pub const USER_AGENT: &str = concat!("Finch/", env!("CARGO_PKG_VERSION"), " (+https://github.com/webhookstudios/finch)");

/// Shared slot for the title a radio station is playing right now.
pub type NowPlaying = Arc<Mutex<Option<String>>>;

pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(12)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .user_agent(USER_AGENT)
        .build()
        .into()
}

/// What an opened address told us, so the demuxer can be given a hint.
pub struct Opened {
    pub source: Box<dyn MediaSource>,
    pub mime: String,
}

pub fn open(location: &str, live: bool, now_playing: NowPlaying) -> Result<Opened, String> {
    let lower = location.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        let path = location.strip_prefix("file://").unwrap_or(location);
        let file = std::fs::File::open(path).map_err(|e| format!("Couldn't open the file ({e})."))?;
        return Ok(Opened { source: Box::new(file), mime: String::new() });
    }
    let hls = |url: &str| -> Result<Opened, String> {
        let s = crate::hls::HlsStream::open(url)?;
        let mime = if s.kind == "mp3" { "audio/mpeg" } else { "audio/aac" }.to_string();
        Ok(Opened { source: Box::new(s), mime })
    };
    if lower.split('?').next().unwrap_or("").ends_with(".m3u8") {
        return hls(location);
    }
    if live {
        let stream = LiveStream::open(location, now_playing)?;
        let mime = stream.mime.clone();
        if mime.contains("mpegurl") {
            drop(stream);
            return hls(location);
        }
        return Ok(Opened { source: Box::new(stream), mime });
    }
    let src = HttpSource::open(location)?;
    let mime = src.mime.clone();
    Ok(Opened { source: Box::new(src), mime })
}

fn status_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(code) => format!("The server answered {code}."),
        other => format!("Couldn't reach it ({other})."),
    }
}

type BoxRead = Box<dyn Read + Send>;

/// A web file that can be read from any point.
pub struct HttpSource {
    url: String,
    agent: ureq::Agent,
    reader: Mutex<Option<BoxRead>>,
    pos: u64,
    len: Option<u64>,
    ranges: bool,
    pub mime: String,
}

impl HttpSource {
    fn open(url: &str) -> Result<Self, String> {
        let agent = agent();
        let resp = agent.get(url).call().map_err(status_error)?;
        let headers = resp.headers();
        let len = headers.get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
        let ranges = headers
            .get("accept-ranges")
            .and_then(|v| v.to_str().ok())
            .map(|v| v.contains("bytes"))
            .unwrap_or(false);
        let mime = headers.get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
        let reader: BoxRead = Box::new(resp.into_body().into_reader());
        Ok(Self { url: url.to_string(), agent, reader: Mutex::new(Some(reader)), pos: 0, len, ranges, mime })
    }

    fn reopen_at(&mut self, pos: u64) -> io::Result<()> {
        let resp = self
            .agent
            .get(&self.url)
            .header("Range", format!("bytes={pos}-"))
            .call()
            .map_err(|e| io::Error::other(status_error(e)))?;
        if resp.status().as_u16() != 206 && pos > 0 {
            return Err(io::Error::other("The server can't skip ahead in this file."));
        }
        *self.reader.lock().unwrap() = Some(Box::new(resp.into_body().into_reader()));
        self.pos = pos;
        Ok(())
    }
}

impl Read for HttpSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.reader.lock().unwrap().is_none() {
            let p = self.pos;
            self.reopen_at(p)?;
        }
        let n = self.reader.lock().unwrap().as_mut().unwrap().read(buf)?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for HttpSource {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::Current(d) => self.pos as i64 + d,
            SeekFrom::End(d) => match self.len {
                Some(len) => len as i64 + d,
                None => return Err(io::Error::other("Unknown length")),
            },
        };
        if target < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Seek before start"));
        }
        let target = target as u64;
        if target == self.pos {
            return Ok(target);
        }
        // A short hop forward is cheaper to read through than to ask for again.
        if target > self.pos && target - self.pos < 128 * 1024 && self.reader.lock().unwrap().is_some() {
            let mut skip = target - self.pos;
            let mut sink = [0u8; 8192];
            while skip > 0 {
                let want = skip.min(sink.len() as u64) as usize;
                let n = self.read(&mut sink[..want])?;
                if n == 0 {
                    break;
                }
                skip -= n as u64;
            }
            return Ok(self.pos);
        }
        if !self.ranges && target != 0 {
            return Err(io::Error::other("The server can't skip ahead in this file."));
        }
        *self.reader.lock().unwrap() = None;
        self.pos = target;
        Ok(target)
    }
}

impl MediaSource for HttpSource {
    fn is_seekable(&self) -> bool {
        self.ranges && self.len.is_some()
    }
    fn byte_len(&self) -> Option<u64> {
        self.len
    }
}

/// A radio stream: read straight through, with ICY titles removed and reported.
pub struct LiveStream {
    reader: Mutex<BoxRead>,
    metaint: usize,
    until_meta: usize,
    now_playing: NowPlaying,
    pub mime: String,
}

impl LiveStream {
    fn open(url: &str, now_playing: NowPlaying) -> Result<Self, String> {
        let resp = agent().get(url).header("Icy-MetaData", "1").call().map_err(status_error)?;
        let headers = resp.headers();
        let metaint = headers
            .get("icy-metaint")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0usize);
        let mime = headers.get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
        Ok(Self {
            reader: Mutex::new(Box::new(resp.into_body().into_reader())),
            metaint,
            until_meta: metaint,
            now_playing,
            mime,
        })
    }

    fn read_meta(&mut self) -> io::Result<()> {
        let reader = self.reader.get_mut().unwrap();
        let mut len = [0u8; 1];
        reader.read_exact(&mut len)?;
        let size = len[0] as usize * 16;
        if size == 0 {
            return Ok(());
        }
        let mut meta = vec![0u8; size];
        reader.read_exact(&mut meta)?;
        let text = String::from_utf8_lossy(&meta);
        if let Some(start) = text.find("StreamTitle='") {
            let rest = &text[start + 13..];
            let end = rest.find("';").unwrap_or(rest.trim_end_matches('\0').len());
            let title = rest[..end].trim().to_string();
            *self.now_playing.lock().unwrap() = if title.is_empty() || title == "-" { None } else { Some(title) };
        }
        Ok(())
    }
}

impl Read for LiveStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.metaint == 0 {
            return self.reader.get_mut().unwrap().read(buf);
        }
        if self.until_meta == 0 {
            self.read_meta()?;
            self.until_meta = self.metaint;
        }
        let want = buf.len().min(self.until_meta);
        let n = self.reader.get_mut().unwrap().read(&mut buf[..want])?;
        self.until_meta -= n;
        Ok(n)
    }
}

impl Seek for LiveStream {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::Error::other("A live stream can't be skipped through."))
    }
}

impl MediaSource for LiveStream {
    fn is_seekable(&self) -> bool {
        false
    }
    fn byte_len(&self) -> Option<u64> {
        None
    }
}
