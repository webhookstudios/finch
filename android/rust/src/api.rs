//! The methods Android can call, by name. The lock on the core is never held during network
//! work, so the screens stay quick while something loads.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use finch_core::directory::{self, StationQuery};
use finch_core::{EpState, Episode, Settings, Show, Station, feeds, net};
use serde_json::{Value, json};

use crate::{fetch, keep};
use crate::core::{Core, Download, Loose, Place, core, downloads, revision, start, touched};

type Answer = Result<Value, String>;

const THEMES: &str = include_str!("../../../crates/sedge-kit/assets/themes.json");
/// How many feeds are read at the same time.
const READERS: usize = 6;

fn s<'a>(a: &'a Value, k: &str) -> &'a str {
    a[k].as_str().unwrap_or("")
}

fn ids(a: &Value, k: &str) -> Vec<String> {
    a[k].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect()
}

pub fn run(method: &str, a: &Value) -> Answer {
    Ok(match method {
        "start" => {
            start(PathBuf::from(s(a, "data")), s(a, "country"));
            let dir = core().map(|c| c.settings.download_dir(&c.data))?;
            std::thread::spawn(move || fetch::sweep(&dir));
            Value::Null
        }
        "themes" => serde_json::from_str(THEMES).map_err(|e| e.to_string())?,
        "revision" => json!(revision()),
        "save" => {
            core()?.save();
            Value::Null
        }

        // ---- settings ----
        "settings" => settings_json(&core()?.settings)?,
        "set" => {
            let mut c = core()?;
            let mut all = serde_json::to_value(&c.settings).map_err(|e| e.to_string())?;
            if let (Some(all), Some(new)) = (all.as_object_mut(), a.as_object()) {
                all.extend(new.clone());
            }
            c.settings = serde_json::from_value(all).map_err(|e| e.to_string())?;
            keep::settle(&mut c.settings, a);
            c.settings.save(&c.data);
            touched();
            settings_json(&c.settings)?
        }

        // ---- what's in the library ----
        "home" => home(&*core()?),
        "shows" => shows(&*core()?),
        "show" => open_show(s(a, "feed"))?,
        "episode" => {
            let c = core()?;
            let l = c.episode(s(a, "id")).ok_or("That episode is no longer listed.")?;
            let mut v = episode_json(&c, &l);
            v["notes"] = json!(l.episode.notes);
            v["link"] = json!(l.episode.link);
            v
        }
        "queue" => {
            let c = core()?;
            json!(queue(&c))
        }
        "downloaded" => {
            let c = core()?;
            json!({ "episodes": downloaded(&c), "bytes": c.lib.download_size() })
        }
        "library_search" => library_search(&*core()?, s(a, "q")),

        // ---- subscriptions ----
        "subscribe" => subscribe(s(a, "feed"))?,
        "unsubscribe" => {
            let files = core()?.leave(s(a, "feed"));
            for f in files {
                remove_file(&f);
            }
            touched();
            Value::Null
        }
        "refresh" => refresh(a["feed"].as_str())?,
        "refresh_due" => {
            let c = core()?;
            json!(c.lib.needs_refresh(c.settings.refresh_hours))
        }
        "opml_import" => opml_import(s(a, "text"))?,
        "opml_export" => json!(feeds::write_opml(&*core()?.lib.shows())),

        // ---- episodes ----
        "mark_played" => {
            let (id, played) = (s(a, "id"), a["played"].as_bool().unwrap_or(true));
            let mut c = core()?;
            let before = states(&c, &[id.to_string()]);
            c.lib.mark_played(id, played);
            // Its download goes a little later, in "tidy", so Undo has everything to put back.
            c.heard(id);
            touched();
            before
        }
        "mark_all_played" => {
            let mut c = core()?;
            let all: Vec<String> = c.lib.show(s(a, "feed")).map(|s| s.episodes.iter().map(|e| e.id.clone()).collect()).unwrap_or_default();
            let before = states(&c, &all);
            if a["played"] == false {
                for id in &all {
                    c.lib.mark_played(id, false);
                }
            } else {
                c.lib.mark_all_played(&all);
            }
            for id in &all {
                c.heard(id);
            }
            touched();
            before
        }
        "restore" => {
            let was: Before = serde_json::from_value(a["before"].clone()).map_err(|e| e.to_string())?;
            let mut c = core()?;
            c.lib.restore_states(was.states);
            for (at, id) in was.queue {
                if !c.lib.queue.contains(&id) {
                    let at = at.min(c.lib.queue.len());
                    c.lib.queue.insert(at, id);
                }
            }
            touched();
            Value::Null
        }
        "clear_new" => {
            let mut c = core()?;
            let all: Vec<String> = c.lib.new_episodes().iter().map(|(_, e)| e.id.clone()).collect();
            let before = states(&c, &all);
            c.lib.mark_seen(&all);
            touched();
            before
        }
        "enqueue" => {
            let (id, front) = (s(a, "id"), a["front"].as_bool().unwrap_or(false));
            let mut c = core()?;
            c.keep_loose(id);
            c.lib.enqueue(id, front);
            if let (true, Some(line)) = (front, c.mobile.line.as_mut()) {
                line.first.push(id.to_string());
            }
            touched();
            Value::Null
        }
        "dequeue" => {
            core()?.lib.dequeue(s(a, "id"));
            touched();
            Value::Null
        }
        "move" => {
            core()?.lib.move_in_queue(s(a, "id"), a["by"].as_i64().unwrap_or(0) as isize);
            touched();
            Value::Null
        }
        "clear_queue" => {
            core()?.lib.clear_queue();
            touched();
            Value::Null
        }

        // ---- playlists ----
        "playlists" => {
            let c = core()?;
            let with = s(a, "episode");
            json!(c.mobile.playlists.iter().map(|p| {
                let mut v = c.playlist_json(p).0;
                v["has"] = json!(p.episodes.iter().any(|e| e == with));
                v
            }).collect::<Vec<_>>())
        }
        "playlist" => {
            let c = core()?;
            let (mut v, all) = c.playlist_json(c.playlist(s(a, "id"))?);
            v["items"] = json!(all.into_iter().map(|mut l| { l.episode.notes.clear(); episode_json(&c, &l) }).collect::<Vec<_>>());
            v
        }
        "playlist_new" => changed(|c| Ok(json!(c.playlist_new(s(a, "name"))?)))?,
        "playlist_rename" => changed(|c| Ok(json!(c.playlist_rename(s(a, "id"), s(a, "name"))?)))?,
        "playlist_delete" => changed(|c| c.playlist_delete(s(a, "id")))?,
        "playlist_restore" => changed(|c| Ok(json!(c.playlist_restore(&a["was"])?)))?,
        "playlist_add" => changed(|c| c.playlist_add(s(a, "id"), &ids(a, "episodes")))?,
        // These answer with the order it had, for Undo.
        "playlist_set" => changed(|c| Ok(json!(c.playlist_set(s(a, "id"), ids(a, "episodes"))?)))?,
        "playlist_sort" => changed(|c| Ok(json!(c.playlist_sort(s(a, "id"), a["newest"] == true)?)))?,
        "playlist_download" => changed(|c| Ok(json!(c.playlist_download(s(a, "id"))?)))?,
        "playlist_let_go" => changed(|c| Ok(json!(c.playlist_let_go(s(a, "id"), a["files"] == true, playing(a))?)))?,
        // The newest episodes of every show, to pick from.
        "newest" => newest(&*core()?, s(a, "q")),

        // ---- playing ----
        "line_up" => json!(core()?.line_up(s(a, "media"))?),
        "resolve" => resolve(&*core()?, s(a, "media"))?,
        "started" => {
            started(s(a, "media"))?;
            Value::Null
        }
        "place" => {
            let p = Place { id: s(a, "id").into(), pos: a["pos"].as_f64().unwrap_or(0.0), duration: a["duration"].as_f64().unwrap_or(0.0) };
            let mut c = core()?;
            c.lib.set_position(&p.id, p.pos, p.duration);
            // Close to the end counts as heard.
            c.heard(&p.id);
            c.write("place.json", &p);
            Value::Null
        }
        "finished" => {
            let id = s(a, "id");
            let mut c = core()?;
            c.lib.mark_played(id, true);
            c.ended(id);
            touched();
            let next = if c.settings.continuous { c.follows() } else { None };
            json!(next.map(|id| format!("ep:{id}")).unwrap_or_default())
        }
        "last" => {
            let c = core()?;
            match left_off(&c) {
                "" => Value::Null,
                last => resolve(&c, last).unwrap_or(Value::Null),
            }
        }
        // Taken out of the player by hand, so it isn't offered again; or put back, with Undo.
        "leave_off" => {
            core()?.mobile.last = s(a, "media").to_string();
            touched();
            Value::Null
        }
        "neighbor" => json!(neighbor(&*core()?, s(a, "media"), a["step"].as_i64().unwrap_or(1))),
        "voice" => voice(s(a, "q"))?,

        // ---- directories ----
        "top" => {
            let country = core()?.settings.country.clone();
            let found = directory::top_podcasts(&country)?;
            json!(found_shows(&*core()?, &found))
        }
        "search_podcasts" => {
            let country = core()?.settings.country.clone();
            let found = directory::search_podcasts(s(a, "q"), &country)?;
            json!(found_shows(&*core()?, &found))
        }
        "radio" => {
            let c = core()?;
            json!({
                "favorites": c.lib.favorites.iter().map(|x| station_json(&c, x)).collect::<Vec<_>>(),
                "recent": c.lib.recent.iter().map(|x| station_json(&c, x)).collect::<Vec<_>>(),
                "genres": directory::GENRES,
            })
        }
        "stations" => {
            let found = directory::stations(&StationQuery { name: s(a, "name").into(), tag: s(a, "tag").into(), countrycode: s(a, "country").into() })?;
            let mut c = core()?;
            keep_stations(&mut c, &found);
            json!(found.iter().map(|x| station_json(&c, x)).collect::<Vec<_>>())
        }
        "countries" => json!(directory::countries()?.into_iter().map(|(code, name)| json!({ "code": code, "name": name })).collect::<Vec<_>>()),
        "favorite" => {
            let mut c = core()?;
            let st = c.station(s(a, "key")).ok_or("That station is no longer listed.")?;
            c.stations.insert(st.key(), st.clone());
            c.lib.toggle_favorite(&st);
            touched();
            json!(c.lib.is_favorite(&st))
        }
        "clear_recent" => {
            core()?.lib.clear_recent();
            touched();
            Value::Null
        }

        // ---- downloads ----
        "download_wait" => {
            let mut c = core()?;
            for id in ids(a, "ids") {
                c.keep_loose(&id);
                // Asked for by the person, it's theirs to keep. Waiting again changes nothing.
                if let Some(auto) = a["auto"].as_bool() {
                    c.mobile.due.retain(|x| *x != id);
                    c.mobile.auto.retain(|x| *x != id);
                    if auto {
                        c.mobile.auto.push(id.clone());
                    }
                }
                downloads().entry(id).or_insert_with(|| Download { progress: 0.0, waiting: true, cancel: Default::default(), discard: Default::default() });
            }
            touched();
            Value::Null
        }
        "download" => download(s(a, "id"))?,
        // With "keep", only for now: the next try goes on from there.
        "download_stop" => {
            let keep = a["keep"] == true;
            let stopped = downloads().remove(s(a, "id"));
            if let Some(d) = &stopped {
                d.discard.store(!keep, Ordering::Relaxed);
                d.cancel.store(true, Ordering::Relaxed);
            }
            if !keep && stopped.is_none_or(|d| d.waiting) {
                if let Ok((_, path)) = source(s(a, "id")) {
                    fetch::discard(&path);
                }
            }
            touched();
            Value::Null
        }
        "download_delete" => {
            core()?.drop_file(s(a, "id"));
            touched();
            Value::Null
        }
        "storage" => core()?.storage(),
        "download_clear" => changed(|c| Ok(json!(c.clear_downloads(a["heard"] == true, playing(a)))))?,
        "tidy" => {
            let gone = core()?.tidy(playing(a), finch_core::store::now());
            if gone {
                touched();
            }
            json!(gone)
        }
        "auto_show" => {
            let mut c = core()?;
            c.set_auto(s(a, "feed"), a["on"] == true);
            touched();
            settings_json(&c.settings)?
        }
        "auto_latest" => json!(core()?.latest()),
        "download_progress" => {
            let d = downloads();
            json!(d.iter().map(|(k, v)| (k.clone(), json!(if v.waiting { -2.0 } else { v.progress }))).collect::<serde_json::Map<_, _>>())
        }

        "art_url" => json!(art_url(&*core()?, s(a, "key"))),
        other => return Err(format!("Unknown method {other}.")),
    })
}

