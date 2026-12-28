//! What Finch holds while it runs on a phone: the shared library and settings, shows that were
//! opened but not subscribed to, stations seen in searches, and downloads under way.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use finch_core::{EpState, Episode, Library, Settings, Show, Station};
use serde::{Deserialize, Serialize};

use crate::lists::{Line, Playlist};

/// An episode that was played without subscribing, with enough of its show to display it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Loose {
    pub feed: String,
    pub show: String,
    pub image: String,
    pub episode: Episode,
}

/// Things only the phone version keeps (mobile.json).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mobile {
    /// The last thing played, as a media id, so the phone and the car can pick it back up.
    pub last: String,
    /// Episode ids, latest played first.
    pub recent: Vec<String>,
    pub loose: Vec<Loose>,
    pub playlists: Vec<Playlist>,
    pub line: Option<Line>,
    /// New episodes that should still download on their own.
    pub due: Vec<String>,
    /// Ones that did, which is what the number to keep counts.
    pub auto: Vec<String>,
    /// When a downloaded episode was heard, in seconds since 1970.
    pub heard: HashMap<String, i64>,
    /// How long started episodes really are, in seconds. Feeds often leave out the ads in them.
    pub lengths: HashMap<String, f64>,
}

/// What's left when an episode counts as done, in seconds.
const END: f64 = 10.0;

/// Where playback is, written every few seconds. Saving the whole library that often would be
/// slow and wear on the phone's storage, so this small file covers the time in between.
#[derive(Serialize, Deserialize)]
pub struct Place {
    pub id: String,
    pub pos: f64,
    pub duration: f64,
}

pub struct Core {
    pub lib: Library,
    pub settings: Settings,
    pub mobile: Mobile,
    pub data: PathBuf,
    pub previews: Vec<Show>,
    pub stations: HashMap<String, Station>,
}

pub struct Download {
    /// 0 to 1, or -1 while the size isn't known.
    pub progress: f32,
    pub waiting: bool,
    pub cancel: Arc<AtomicBool>,
    /// Stopped by the person, so what was fetched so far isn't kept.
    pub discard: Arc<AtomicBool>,
}

static CORE: OnceLock<Mutex<Core>> = OnceLock::new();
static DOWNLOADS: OnceLock<Mutex<HashMap<String, Download>>> = OnceLock::new();
static REVISION: AtomicU64 = AtomicU64::new(1);
static SAVER: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

