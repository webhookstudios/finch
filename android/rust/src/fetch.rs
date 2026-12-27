//! Episode downloads for a phone: a connection that drops in a tunnel carries on from where it
//! stopped. The desktop's simple download (`finch_core::net::download`) starts over instead.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use finch_core::net::USER_AGENT;

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            .build()
            .into()
    })
}

fn beside(path: &Path, more: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(more);
    PathBuf::from(name)
}

/// Forgets an unfinished download.
pub fn discard(path: &Path) {
    let _ = std::fs::remove_file(beside(path, ".part"));
    let _ = std::fs::remove_file(beside(path, ".part.tag"));
}

/// Clears out unfinished downloads nobody came back for.
pub fn sweep(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sweep(&path);
        } else if path.to_string_lossy().contains(".part") {
            let age = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).unwrap_or_default();
            if age > Duration::from_secs(7 * 86400) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

/// Saves `url` at `path`. Stops with "Stopped." when `keep_going` says so, keeping what it has.
pub fn fetch(url: &str, path: &Path, mut progress: impl FnMut(u64, u64), keep_going: impl Fn() -> bool) -> Result<(), String> {
    let (part, tag_file) = (beside(path, ".part"), beside(path, ".part.tag"));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't make the folder ({e})."))?;
    }
    // Shows are often sent with different ads each time, so only go on when the server
    // confirms it's still the very same file. Joining two versions would garble it.
    let tag = std::fs::read_to_string(&tag_file).unwrap_or_default();
    let have = if tag.is_empty() { 0 } else { std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0) };
    let mut request = agent().get(url);
    if have > 0 {
        request = request.header("Range", format!("bytes={have}-")).header("If-Range", &tag);
    }
    let answer = request.call().map_err(|e| format!("Couldn't reach it ({e})."))?;
    let header = |k: &str| answer.headers().get(k).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let status = answer.status().as_u16();
    let more = status == 206 && header("content-range").starts_with(&format!("bytes {have}-"));
    if status == 416 || (status == 206 && !more) {
        discard(path);
        return Err("The download has to start again.".into());
    }
    if !(200..300).contains(&status) {
        return Err(format!("The server answered {status}."));
    }
    let length: u64 = header("content-length").parse().unwrap_or(0);
    let mut got = if more { have } else { 0 };
    let total = if length > 0 { got + length } else { 0 };
    if !more {
        // Weak tags ("W/…") don't promise the same bytes.
        let new = Some(header("etag")).filter(|t| t.starts_with('"')).unwrap_or_else(|| header("last-modified"));
        let _ = std::fs::write(&tag_file, new);
    }
    let mut out = if more { OpenOptions::new().append(true).open(&part) } else { File::create(&part) }.map_err(|e| format!("Couldn't save it ({e})."))?;
    let mut reader = answer.into_body().into_with_config().limit(u64::MAX).reader();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        if !keep_going() {
            return Err("Stopped.".into());
        }
        let n = reader.read(&mut buf).map_err(|e| format!("The download stopped ({e})."))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| format!("Couldn't save it ({e})."))?;
        got += n as u64;
        progress(got, total);
    }
    if total > 0 && got < total {
        return Err("The download stopped early.".into());
    }
    out.sync_all().ok();
    std::fs::rename(&part, path).map_err(|e| format!("Couldn't save it ({e})."))?;
    let _ = std::fs::remove_file(&tag_file);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// A server that hangs up halfway through the first answer. `tags` are the versions it
    /// reports on each request, and a file only continues when the version still matches.
    fn flaky(body: Vec<u8>, tags: Vec<&'static str>) -> (String, Arc<Mutex<Vec<String>>>) {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/a.mp3", server.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(vec![]));
        let log = asked.clone();
        std::thread::spawn(move || {
            for (i, tag) in tags.into_iter().enumerate() {
                let (mut s, _) = server.accept().unwrap();
                let lines: Vec<String> = BufReader::new(s.try_clone().unwrap()).lines().map_while(Result::ok).take_while(|l| !l.is_empty()).collect();
                let find = |k: &str| lines.iter().find_map(|l| l.to_lowercase().starts_with(k).then(|| l[k.len()..].trim().to_string()));
                let from = find("range:").and_then(|r| r.trim_start_matches("bytes=").trim_end_matches('-').parse::<usize>().ok()).filter(|_| find("if-range:").as_deref() == Some(tag));
                log.lock().unwrap().push(format!("{from:?}"));
                let start = from.unwrap_or(0);
                let head = if from.is_some() { format!("206 Partial Content\r\nContent-Range: bytes {start}-{}/{}", body.len() - 1, body.len()) } else { "200 OK".into() };
                let tag = if tag.is_empty() { String::new() } else { format!("ETag: {tag}\r\n") };
                write!(s, "HTTP/1.1 {head}\r\n{tag}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len() - start).unwrap();
                let end = if i == 0 { body.len() / 2 } else { body.len() };
                s.write_all(&body[start..end]).unwrap();
            }
        });
        (url, asked)
    }

    fn run(name: &str, tags: Vec<&'static str>, second_try: &str) {
        let dir = std::env::temp_dir().join(format!("finch-fetch-{name}-{}", std::process::id()));
        let path = dir.join("show.name/a.mp3");
        let body: Vec<u8> = (0..900_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let (url, asked) = flaky(body.clone(), tags);
        assert!(fetch(&url, &path, |_, _| {}, || true).is_err(), "the first try is cut off");
        assert!(!path.exists());
        let mut last = (0, 0);
        fetch(&url, &path, |got, total| last = (got, total), || true).unwrap();
        assert!(std::fs::read(&path).unwrap() == body, "the whole file arrives intact");
        assert_eq!(last, (900_000, 900_000));
        assert_eq!(asked.lock().unwrap()[1], second_try);
        assert_eq!(std::fs::read_dir(dir.join("show.name")).unwrap().count(), 1, "nothing left over");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn carries_on_after_a_dropout() {
        run("same", vec!["\"v1\"", "\"v1\""], "Some(450000)");
    }

    #[test]
    fn starts_over_when_the_file_changed() {
        run("changed", vec!["\"v1\"", "\"v2\""], "None");
    }

    #[test]
    fn starts_over_when_the_server_cant_tell() {
        run("untagged", vec!["", ""], "None");
    }

    #[test]
    fn keeps_or_forgets_what_it_has() {
        let dir = std::env::temp_dir().join(format!("finch-fetch-stop-{}", std::process::id()));
        let path = dir.join("a.mp3");
        let (url, _) = flaky(vec![1; 500_000], vec!["\"v1\""]);
        assert_eq!(fetch(&url, &path, |_, _| {}, || false).unwrap_err(), "Stopped.");
        assert!(beside(&path, ".part").exists());
        discard(&path);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
#[test]
#[ignore = "needs the network"]
fn a_real_episode_in_two_halves() {
    let dir = std::env::temp_dir().join(format!("finch-fetch-real-{}", std::process::id()));
    let path = dir.join("a.mp3");
    let url = std::env::var("FINCH_EPISODE").expect("FINCH_EPISODE is an episode's address");
    let half = std::cell::Cell::new(false);
    println!("{:?}", fetch(&url, &path, |got, total| half.set(got * 2 > total), || !half.get()));
    println!("kept {:?}", std::fs::metadata(beside(&path, ".part")).map(|m| m.len()));
    let mut last = (0, 0);
    let end = fetch(&url, &path, |got, total| last = (got, total), || true);
    println!("{end:?} {last:?}");
    std::fs::remove_dir_all(dir).unwrap();
    end.unwrap();
}