fn settings_json(x: &Settings) -> Answer {
    let mut v = serde_json::to_value(x).map_err(|e| e.to_string())?;
    keep::complete(x, &mut v);
    Ok(v)
}

/// The media id in the player, as an episode's own id.
fn playing(a: &Value) -> &str {
    s(a, "playing").strip_prefix("ep:").unwrap_or("")
}

fn changed(f: impl FnOnce(&mut Core) -> Answer) -> Answer {
    let v = f(&mut *core()?)?;
    touched();
    Ok(v)
}

/// How episodes were before something changed them, for Undo.
#[derive(serde::Serialize, serde::Deserialize)]
struct Before {
    states: Vec<(String, Option<EpState>)>,
    /// The ones in Up Next, and where in it.
    queue: Vec<(usize, String)>,
}

fn states(c: &Core, ids: &[String]) -> Value {
    json!(Before {
        states: ids.iter().map(|i| (i.clone(), c.lib.state.get(i).cloned())).collect(),
        queue: c.lib.queue.iter().enumerate().filter(|(_, q)| ids.contains(q)).map(|(i, q)| (i, q.clone())).collect(),
    })
}

// ---- turning records into what the screens show ----------------------------------------------

fn episode_json(c: &Core, l: &Loose) -> Value {
    let e = &l.episode;
    let st = c.lib.st(&e.id);
    let dl = downloads().get(&e.id).map(|d| if d.waiting { -2.0 } else { d.progress });
    json!({
        "id": e.id,
        "feed": l.feed,
        "show": l.show,
        "title": e.title,
        "image": if e.image.is_empty() { &l.image } else { &e.image },
        "show_image": l.image,
        "date": e.date,
        "duration": e.duration,
        "size": e.size,
        "video": e.is_video(),
        "pos": st.pos.unwrap_or(0.0),
        "played": st.played,
        "fresh": c.lib.show(&l.feed).is_some() && c.lib.is_new(e),
        "queued": c.lib.queue.contains(&e.id),
        "downloaded": st.file.is_some(),
        "downloading": dl,
    })
}