pub fn start(data: PathBuf, country: &str) {
    CORE.get_or_init(|| {
        let _ = std::fs::create_dir_all(&data);
        let first_run = !data.join("settings.json").exists();
        let mut settings = Settings::load(&data);
        if first_run {
            if country.len() == 2 {
                settings.country = country.to_uppercase();
            }
            settings.save(&data);
        }
        let lib = Library::load(&data);
        let mobile = std::fs::read(data.join("mobile.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        std::thread::spawn(save_loop);
        let mut c = Core { lib, settings, mobile, data, previews: Vec::new(), stations: HashMap::new() };
        if let Some(p) = std::fs::read(c.data.join("place.json")).ok().and_then(|b| serde_json::from_slice::<Place>(&b).ok()) {
            c.place(&p, true);
        }
        c.finish_ended();
        Mutex::new(c)
    });
}

pub fn core() -> Result<MutexGuard<'static, Core>, String> {
    let c = CORE.get().ok_or("Finch isn't ready yet.")?;
    Ok(c.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn downloads() -> MutexGuard<'static, HashMap<String, Download>> {
    DOWNLOADS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

pub fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}

/// Something visible changed: screens reload, and the files are saved shortly.
pub fn touched() {
    REVISION.fetch_add(1, Ordering::Relaxed);
    *SAVER.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
    SAVER.1.notify_one();
}

fn save_loop() {
    loop {
        let mut due = SAVER.0.lock().unwrap_or_else(|e| e.into_inner());
        while !*due {
            due = SAVER.1.wait(due).unwrap_or_else(|e| e.into_inner());
        }
        *due = false;
        drop(due);
        // Several changes in a row become one save.
        std::thread::sleep(Duration::from_millis(700));
        if let Ok(mut c) = core() {
            c.save();
        }
    }
}

impl Core {
    pub fn save(&mut self) {
        let lib = &self.lib;
        self.mobile.lengths.retain(|id, _| lib.st(id).pos.is_some());
        self.lib.save();
        if !self.lib.is_dirty() {
            let _ = std::fs::remove_file(self.data.join("place.json"));
        }
        self.write("mobile.json", &self.mobile);
    }

    /// How long an episode is: what the player found, or else what its feed says. 0 when neither knows.
    pub fn length(&self, id: &str, listed: i64) -> f64 {
        self.mobile.lengths.get(id).copied().unwrap_or(listed as f64)
    }

    /// Notes how far an episode is. One that's `left` with next to nothing to go counts as done.
    pub fn place(&mut self, p: &Place, left: bool) {
        if p.duration > 0.0 {
            self.mobile.lengths.insert(p.id.clone(), p.duration);
        }
        let listed = self.episode(&p.id).map(|l| l.episode.duration as i64).unwrap_or(0);
        let length = self.length(&p.id, listed);
        let over = length > 30.0 && p.pos >= length - END;
        let played = self.lib.st(&p.id).played;
        if over && (left || played) {
            self.lib.mark_played(&p.id, true);
            if !played {
                touched();
            }
        } else {
            self.lib.set_position(&p.id, p.pos, 0.0);
        }
        self.heard(&p.id);
    }

    /// Episodes left at their end before that counted as done.
    fn finish_ended(&mut self) {
        let going: Vec<(String, f64)> = self.lib.state.iter().filter(|(_, st)| !st.played).filter_map(|(id, st)| Some((id.clone(), st.pos.filter(|p| *p > 5.0)?))).collect();
        for (id, pos) in going {
            self.place(&Place { id, pos, duration: 0.0 }, true);
        }
    }

    pub fn write(&self, name: &str, value: &impl Serialize) {
        let (path, tmp) = (self.data.join(name), self.data.join(format!("{name}.tmp")));
        if let Ok(bytes) = serde_json::to_vec(value) {
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }

    pub fn show(&self, feed: &str) -> Option<&Show> {
        self.lib.show(feed).or_else(|| self.previews.iter().find(|s| s.feed == feed))
    }

    /// An episode wherever it is known from: a subscription, an opened show, or one played before.
    pub fn episode(&self, id: &str) -> Option<Loose> {
        let of = |s: &Show, e: &Episode| Loose { feed: s.feed.clone(), show: s.title.clone(), image: s.image.clone(), episode: e.clone() };
        if let Some((s, e)) = self.lib.episode(id) {
            return Some(of(s, e));
        }
        self.previews
            .iter()
            .find_map(|s| s.episodes.iter().find(|e| e.id == id).map(|e| of(s, e)))
            .or_else(|| self.mobile.loose.iter().find(|l| l.episode.id == id).cloned())
    }

    /// Keeps an unsubscribed episode's details so Up Next, Downloads and playlists can still show it.
    pub fn keep_loose(&mut self, id: &str) {
        if self.lib.episode(id).is_none() && !self.mobile.loose.iter().any(|l| l.episode.id == id) {
            if let Some(l) = self.episode(id) {
                self.mobile.loose.push(l);
            }
        }
    }

    /// Takes in a freshly read show. Publishers drop old episodes from their feeds; ones that are
    /// downloaded, lined up or in a playlist are kept all the same.
    pub fn renew(&mut self, fresh: Show) -> Vec<String> {
        let in_use = |id: &str| self.lib.st(id).file.is_some() || self.lib.queue.iter().any(|q| q == id) || self.listed(id);
        let dropped: Vec<Loose> = self
            .lib
            .show(&fresh.feed)
            .into_iter()
            .flat_map(|x| &x.episodes)
            .filter(|e| in_use(&e.id) && !fresh.episodes.iter().any(|f| f.id == e.id))
            .filter_map(|e| self.episode(&e.id))
            .collect();
        let new = self.lib.apply_refresh(fresh);
        self.keep_all(dropped);
        new
    }

    /// Leaves a show. What a playlist has from it stays, with its place and its download.
    /// Returns the files that aren't needed any more.
    pub fn leave(&mut self, feed: &str) -> Vec<String> {
        let ids: Vec<String> = self.lib.show(feed).into_iter().flat_map(|x| &x.episodes).filter(|e| self.listed(&e.id)).map(|e| e.id.clone()).collect();
        let kept: Vec<Loose> = ids.iter().filter_map(|id| self.episode(id)).collect();
        let states: Vec<(String, EpState)> = ids.iter().filter_map(|id| self.lib.state.get(id).map(|st| (id.clone(), st.clone()))).collect();
        let mut files = self.lib.unsubscribe(feed);
        files.retain(|f| !states.iter().any(|(_, st)| st.file.as_ref() == Some(f)));
        self.lib.state.extend(states);
        self.keep_all(kept);
        files
    }

    fn keep_all(&mut self, list: Vec<Loose>) {
        for l in list {
            if !self.mobile.loose.iter().any(|x| x.episode.id == l.episode.id) {
                self.mobile.loose.push(l);
            }
        }
    }

    pub fn remember_preview(&mut self, show: Show) {
        self.previews.retain(|s| s.feed != show.feed);
        self.previews.push(show);
        if self.previews.len() > 8 {
            self.previews.remove(0);
        }
    }

    pub fn station(&self, key: &str) -> Option<Station> {
        let named = |s: &&Station| s.key() == key;
        self.lib.favorites.iter().find(named).or_else(|| self.lib.recent.iter().find(named)).cloned().or_else(|| self.stations.get(key).cloned())
    }

    /// Notes that an episode was started: it leads Continue Listening from now on.
    pub fn played_episode(&mut self, id: &str) {
        if self.lib.episode(id).is_none() {
            if let Some(l) = self.episode(id) {
                self.mobile.loose.retain(|x| x.episode.id != id);
                self.mobile.loose.insert(0, l);
                // Ones lined up or downloaded stay for as long as they are.
                let (lib, lists, mut kept) = (&self.lib, &self.mobile.playlists, 0);
                self.mobile.loose.retain(|x| {
                    kept += 1;
                    kept <= 20 || lib.queue.contains(&x.episode.id) || lib.st(&x.episode.id).file.is_some() || lists.iter().any(|p| p.episodes.contains(&x.episode.id))
                });
            }
        }
        self.mobile.recent.retain(|x| x != id);
        self.mobile.recent.insert(0, id.to_string());
        self.mobile.recent.truncate(60);
        self.mobile.last = format!("ep:{id}");
    }
}
