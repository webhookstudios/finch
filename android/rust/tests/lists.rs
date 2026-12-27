//! Playlists, and marking episodes as played, against a made-up library in a temporary folder.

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
fn a_road_trip() {
    let dir = std::env::temp_dir().join(format!("finch-lists-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let ep = |id: &str, title: &str, age: i64| json!({ "id": id, "title": title, "date": now - age * 86400, "duration": 1000, "size": 5_000_000, "url": format!("https://x.test/{id}.mp3"), "notes": "Notes" });
    let file = dir.join("b1.mp3");
    std::fs::write(&file, "sound").unwrap();
    let library = json!({
        "podcasts": [
            { "feed": "https://x.test/birds", "title": "The Bird Hour", "image": "https://x.test/birds.jpg", "episodes": [ep("b3", "Wrens", 1), ep("b2", "Finches", 2), ep("b1", "Owls", 3)], "refreshed": now },
            { "feed": "https://x.test/news", "title": "Morning News", "image": "https://x.test/news.jpg", "episodes": [ep("n2", "Tuesday", 4), ep("n1", "Monday", 5)], "refreshed": now },
        ],
        "state": { "b1": { "file": file } },
    });
    std::fs::write(dir.join("library.json"), library.to_string()).unwrap();
    ok("start", json!({ "data": dir, "country": "us" }));

    // Names.
    assert!(err("playlist_new", json!({ "name": "  " })).contains("name"));
    let id = ok("playlist_new", json!({ "name": " Road   trip " }));
    let other = ok("playlist_new", json!({ "name": "Asleep" }));
    assert_ne!(id, other);
    assert!(err("playlist_new", json!({ "name": "road trip" })).contains("already"));
    assert!(err("playlist_rename", json!({ "id": other, "name": "ROAD TRIP" })).contains("already"));
    ok("playlist_rename", json!({ "id": id, "name": "Road Trip" }));

    // Adding: in order, once each, and only real episodes.
    assert_eq!(ok("playlist_add", json!({ "id": id, "episodes": ["n1", "b1", "n1", "nope"] }))["added"], 2);
    assert_eq!(ok("playlist_add", json!({ "id": id, "episodes": ["b2", "b1", "b3"] }))["added"], 2);
    let list = ok("playlist", json!({ "id": id }));
    assert_eq!(ids(&list["items"]), ["n1", "b1", "b2", "b3"]);
    assert_eq!((list["count"].clone(), list["left"].clone(), list["downloaded"].clone(), list["need"].clone(), list["need_bytes"].clone()), (json!(4), json!(4000), json!(1), json!(3), json!(15_000_000)));
    let kept = ok("downloaded", json!({}))["episodes"][0].clone();
    assert!(kept["show_image"].as_str().unwrap().starts_with("https://x.test/"));
    assert_eq!(list["images"], json!(["https://x.test/news.jpg", "https://x.test/birds.jpg"]));
    let all = ok("playlists", json!({ "episode": "b2" }));
    assert_eq!((all[0]["has"].clone(), all[1]["has"].clone()), (json!(true), json!(false)));

    // Order: sorting and moving answer with how it was, and that puts it back.
    let was = ok("playlist_sort", json!({ "id": id, "newest": true }));
    assert_eq!(ids(&ok("playlist", json!({ "id": id }))["items"]), ["b3", "b2", "b1", "n1"]);
    ok("playlist_set", json!({ "id": id, "episodes": was }));
    assert_eq!(ids(&ok("playlist", json!({ "id": id }))["items"]), ["n1", "b1", "b2", "b3"]);

    // Playing goes through it in order, whatever waits in Up Next.
    ok("enqueue", json!({ "id": "n2" }));
    let play = |media: &str| {
        let m = ok("line_up", json!({ "media": media }));
        ok("started", json!({ "media": m }));
        m
    };
    let end = |id: &str| {
        let next = ok("finished", json!({ "id": id }));
        if next != "" {
            ok("started", json!({ "media": next }));
        }
        next
    };
    let me = format!("pl:{}", id.as_str().unwrap());
    assert_eq!(play(&me), "ep:n1");
    assert_eq!(end("n1"), "ep:b1");
    // "Play next" cuts in once, then the playlist goes on where it was.
    ok("enqueue", json!({ "id": "n2", "front": true }));
    assert_eq!(end("b1"), "ep:n2");
    // Stopped and started again partway through the one that cut in: still the playlist after it.
    play("ep:n2");
    assert_eq!(end("n2"), "ep:b2");
    // Taken out while it plays: on to the one that took its place.
    ok("playlist_set", json!({ "id": id, "episodes": ["n1", "b1", "b3"] }));
    assert_eq!(end("b2"), "ep:b3");
    assert_eq!(end("b3"), "");

    // Everything heard: playing it again plays all of it, not just the first.
    assert_eq!(play(&me), "ep:n1");
    assert_eq!(end("n1"), "ep:b1");
    // Coming back to the same episode stays in the playlist; something else leaves it.
    play("ep:b1");
    assert_eq!(end("b1"), "ep:b3");
    play("ep:b2");
    ok("enqueue", json!({ "id": "n2" }));
    assert_eq!(end("b2"), "ep:n2");

    // A tap in the middle goes on from there, passing over what's been heard.
    ok("playlist_set", json!({ "id": id, "episodes": ["n1", "b1", "b2", "b3"] }));
    ok("mark_played", json!({ "id": "b3", "played": false }));
    ok("mark_played", json!({ "id": "n1", "played": false }));
    assert_eq!(play(&format!("{me}/b1")), "ep:b1");
    assert_eq!(end("b1"), "ep:b3");
    // Started and left: that's the one it picks up.
    ok("place", json!({ "id": "b3", "pos": 400.0, "duration": 1000.0 }));
    assert_eq!(play(&me), "ep:b3");
    // "Keep playing" off stops after each one here too.
    ok("set", json!({ "continuous": false }));
    assert_eq!(ok("finished", json!({ "id": "b3" })), "");
    ok("set", json!({ "continuous": true }));
    assert!(err("line_up", json!({ "media": format!("pl:{}", other.as_str().unwrap()) })).contains("empty"));

    // By name, in the car.
    assert_eq!(ok("voice", json!({ "q": "my road trip playlist" })), me);
    assert_eq!(ok("voice", json!({ "q": "road trip" })), me);
    assert_eq!(ok("voice", json!({ "q": "the bird hour" })).as_str().unwrap().split(':').next(), Some("ep"));

    // Marking as played and taking it back: the place in it and Up Next come back too.
    ok("mark_played", json!({ "id": "n1", "played": false }));
    ok("clear_queue", json!({}));
    for e in ["b2", "n1", "n2"] {
        ok("enqueue", json!({ "id": e }));
    }
    ok("place", json!({ "id": "n1", "pos": 250.0, "duration": 1000.0 }));
    let before = ok("mark_played", json!({ "id": "n1", "played": true }));
    assert_eq!(ids(&ok("queue", json!({}))), ["b2", "n2"]);
    assert_eq!(ok("episode", json!({ "id": "n1" }))["played"], true);
    ok("restore", json!({ "before": before }));
    assert_eq!(ids(&ok("queue", json!({}))), ["b2", "n1", "n2"]);
    let e = ok("episode", json!({ "id": "n1" }));
    assert_eq!((e["played"].clone(), e["pos"].clone()), (json!(false), json!(250.0)));
    let before = ok("mark_all_played", json!({ "feed": "https://x.test/news" }));
    assert!(ok("show", json!({ "feed": "https://x.test/news" }))["items"].as_array().unwrap().iter().all(|e| e["played"] == true));
    ok("restore", json!({ "before": before }));
    assert_eq!(ids(&ok("queue", json!({}))), ["b2", "n1", "n2"]);
    ok("mark_all_played", json!({ "feed": "https://x.test/birds", "played": false }));
    assert!(ok("show", json!({ "feed": "https://x.test/birds" }))["items"].as_array().unwrap().iter().all(|e| e["played"] == false));

    // A show offers to go on with the one left partway last, and only that one.
    let birds = || ok("show", json!({ "feed": "https://x.test/birds" }))["resume"].clone();
    assert_eq!(birds(), json!(null));
    for e in ["b1", "b3"] {
        play(&format!("ep:{e}"));
        ok("place", json!({ "id": e, "pos": 300.0, "duration": 1000.0 }));
        assert_eq!(birds(), e);
    }
    // Another show's episode doesn't change that; hearing it does.
    play("ep:n1");
    assert_eq!(birds(), "b3");
    ok("mark_played", json!({ "id": "b3", "played": true }));
    assert_eq!(birds(), "b1");
    ok("mark_played", json!({ "id": "b1", "played": true }));
    assert_eq!(birds(), json!(null));

    // Leaving a show keeps what a playlist has from it, download and all.
    ok("unsubscribe", json!({ "feed": "https://x.test/birds" }));
    let list = ok("playlist", json!({ "id": id }));
    assert_eq!(ids(&list["items"]), ["n1", "b1", "b2", "b3"]);
    assert_eq!(list["items"][1]["show"], "The Bird Hour");
    assert_eq!(list["downloaded"], 1);
    assert!(file.exists());

    // Deleted and back again, in its old place.
    let was = ok("playlist_delete", json!({ "id": id }));
    assert_eq!(ids(&ok("playlists", json!({}))), [other.as_str().unwrap()]);
    ok("playlist_restore", json!({ "was": was }));
    assert_eq!(ids(&ok("playlists", json!({}))), [id.as_str().unwrap(), other.as_str().unwrap()]);

    ok("save", json!({}));
    let saved: Value = serde_json::from_slice(&std::fs::read(dir.join("mobile.json")).unwrap()).unwrap();
    assert_eq!(saved["playlists"][0]["name"], "Road Trip");
    std::fs::remove_dir_all(&dir).unwrap();
}