fn of(c: &Core, show: &Show, e: &Episode) -> Value {
    episode_json(c, &Loose { feed: show.feed.clone(), show: show.title.clone(), image: show.image.clone(), episode: Episode { notes: String::new(), ..e.clone() } })
}

fn show_json(c: &Core, x: &Show) -> Value {
    json!({
        "feed": x.feed,
        "title": x.title,
        "author": x.author,
        "image": x.image,
        "genre": x.genre,
        "episodes": x.episodes.len(),
        "fresh": x.episodes.iter().filter(|e| c.lib.is_new(e)).count(),
        "left": x.episodes.iter().filter(|e| !c.lib.st(&e.id).played).count(),
        "subscribed": c.lib.is_subscribed(&x.feed),
        "auto": c.lib.is_subscribed(&x.feed) && c.is_auto(&x.feed),
        "newest": x.episodes.first().map(|e| e.date).unwrap_or(0),
    })
}

fn found_shows(c: &Core, found: &[Show]) -> Vec<Value> {
    found
        .iter()
        .map(|x| {
            let mut v = show_json(c, x);
            v["fresh"] = json!(0);
            v
        })
        .collect()
}

fn station_json(c: &Core, x: &Station) -> Value {
    json!({
        "key": x.key(),
        "name": x.name,
        "url": x.url,
        "image": x.favicon,
        "tags": x.tags,
        "country": x.country,
        "code": x.countrycode,
        "codec": x.codec,
        "bitrate": x.bitrate,
        "homepage": x.homepage,
        "favorite": c.lib.is_favorite(x),
    })
}

