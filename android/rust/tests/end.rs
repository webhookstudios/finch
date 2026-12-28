//! When an episode counts as done. Its own file, because Finch starts once in a process.

use finch_mobile::call;
use serde_json::{json, Value};

fn ok(method: &str, args: Value) -> Value {
    let v: Value = serde_json::from_str(&call(method, &args.to_string())).unwrap();
    assert!(v.get("err").is_none(), "{method}: {v}");
    v["ok"].clone()
}

#[test]
fn the_last_ten_seconds() {
    let dir = std::env::temp_dir().join(format!("finch-end-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ep = |id: &str, secs: i64| json!({ "id": id, "title": id, "date": 1_700_000_000, "duration": secs, "url": format!("https://x.test/{id}.mp3") });
    let library = json!({
        "podcasts": [{ "feed": "f", "title": "Show", "episodes": [ep("old", 1800), ep("half", 1800), ep("a", 1800), ep("b", 1800), ep("none", 0)] }],
        "state": { "old": { "pos": 1801.0, "seen": true }, "half": { "pos": 900.0, "seen": true } },
    });
    std::fs::write(dir.join("library.json"), library.to_string()).unwrap();
    // The phone went off nine seconds before the end.
    std::fs::write(dir.join("place.json"), json!({ "id": "b", "pos": 1991.0, "duration": 2000.0 }).to_string()).unwrap();
    ok("start", json!({ "data": dir, "country": "us" }));
    let played = |id: &str| ok("episode", json!({ "id": id }))["played"] == true;
    let place = |id: &str, pos: f64, duration: f64, left: bool| ok("place", json!({ "id": id, "pos": pos, "duration": duration, "left": left }));

    // Stuck at the end from before.
    assert!(played("old") && played("b") && !played("half"));

    // The player knows better than the feed: 200 seconds of ads.
    place("a", 1795.0, 2000.0, true);
    assert!(!played("a"));
    assert_eq!(ok("episode", json!({ "id": "a" }))["duration"], 2000);
    place("a", 1989.0, 2000.0, true);
    assert!(!played("a"));
    // Not while it plays on, and then once it's left.
    place("a", 1990.0, 2000.0, false);
    assert!(!played("a"));
    place("a", 1990.0, 2000.0, true);
    assert!(played("a"));
    // Its last moments don't bring it back.
    place("a", 2000.0, 2000.0, false);
    assert!(played("a"));
    assert_eq!(ok("episode", json!({ "id": "a" }))["pos"], 0.0);

    // A file that doesn't say how long it is: the feed's length will do.
    place("half", 1792.0, 0.0, true);
    assert!(played("half"));
    // And when nobody knows, nothing is guessed.
    place("none", 1792.0, 0.0, true);
    assert!(!played("none"));
    let _ = std::fs::remove_dir_all(&dir);
}
