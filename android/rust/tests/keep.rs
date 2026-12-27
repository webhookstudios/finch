//! Automatic downloads and clean-up, with a small server that publishes new episodes.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

use finch_mobile::call;
use serde_json::{Value, json};

fn ok(method: &str, args: Value) -> Value {
    let v: Value = serde_json::from_str(&call(method, &args.to_string())).unwrap();
    assert!(v.get("err").is_none(), "{method}: {v}");
    v["ok"].clone()
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

/// Two shows, each with episodes 1 to n. "a/3" is a download of 1000 bytes.
fn publish(counts: Arc<Mutex<(i64, i64)>>) -> String {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let site = format!("http://{}", server.local_addr().unwrap());
    let me = site.clone();
    let start = now() - 40 * 3600;
    std::thread::spawn(move || {
        for s in server.incoming() {
            let mut s = s.unwrap();
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap();
            let path = String::from_utf8_lossy(&buf[..n]).split(' ').nth(1).unwrap().to_string();
            let (a, b) = *counts.lock().unwrap();
            let feed = |name: &str, n: i64| {
                let items: String = (1..=n)
                    .map(|i| {
                        let date = chrono::DateTime::from_timestamp(start + i * 3600, 0).unwrap().to_rfc2822();
                        format!("<item><title>{name} {i}</title><guid>{name}{i}</guid><pubDate>{date}</pubDate><enclosure url=\"{me}/{name}/{i}.mp3\" length=\"1000\" type=\"audio/mpeg\"/></item>")
                    })
                    .collect();
                format!("<?xml version=\"1.0\"?><rss version=\"2.0\"><channel><title>Show {name}</title>{items}</channel></rss>").into_bytes()
            };
            let body = match path.as_str() {
                "/a" => feed("a", a),
                "/b" => feed("b", b),
                _ => vec![7u8; 1000],
            };
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = s.write_all(&body);
        }
    });
    site
}

fn show(feed: &str) -> Vec<Value> {
    ok("show", json!({ "feed": feed }))["items"].as_array().unwrap().clone()
}

/// Titles of the downloaded episodes, sorted.
fn here() -> Vec<String> {
    let mut v: Vec<String> = ok("downloaded", json!({}))["episodes"].as_array().unwrap().iter().filter(|e| e["downloaded"] == true).map(|e| e["title"].as_str().unwrap().into()).collect();
    v.sort();
    v
}

#[test]
fn a_week_of_new_episodes() {
    let dir = std::env::temp_dir().join(format!("finch-keep-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // As left by the version before this one.
    std::fs::write(dir.join("settings.json"), json!({ "auto_download": 0, "delete_played": true }).to_string()).unwrap();
    let counts = Arc::new(Mutex::new((3, 3)));
    let site = publish(counts.clone());
    let (a, b) = (format!("{site}/a"), format!("{site}/b"));
    ok("start", json!({ "data": dir, "country": "us" }));
    let set = ok("settings", json!({}));
    assert_eq!((set["remove_after"].clone(), set["auto_keep"].clone()), (json!(0), json!(3)));
    ok("subscribe", json!({ "feed": a }));
    ok("subscribe", json!({ "feed": b }));
    let id = |title: &str| show(&format!("{site}/{}", &title[..1])).iter().find(|e| e["title"] == title).unwrap_or_else(|| panic!("no {title}"))["id"].as_str().unwrap().to_string();
    // As the app does it: wait, then fetch, then tidy up.
    let fetch = |ids: Vec<String>, auto: bool| {
        ok("download_wait", json!({ "ids": ids, "auto": auto }));
        for i in &ids {
            ok("download", json!({ "id": i }));
        }
        ok("tidy", json!({ "playing": "" }));
    };
    let check = || {
        let r = ok("refresh", json!({}));
        let ids: Vec<String> = serde_json::from_value(r["download"].clone()).unwrap();
        fetch(ids.clone(), true);
        ids.len()
    };
    let publish_more = |x: i64, y: i64| {
        let mut c = counts.lock().unwrap();
        c.0 += x;
        c.1 += y;
    };

    // Off: nothing comes by itself.
    publish_more(1, 1);
    assert_eq!(check(), 0);
    // On, the newest two of each show: older ones make room as new ones come.
    ok("set", json!({ "auto_keep": 2, "auto_download": 2 }));
    publish_more(1, 0);
    assert_eq!(check(), 1);
    assert_eq!(here(), ["a 5"]);
    publish_more(3, 1);
    assert_eq!(check(), 3);
    assert_eq!(here(), ["a 7", "a 8", "b 5"]);
    publish_more(1, 0);
    check();
    assert_eq!(here(), ["a 8", "a 9", "b 5"]);
    // Nothing new, nothing to do; what was removed doesn't come back.
    assert_eq!(check(), 0);

    // Downloaded by hand, started, or in a playlist: those stay, however many come after.
    fetch(vec![id("a 1")], false);
    ok("place", json!({ "id": id("a 8"), "pos": 300.0, "duration": 1000.0 }));
    let list = ok("playlist_new", json!({ "name": "Keep" }));
    ok("playlist_add", json!({ "id": list, "episodes": [id("a 9")] }));
    publish_more(3, 0);
    check();
    assert_eq!(here(), ["a 1", "a 11", "a 12", "a 8", "a 9", "b 5"]);
    // The one in the player stays too, until it's done.
    publish_more(1, 0);
    let r = ok("refresh", json!({}));
    let new: Vec<String> = serde_json::from_value(r["download"].clone()).unwrap();
    ok("download_wait", json!({ "ids": new, "auto": true }));
    ok("download", json!({ "id": new[0] }));
    ok("tidy", json!({ "playing": format!("ep:{}", id("a 11")) }));
    assert!(here().contains(&"a 11".to_string()));
    ok("tidy", json!({ "playing": "" }));
    assert!(!here().contains(&"a 11".to_string()));

    // One show only.
    ok("auto_show", json!({ "feed": b, "on": false }));
    assert_eq!((ok("show", json!({ "feed": a }))["auto"].clone(), ok("show", json!({ "feed": b }))["auto"].clone()), (json!(true), json!(false)));
    publish_more(1, 1);
    assert_eq!(check(), 1);
    ok("auto_show", json!({ "feed": b, "on": true }));
    ok("auto_show", json!({ "feed": a, "on": false }));
    publish_more(1, 1);
    assert_eq!(check(), 1);
    assert!(here().contains(&"b 7".to_string()));
    // Off everywhere, then wanted for one show: only that one.
    ok("set", json!({ "auto_download": 0, "auto_all": true }));
    let set = ok("auto_show", json!({ "feed": a, "on": true }));
    assert_eq!((set["auto_download"].clone(), set["auto_all"].clone(), set["auto_feeds"].clone()), (json!(2), json!(false), json!([a])));
    assert_eq!(ok("auto_latest", json!({})).as_array().unwrap().len(), 1);
    ok("set", json!({ "auto_all": true }));

    // Full: new ones wait for room, and come once there is some. (The limit is in MB, so a
    // large file stands in for a full phone.)
    let big = id("a 1");
    let path = |id: &str| {
        ok("save", json!({}));
        let lib: Value = serde_json::from_slice(&std::fs::read(dir.join("library.json")).unwrap()).unwrap();
        lib["state"][id]["file"].as_str().unwrap().to_string()
    };
    std::fs::write(path(&big), vec![0u8; 1_100_000]).unwrap();
    ok("set", json!({ "space_limit": 1 }));
    publish_more(1, 0);
    assert_eq!(check(), 0);
    ok("download_delete", json!({ "id": big }));
    assert_eq!(check(), 1);
    ok("set", json!({ "space_limit": 0 }));

    // Heard: gone at once when it ends, and a little later when marked by hand, for Undo.
    let (x, y) = (id("a 8"), id("b 7"));
    let file = path(&x);
    ok("finished", json!({ "id": x }));
    assert!(!Path::new(&file).exists());
    ok("mark_played", json!({ "id": y, "played": true }));
    assert_eq!(ok("tidy", json!({ "playing": "" })), false);
    assert!(here().contains(&"b 7".to_string()));
    // Never: it stays.
    ok("set", json!({ "remove_after": -1 }));
    assert_eq!(ok("settings", json!({}))["delete_played"], false);
    ok("finished", json!({ "id": y }));
    assert!(here().contains(&"b 7".to_string()));
    assert_eq!(ok("storage", json!({}))["heard"], 1);

    // A playlist, downloaded whole. What's added later comes too, and letting go removes it.
    let first: Vec<String> = ["b 1", "b 2", "b 7"].iter().map(|t| id(t)).collect();
    ok("playlist_add", json!({ "id": list, "episodes": first }));
    let need: Vec<String> = serde_json::from_value(ok("playlist_download", json!({ "id": list }))).unwrap();
    assert_eq!(need, [id("b 1"), id("b 2")]);
    ok("download_wait", json!({ "ids": need, "auto": false }));
    assert_eq!(ok("playlist", json!({ "id": list }))["going"].as_array().unwrap().len(), 2);
    fetch(need, false);
    let p = ok("playlist", json!({ "id": list }));
    assert_eq!((p["count"].clone(), p["downloaded"].clone(), p["need"].clone()), (json!(4), json!(4), json!(0)));
    let r = ok("playlist_add", json!({ "id": list, "episodes": [id("b 3")] }));
    assert_eq!(r["download"], json!([id("b 3")]));
    // Another playlist that's kept still needs its own.
    let second = ok("playlist_new", json!({ "name": "Second" }));
    ok("playlist_add", json!({ "id": second, "episodes": [id("b 1")] }));
    ok("playlist_download", json!({ "id": second }));
    ok("playlist_let_go", json!({ "id": list, "files": true }));
    let p = ok("playlist", json!({ "id": list }));
    assert_eq!((p["downloaded"].clone(), p["need"].clone()), (json!(1), json!(4)));

    // Clearing up by hand.
    assert_eq!(ok("download_clear", json!({ "heard": true })), 0);
    let left = here().len();
    assert!(left > 1);
    assert_eq!(ok("download_clear", json!({ "playing": format!("ep:{}", id("b 1")) })), left - 1);
    assert_eq!(here(), ["b 1"]);

    // A day later: heard yesterday goes, heard just now stays.
    ok("save", json!({}));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The part about time passing: heard 25 hours ago and one hour ago, with "a day later" chosen.
#[test]
fn a_day_after_hearing_it() {
    // Finch holds one library per process, so this one runs itself again on its own.
    if std::env::var("FINCH_ALONE").is_err() {
        let me = std::env::current_exe().unwrap();
        let out = std::process::Command::new(me).args(["a_day_after_hearing_it", "--exact"]).env("FINCH_ALONE", "1").output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
        return;
    }
    let dir = std::env::temp_dir().join(format!("finch-day-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut state = serde_json::Map::new();
    for id in ["old", "recent", "before"] {
        std::fs::write(dir.join(id), "sound").unwrap();
        state.insert(id.into(), json!({ "played": true, "seen": true, "file": dir.join(id) }));
    }
    let ep = |id: &str| json!({ "id": id, "title": id, "date": now() - 86400, "url": format!("http://x.test/{id}.mp3") });
    std::fs::write(dir.join("library.json"), json!({ "podcasts": [{ "feed": "f", "title": "F", "refreshed": now(), "episodes": [ep("old"), ep("recent"), ep("before")] }], "state": state }).to_string()).unwrap();
    std::fs::write(dir.join("mobile.json"), json!({ "heard": { "old": now() - 25 * 3600, "recent": now() - 3600 } }).to_string()).unwrap();
    std::fs::write(dir.join("settings.json"), json!({ "remove_after": 24 }).to_string()).unwrap();
    ok("start", json!({ "data": dir, "country": "us" }));
    assert_eq!(ok("tidy", json!({ "playing": "ep:old" })), false);
    assert_eq!(ok("tidy", json!({ "playing": "" })), true);
    // "before" was heard before Finch kept count, or downloaded to hear again: it's left alone.
    assert_eq!(here(), ["before", "recent"]);
    std::fs::remove_dir_all(&dir).unwrap();
}