fn queue(c: &Core) -> Vec<Value> {
    c.lib.queue.iter().filter_map(|id| c.episode(id)).map(|l| episode_json(c, &l)).collect()
}

/// The episode of a show that was left partway most recently.
fn unfinished(c: &Core, x: &Show) -> Option<String> {
    let going = |e: &&Episode| {
        let st = c.lib.st(&e.id);
        !st.played && st.pos.is_some_and(|p| p > 5.0)
    };
    let latest = c.mobile.recent.iter().find_map(|id| x.episodes.iter().filter(going).find(|e| e.id == *id));
    // Ones from a computer's library don't say when they were played, so the newest stands in.
    latest.or_else(|| x.episodes.iter().find(going)).map(|e| e.id.clone())
}

fn in_progress(c: &Core) -> Vec<Value> {
    let going = |id: &str| {
        let st = c.lib.st(id);
        !st.played && st.pos.is_some_and(|p| p > 5.0)
    };
    let mut out: Vec<Value> = c.mobile.recent.iter().filter(|id| going(id)).filter_map(|id| c.episode(id)).map(|l| episode_json(c, &l)).collect();
    // From a library brought over from a computer, which doesn't note when things were played.
    if out.len() < 10 {
        let known: Vec<&String> = c.mobile.recent.iter().collect();
        let mut rest: Vec<(&Show, &Episode)> =
            c.lib.podcasts.iter().flat_map(|s| s.episodes.iter().filter(|e| !known.contains(&&e.id) && going(&e.id)).map(move |e| (s, e))).collect();
        rest.sort_by(|a, b| b.1.date.cmp(&a.1.date));
        out.extend(rest.into_iter().take(10).map(|(s, e)| of(c, s, e)));
    }
    out.truncate(10);
    out
}

