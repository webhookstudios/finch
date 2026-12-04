//! Small blocking network helpers. The app calls these from worker threads.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

pub const USER_AGENT: &str = concat!("Finch/", env!("CARGO_PKG_VERSION"), " (+https://github.com/webhookstudios/finch)");
const MAX_BYTES: u64 = 30 * 1024 * 1024;

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(12)))
            .timeout_global(Some(Duration::from_secs(40)))
            .user_agent(USER_AGENT)
            .build()
            .into()
    })
}

fn describe(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(code) => format!("The server answered {code}."),
        ureq::Error::Timeout(_) => "It took too long to answer.".into(),
        other => format!("Couldn't reach it ({other})."),
    }
}

/// GET a web address and return its bytes.
pub fn fetch(url: &str) -> Result<Vec<u8>, String> {
    fetch_with(url, None)
}

pub fn fetch_with(url: &str, timeout: Option<Duration>) -> Result<Vec<u8>, String> {
    let lower = url.trim().to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("Only web addresses (http or https) can be opened.".into());
    }
    let mut req = agent().get(url.trim()).header("Accept", "*/*");
    if let Some(t) = timeout {
        req = req.config().timeout_global(Some(t)).build();
    }
    let resp = req.call().map_err(describe)?;
    resp.into_body()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|e| match e {
            ureq::Error::BodyExceedsLimit(_) => "That is too large to read.".to_string(),
            other => describe(other),
        })
}

pub fn fetch_json(url: &str, timeout: Option<Duration>) -> Result<serde_json::Value, String> {
    let data = fetch_with(url, timeout)?;
    serde_json::from_slice(&data).map_err(|_| "The answer wasn't readable.".to_string())
}

/// Streams a web file to `path` through `path.part`. `progress(done, total_or_0)` is called
/// as it goes; return `false` from `keep_going` to stop.
pub fn download(
    url: &str,
    path: &Path,
    mut progress: impl FnMut(u64, u64),
    keep_going: impl Fn() -> bool,
) -> Result<PathBuf, String> {
    let dl_agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .user_agent(USER_AGENT)
        .build()
        .into();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't make the folder ({e})."))?;
    }
    let tmp = path.with_extension(format!("{}.part", path.extension().and_then(|e| e.to_str()).unwrap_or("")));
    let result = (|| {
        let resp = dl_agent.get(url).call().map_err(describe)?;
        let total = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
        let mut reader = resp.into_body().into_reader();
        let mut out = std::fs::File::create(&tmp).map_err(|e| format!("Couldn't save it ({e})."))?;
        let mut buf = vec![0u8; 256 * 1024];
        let mut got = 0u64;
        loop {
            if !keep_going() {
                return Err("Cancelled.".to_string());
            }
            let n = reader.read(&mut buf).map_err(|e| format!("The download stopped ({e})."))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| format!("Couldn't save it ({e})."))?;
            got += n as u64;
            progress(got, total);
        }
        out.flush().ok();
        std::fs::rename(&tmp, path).map_err(|e| format!("Couldn't save it ({e})."))?;
        Ok(path.to_path_buf())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn query(params: &[(&str, &str)]) -> String {
    params.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect::<Vec<_>>().join("&")
}
