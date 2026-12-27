//! Runs the same calls the phone makes, against a made-up library in a temporary folder.

use finch_mobile::call;
use serde_json::{Value, json};

fn ok(method: &str, args: Value) -> Value {
    let v: Value = serde_json::from_str(&call(method, &args.to_string())).unwrap();
    assert!(v.get("err").is_none(), "{method}: {v}");
    v["ok"].clone()
}

fn err(method: &str, args: Value) -> String {
    let v: Value = serde_json::from_str(&call(method, &args.to_string())).unwrap();
    v["err"].as_str().unwrap_or_else(|| panic!("{method} should fail: {v}")).to_string()
}

fn ids(v: &Value) -> Vec<&str> {
    v.as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap()).collect()
}

#[test]
fn a_day_with_finch() {
    let dir = std::env::temp_dir().join(format!("finch-mobile-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let ep = |id: &str, title: &str, age: i64| json!({ "id": id, "title": title, "date": now - age * 86400, "duration": 1800, "url": format!("https://x.test/{id}.mp3"), "notes": "Some notes" });
    let library = json!({
        "podcasts": [
            { "feed": "https://x.test/birds", "title": "The Bird Hour", "image": "https://x.test/birds.jpg", "episodes": [ep("b2", "Finches at dusk", 1), ep("b1", "Owls", 3)], "refreshed": now },
            { "feed": "https://x.test/news", "title": "Morning News Daily", "episodes": [ep("n1", "Monday", 2)], "refreshed": now },
        ],
        "favorites": [
            { "uuid": "one", "name": "Jazz River", "url": "https://x.test/jazz" },
            { "uuid": "two", "name": "Harbor News Radio", "url": "https://x.test/harbor" },
        ],
        "kept_for_later": 7,
    });
    std::fs::write(dir.join("library.json"), library.to_string()).unwrap();

    assert!(err("home", json!({})).contains("ready"));
    ok("start", json!({ "data": dir, "country": "gb" }));
    assert_eq!(ok("settings", json!({}))["country"], "GB");
    assert_eq!(ids(&ok("home", json!({}))["fresh"]), ["b2", "n1", "b1"]);
    assert_eq!(ok("shows", json!({}))[1]["fresh"], 2);
    assert_eq!(ok("shows", json!({}))[1]["left"], 2);
    ok("set", json!({ "show_sort": "recent", "show_badge": "left" }));
    assert_eq!((ok("settings", json!({}))["show_sort"].clone(), ok("settings", json!({}))["show_badge"].clone()), (json!("recent"), json!("left")));
    assert_eq!(ok("episode", json!({ "id": "b2" }))["notes"], "Some notes");

    // Said out loud, in the car.
    assert_eq!(ok("voice", json!({ "q": "the bird hour podcast" })), "ep:b2");
    assert_eq!(ok("voice", json!({ "q": "jazz river" })), "st:one");
    assert_eq!(ok("voice", json!({ "q": "news radio" })), "st:two");
    assert_eq!(ok("voice", json!({ "q": "morning news" })), "ep:n1");
    assert_eq!(ok("voice", json!({ "q": "owls" })), "ep:b1");

    // Playing: the place is kept, the queue moves on, and it leads Continue Listening.
    ok("enqueue", json!({ "id": "n1" }));
    ok("enqueue", json!({ "id": "b1", "front": true }));
    assert_eq!(ids(&ok("queue", json!({}))), ["b1", "n1"]);
    ok("started", json!({ "media": "ep:b2" }));
    ok("place", json!({ "id": "b2", "pos": 600.0, "duration": 1800.0 }));
    let home = ok("home", json!({}));
    assert_eq!(ids(&home["going"]), ["b2"]);
    assert_eq!(ok("resolve", json!({ "media": "ep:b2" }))["start"], 600.0);
    assert_eq!(ok("last", json!({}))["media"], "ep:b2");
    assert_eq!(ok("voice", json!({ "q": "" })), "ep:b2");
    assert_eq!(ok("finished", json!({ "id": "b2" })), "ep:b1");
    ok("set", json!({ "continuous": false }));
    assert_eq!(ok("finished", json!({ "id": "b1" })), "");
    assert!(ids(&ok("home", json!({}))["going"]).is_empty());

    // Undo puts everything back.
    let before = ok("mark_all_played", json!({ "feed": "https://x.test/news" }));
    assert_eq!(ok("episode", json!({ "id": "n1" }))["played"], true);
    ok("restore", json!({ "before": before }));
    assert_eq!(ok("episode", json!({ "id": "n1" }))["played"], false);

    // Steering wheel buttons step through the favorites and wrap around.
    assert_eq!(ok("neighbor", json!({ "media": "st:two", "step": 1 })), "st:one");
    assert_eq!(ok("neighbor", json!({ "media": "st:one", "step": -1 })), "st:two");
    assert_eq!(ok("favorite", json!({ "key": "two" })), false);

    // Pictures are only served for addresses Finch shows.
    let key = |u: &str| sha1_smol::Sha1::from(u).digest().to_string();
    assert_eq!(ok("art_url", json!({ "key": key("https://x.test/birds.jpg") })), "https://x.test/birds.jpg");
    assert_eq!(ok("art_url", json!({ "key": key("https://evil.test/a.jpg") })), "");

    // Saved, with the parts this version doesn't know about untouched.
    ok("save", json!({}));
    let saved: Value = serde_json::from_slice(&std::fs::read(dir.join("library.json")).unwrap()).unwrap();
    assert_eq!(saved["kept_for_later"], 7);
    assert_eq!(saved["favorites"].as_array().unwrap().len(), 1);
    assert_eq!(saved["state"]["b2"]["played"], true);
    assert!(!dir.join("place.json").exists());

    assert!(ok("opml_export", json!({})).as_str().unwrap().contains("https://x.test/birds"));
    assert!(err("nonsense", json!({})).contains("nonsense"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Talks to the real directories: `cargo test -- --ignored`.
#[test]
#[ignore = "needs the network"]
fn directories_answer() {
    let dir = std::env::temp_dir().join(format!("finch-mobile-net-{}", std::process::id()));
    ok("start", json!({ "data": dir, "country": "us" }));
    let top = ok("top", json!({}));
    let feed = top[0]["feed"].as_str().unwrap();
    assert!(!ok("show", json!({ "feed": feed }))["items"].as_array().unwrap().is_empty());
    assert!(!ok("stations", json!({ "tag": "jazz" })).as_array().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A request for something not in the library plays what was named, not just whatever the podcast
/// directory lists first.
#[test]
#[ignore = "needs the network"]
fn requests_play_what_was_named() {
    let dir = std::env::temp_dir().join(format!("finch-mobile-ask-{}", std::process::id()));
    ok("start", json!({ "data": dir, "country": "us" }));
    for (words, kind) in [("SomaFM Groove Salad", "st:"), ("Business History", "ep:"), ("The Daily", "ep:"), ("Joe Rogan", "ep:"), ("classic vinyl hd", "st:")] {
        let id = ok("voice", json!({ "q": words }));
        let what = ok("resolve", json!({ "media": id }));
        println!("{words}: {} / {}", what["title"], what["show"]);
        assert!(id.as_str().unwrap().starts_with(kind), "{words} gave {id}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