fn home(c: &Core) -> Value {
    json!({
        "going": in_progress(c),
        "queue": queue(c),
        "fresh": c.lib.new_episodes().into_iter().take(100).map(|(s, e)| of(c, s, e)).collect::<Vec<_>>(),
        "shows": c.lib.podcasts.len(),
        "stations": c.lib.favorites.iter().chain(c.lib.recent.iter().filter(|r| !c.lib.is_favorite(r))).take(8).map(|x| station_json(c, x)).collect::<Vec<_>>(),
    })
}

fn newest(c: &Core, q: &str) -> Value {
    let asked = words(q);
    let mut all: Vec<(&Show, &Episode)> = c
        .lib
        .podcasts
        .iter()
        .flat_map(|x| x.episodes.iter().filter(|e| q.trim().is_empty() || fit(&asked, &e.title) > 0.0 || fit(&asked, &x.title) > 0.0).map(move |e| (x, e)))
        .collect();
    all.sort_by(|a, b| b.1.date.cmp(&a.1.date));
    json!(all.into_iter().take(150).map(|(x, e)| of(c, x, e)).collect::<Vec<_>>())
}

fn shows(c: &Core) -> Value {
    json!(c.lib.shows().iter().map(|x| show_json(c, x)).collect::<Vec<_>>())
}

fn downloaded(c: &Core) -> Vec<Value> {
    let going: Vec<String> = downloads().keys().cloned().collect();
    let has = |id: &String| c.lib.st(id).file.is_some() || going.contains(id);
    let mut out: Vec<Value> = c.lib.downloaded(&|id| going.iter().any(|g| g == id)).into_iter().map(|(s, e)| of(c, s, e)).collect();
    out.extend(c.mobile.loose.iter().filter(|l| c.lib.episode(&l.episode.id).is_none() && has(&l.episode.id)).map(|l| episode_json(c, l)));
    out
}

fn open_show(feed: &str) -> Answer {
    if core()?.show(feed).is_none() {
        let show = read_feed(feed)?;
        core()?.remember_preview(show);
    }
    let c = core()?;
    let x = c.show(feed).ok_or("That show couldn't be opened.")?;
    let mut v = show_json(&c, x);
    v["resume"] = json!(unfinished(&c, x));
    v["description"] = json!(x.description);
    v["link"] = json!(x.link);
    v["items"] = json!(x.episodes.iter().map(|e| of(&c, x, e)).collect::<Vec<_>>());
    Ok(v)
}

// ---- reading feeds ---------------------------------------------------------------------------

fn read_feed(feed: &str) -> Result<Show, String> {
    net::fetch(feed).and_then(|d| feeds::parse(&d, feed))
}

/// Reads many feeds, a few at a time, and hands each to `each` as it arrives.
fn read_all(list: Vec<String>, each: impl Fn(Result<Show, String>) + Sync) {
    let list = std::sync::Mutex::new(list);
    std::thread::scope(|scope| {
        for _ in 0..READERS {
            scope.spawn(|| {
                loop {
                    let next = list.lock().unwrap_or_else(|e| e.into_inner()).pop();
                    let Some(feed) = next else { break };
                    each(read_feed(&feed));
                }
            });
        }
    });
}

fn subscribe(feed: &str) -> Answer {
    let feed = feed.trim();
    if core()?.lib.is_subscribed(feed) {
        return Ok(json!({ "feed": feed }));
    }
    let ready = core()?.previews.iter().find(|x| x.feed == feed).cloned();
    let show = match ready {
        Some(x) => x,
        None => read_feed(feed)?,
    };
    let title = show.title.clone();
    core()?.lib.subscribe(show);
    touched();
    Ok(json!({ "feed": feed, "title": title }))
}

fn refresh(only: Option<&str>) -> Answer {
    let list: Vec<String> = match only {
        Some(f) => vec![f.to_string()],
        None => core()?.lib.podcasts.iter().map(|p| p.feed.clone()).collect(),
    };
    let asked = list.len();
    let (fresh, failed) = (std::sync::Mutex::new(Vec::<String>::new()), std::sync::atomic::AtomicUsize::new(0));
    read_all(list, |r| match r {
        Ok(show) => {
            if let Ok(mut c) = core() {
                let new = c.renew(show);
                c.arrived(&new);
                fresh.lock().unwrap_or_else(|e| e.into_inner()).extend(new);
            }
        }
        Err(_) => {
            failed.fetch_add(1, Ordering::Relaxed);
        }
    });
    touched();
    let failed = failed.into_inner();
    if asked > 0 && failed == asked {
        return Err("Couldn't check for new episodes. Is this phone online?".into());
    }
    let fresh = fresh.into_inner().unwrap_or_else(|e| e.into_inner());
    let wanted = core()?.due();
    Ok(json!({ "new": fresh.len(), "download": wanted, "failed": failed }))
}

fn opml_import(text: &str) -> Answer {
    let mut list = feeds::read_opml(text.as_bytes())?;
    let found = list.len();
    {
        let c = core()?;
        list.retain(|f| !c.lib.is_subscribed(f));
    }
    let known = found - list.len();
    let (added, failed) = (std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0));
    read_all(list, |r| match (r, core()) {
        (Ok(show), Ok(mut c)) => {
            c.lib.subscribe(show);
            added.fetch_add(1, Ordering::Relaxed);
            touched();
        }
        _ => {
            failed.fetch_add(1, Ordering::Relaxed);
        }
    });
    Ok(json!({ "added": added.into_inner(), "failed": failed.into_inner(), "known": known }))
}

// ---- playing ---------------------------------------------------------------------------------

fn resolve(c: &Core, media: &str) -> Answer {
    if let Some(id) = media.strip_prefix("ep:") {
        let l = c.episode(id).ok_or("That episode is no longer listed.")?;
        let st = c.lib.st(id);
        let mut v = episode_json(c, &l);
        v["media"] = json!(media);
        v["uri"] = json!(c.lib.play_location(&l.episode));
        v["start"] = json!(if st.played { 0.0 } else { st.pos.unwrap_or(0.0) });
        v["live"] = json!(false);
        v["mime"] = json!(l.episode.mime);
        return Ok(v);
    }
    let key = media.strip_prefix("st:").ok_or("Finch can't play that.")?;
    let x = c.station(key).ok_or("That station is no longer listed.")?;
    let mut v = station_json(c, &x);
    v["media"] = json!(media);
    v["uri"] = json!(x.url);
    v["title"] = json!(x.name);
    v["show"] = json!(if x.country.is_empty() { "Radio".to_string() } else { x.country.clone() });
    v["start"] = json!(0.0);
    v["live"] = json!(true);
    Ok(v)
}

/// What was in the player last, or nothing if it was heard to the end. Starting a heard
/// episode again makes it unheard, so one that's played is done.
fn left_off(c: &Core) -> &str {
    match c.mobile.last.strip_prefix("ep:") {
        Some(id) if c.lib.st(id).played => "",
        _ => &c.mobile.last,
    }
}

fn started(media: &str) -> Result<(), String> {
    let mut c = core()?;
    if let Some(id) = media.strip_prefix("ep:") {
        if c.lib.st(id).played {
            c.lib.mark_played(id, false);
        }
        c.lib.mark_seen(&[id.to_string()]);
        c.lib.dequeue(id);
        c.played_episode(id);
    } else if let Some(x) = media.strip_prefix("st:").and_then(|k| c.station(k)) {
        c.lib.played_station(&x);
        c.mobile.last = media.to_string();
        std::thread::spawn(move || directory::count_click(&x.uuid));
    }
    touched();
    Ok(())
}

/// The station before or after this one, among the favorites if it's one, else the recent ones.
fn neighbor(c: &Core, media: &str, step: i64) -> String {
    let Some(key) = media.strip_prefix("st:") else { return String::new() };
    let list = if c.lib.favorites.iter().any(|x| x.key() == key) { &c.lib.favorites } else { &c.lib.recent };
    let n = list.len() as i64;
    match list.iter().position(|x| x.key() == key) {
        Some(i) if n > 1 => format!("st:{}", list[(i as i64 + step).rem_euclid(n) as usize].key()),
        _ => c.lib.favorites.iter().find(|x| x.key() != key).map(|x| format!("st:{}", x.key())).unwrap_or_default(),
    }
}

fn keep_stations(c: &mut Core, found: &[Station]) {
    if c.stations.len() > 600 {
        c.stations.clear();
    }
    c.stations.extend(found.iter().map(|x| (x.key(), x.clone())));
}

// ---- searching -------------------------------------------------------------------------------

/// Lowercase words, without the ones people say around a name ("play the latest … podcast").
fn words(text: &str) -> Vec<String> {
    const FILLER: &[&str] =
        &["the", "a", "an", "playlist", "podcast", "podcasts", "show", "radio", "station", "latest", "newest", "last", "episode", "episodes", "of", "from", "on", "in", "finch", "play", "my", "some"];
    let all: Vec<String> = text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect();
    let kept: Vec<String> = all.iter().filter(|w| !FILLER.contains(&w.as_str())).cloned().collect();
    if kept.is_empty() { all } else { kept }
}

/// How well `title` answers the words asked for: 0 for no match, 1 for exactly that name.
fn fit(asked: &[String], title: &str) -> f32 {
    let has = words(title);
    if asked.is_empty() || has.is_empty() {
        return 0.0;
    }
    let hit = asked.iter().filter(|w| has.iter().any(|h| h == *w || (w.len() > 3 && h.starts_with(w.as_str())))).count();
    if hit < asked.len() {
        return 0.0;
    }
    asked.len() as f32 / has.len().max(asked.len()) as f32
}

fn library_search(c: &Core, q: &str) -> Value {
    let asked = words(q);
    let mut found: Vec<(f32, &Show)> = c.lib.podcasts.iter().map(|x| (fit(&asked, &x.title), x)).filter(|x| x.0 > 0.0).collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut eps: Vec<(&Show, &Episode)> =
        c.lib.podcasts.iter().flat_map(|x| x.episodes.iter().filter(|e| fit(&asked, &e.title) > 0.0).map(move |e| (x, e))).collect();
    eps.sort_by(|a, b| b.1.date.cmp(&a.1.date));
    json!({
        "shows": found.iter().map(|(_, x)| show_json(c, x)).collect::<Vec<_>>(),
        "episodes": eps.into_iter().take(40).map(|(x, e)| of(c, x, e)).collect::<Vec<_>>(),
        "stations": c.lib.favorites.iter().chain(c.lib.recent.iter().filter(|r| !c.lib.is_favorite(r))).filter(|x| fit(&asked, &x.name) > 0.0).map(|x| station_json(c, x)).collect::<Vec<_>>(),
    })
}

/// The episode a person most likely means by a show's name: the one they're partway through,
/// else the newest they haven't heard, else the newest.
fn pick(c: &Core, x: &Show) -> Option<String> {
    let id = c
        .mobile
        .recent
        .iter()
        .find(|id| x.episodes.iter().any(|e| e.id == **id) && !c.lib.st(id).played && c.lib.st(id).pos.is_some())
        .or_else(|| x.episodes.iter().find(|e| !c.lib.st(&e.id).played).map(|e| &e.id))
        .or_else(|| x.episodes.first().map(|e| &e.id))?;
    Some(format!("ep:{id}"))
}

/// The first show, in the directory's own order, that goes by the name asked for.
fn named<'a>(asked: &[String], shows: &'a [Show]) -> Option<&'a Show> {
    shows.iter().find(|x| fit(asked, &x.title) > 0.0 || fit(asked, &x.author) > 0.0)
}

/// Turns something said out loud ("play … on Finch") into one thing to play. The person's own
/// shows and stations win; after that, the directories are asked.
fn voice(q: &str) -> Answer {
    let asked = words(q);
    let lower = q.to_lowercase();
    let radio_first = ["radio", "station", " fm", " am"].iter().any(|w| lower.contains(w));
    {
        let c = core()?;
        if q.trim().is_empty() {
            let next = [left_off(&c).to_string()]
                .into_iter()
                .filter(|m| !m.is_empty() && resolve(&c, m).is_ok())
                .chain(c.lib.queue.first().map(|q| format!("ep:{q}")))
                .chain(c.lib.new_episodes().first().map(|(_, e)| format!("ep:{}", e.id)))
                .chain(c.lib.favorites.first().map(|x| format!("st:{}", x.key())))
                .next();
            return Ok(json!(next.unwrap_or_default()));
        }
        let show = c.lib.podcasts.iter().map(|x| (fit(&asked, &x.title), x)).filter(|x| x.0 > 0.0).max_by(|a, b| a.0.total_cmp(&b.0));
        let list = c.mobile.playlists.iter().filter(|p| !p.episodes.is_empty()).map(|p| (fit(&asked, &p.name), p)).filter(|x| x.0 > 0.0).max_by(|a, b| a.0.total_cmp(&b.0));
        // A playlist has a name the person made up, so its whole name means that, or the word itself.
        if let Some((f, p)) = list {
            if f == 1.0 || lower.contains("playlist") {
                return Ok(json!(format!("pl:{}", p.id)));
            }
        }
        let station = c.lib.favorites.iter().chain(&c.lib.recent).map(|x| (fit(&asked, &x.name), x)).filter(|x| x.0 > 0.0).max_by(|a, b| a.0.total_cmp(&b.0));
        let (sf, tf) = (show.map_or(0.0, |x| x.0), station.map_or(0.0, |x| x.0));
        if tf > 0.0 && (radio_first || tf > sf) {
            return Ok(json!(format!("st:{}", station.unwrap().1.key())));
        }
        if let Some(id) = show.and_then(|(_, x)| pick(&c, x)) {
            return Ok(json!(id));
        }
        let mut eps: Vec<&Episode> = c.lib.podcasts.iter().flat_map(|x| &x.episodes).filter(|e| fit(&asked, &e.title) > 0.0).collect();
        eps.sort_by_key(|e| std::cmp::Reverse(e.date));
        if let Some(e) = eps.first() {
            return Ok(json!(format!("ep:{}", e.id)));
        }
    }
    let term = asked.join(" ");
    let from_radio = || -> Result<Option<String>, String> {
        let as_name = directory::stations(&StationQuery { name: term.clone(), ..Default::default() })?;
        let found = if as_name.is_empty() { directory::stations(&StationQuery { tag: term.clone(), ..Default::default() })? } else { as_name };
        let mut c = core()?;
        keep_stations(&mut c, &found);
        Ok(found.first().map(|x| format!("st:{}", x.key())))
    };
    let look = || -> Result<Vec<Show>, String> {
        let country = core()?.settings.country.clone();
        directory::search_podcasts(&term, &country)
    };
    let newest = |x: &Show| -> Result<Option<String>, String> {
        let show = read_feed(&x.feed)?;
        let mut c = core()?;
        let id = pick(&c, &show);
        c.remember_preview(show);
        Ok(id)
    };
    let found = if radio_first {
        match from_radio()? {
            Some(x) => Some(x),
            None => look()?.first().map(newest).transpose()?.flatten(),
        }
    } else {
        // The podcast directory always answers with something, so a show only comes before the
        // stations when it, or whoever makes it, has the name that was said.
        let shows = look()?;
        match named(&asked, &shows) {
            Some(x) => newest(x)?,
            None => match from_radio() {
                Ok(Some(x)) => Some(x),
                _ => shows.first().map(newest).transpose()?.flatten(),
            },
        }
    };
    found.map(|m| json!(m)).ok_or_else(|| format!("Finch couldn't find “{}”.", q.trim()))
}

// ---- downloads -------------------------------------------------------------------------------

fn remove_file(path: &str) {
    let _ = std::fs::remove_file(path);
    if let Some(dir) = Path::new(path).parent() {
        let _ = std::fs::remove_dir(dir);
    }
}

/// Downloads one episode and returns when it's done.
/// Where an episode comes from and where its download goes.
fn source(id: &str) -> Result<(String, PathBuf), String> {
    let c = core()?;
    let l = c.episode(id).ok_or("That episode is no longer listed.")?;
    let dir = c.settings.download_dir(&c.data);
    let path = c.lib.download_path(id, &dir).unwrap_or_else(|| dir.join("Other").join(format!("{id}.{}", if l.episode.is_video() { "mp4" } else { "mp3" })));
    Ok((l.episode.url.clone(), path))
}

fn download(id: &str) -> Answer {
    if core()?.lib.st(id).file.is_some() {
        downloads().remove(id);
        return Ok(Value::Null);
    }
    let (url, path) = source(id)?;
    let (cancel, discard) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    downloads().insert(id.to_string(), Download { progress: 0.0, waiting: false, cancel: cancel.clone(), discard: discard.clone() });
    touched();
    let result = fetch::fetch(
        &url,
        &path,
        |got, total| {
            if let Some(d) = downloads().get_mut(id) {
                d.progress = if total > 0 { got as f32 / total as f32 } else { -1.0 };
            }
        },
        || !cancel.load(Ordering::Relaxed),
    );
    // A stop already took this out of the list, and a new try may have put it back.
    if !cancel.load(Ordering::Relaxed) {
        downloads().remove(id);
    }
    if result.is_ok() {
        core()?.lib.set_file(id, &path);
    } else if discard.load(Ordering::Relaxed) {
        fetch::discard(&path);
    }
    touched();
    match result {
        Ok(_) => Ok(Value::Null),
        Err(_) if cancel.load(Ordering::Relaxed) => Ok(Value::Null),
        Err(e) => Err(e),
    }
}

// ---- pictures --------------------------------------------------------------------------------

pub fn art_key(url: &str) -> String {
    let mut h = sha1_smol::Sha1::new();
    h.update(url.as_bytes());
    h.digest().to_string()
}

/// The picture behind a key. Only pictures Finch itself shows have one, so other apps can't use
/// Finch to fetch addresses of their choosing.
fn art_url(c: &Core, key: &str) -> String {
    let shows = c.lib.podcasts.iter().chain(&c.previews);
    let urls = shows
        .flat_map(|x| std::iter::once(&x.image).chain(x.episodes.iter().map(|e| &e.image)))
        .chain(c.lib.favorites.iter().chain(&c.lib.recent).chain(c.stations.values()).map(|x| &x.favicon))
        .chain(c.mobile.loose.iter().flat_map(|l| [&l.image, &l.episode.image]));
    urls.filter(|u| !u.is_empty()).find(|u| art_key(u) == key).cloned().unwrap_or_default()
}
