//! Everything Finch remembers: subscribed shows and their episodes, what's been heard and how
//! far, the Up Next queue, downloads, and saved radio stations. Same file and layout as the
//! original app (library.json in the data folder), so an existing library carries over.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::model::{EpState, Episode, Show, Station};

pub const NEW_DAYS: i64 = 14;

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct OnDisk {
    podcasts: Vec<Show>,
    state: HashMap<String, EpState>,
    queue: Vec<String>,
    favorites: Vec<Station>,
    recent: Vec<Station>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

pub struct Library {
    path: PathBuf,
    /// Feed address → show, in the order they were added.
    pub podcasts: Vec<Show>,
    pub state: HashMap<String, EpState>,
    pub queue: Vec<String>,
    pub favorites: Vec<Station>,
    pub recent: Vec<Station>,
    extra: Map<String, Value>,
    dirty: bool,
    /// Bumped on every change, so views can tell when to rebuild.
    pub revision: u64,
}

fn slug(text: &str) -> String {
    let s: String = text.chars().filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == ' ').collect();
    let s: String = s.trim().chars().take(60).collect();
    if s.is_empty() { "Podcast".into() } else { s }
}

impl Library {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("library.json");
        let disk: OnDisk = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut lib = Self {
            path,
            podcasts: disk.podcasts.into_iter().filter(|p| !p.feed.is_empty()).collect(),
            state: disk.state,
            queue: disk.queue,
            favorites: disk.favorites.into_iter().filter(|s| !s.url.is_empty()).collect(),
            recent: disk.recent.into_iter().filter(|s| !s.url.is_empty()).collect(),
            extra: disk.extra,
            dirty: false,
            revision: 1,
        };
        // A download that vanished from disk is no longer downloaded.
        for st in lib.state.values_mut() {
            if st.file.as_ref().is_some_and(|f| !Path::new(f).exists()) {
                st.file = None;
            }
        }
        lib
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.revision += 1;
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        let disk = OnDisk {
            podcasts: self.podcasts.clone(),
            state: self.state.clone(),
            queue: self.queue.clone(),
            favorites: self.favorites.clone(),
            recent: self.recent.clone(),
            extra: self.extra.clone(),
        };
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = self.path.with_extension("json.tmp");
        if let Ok(bytes) = serde_json::to_vec(&disk) {
            if std::fs::write(&tmp, bytes).is_ok() && std::fs::rename(&tmp, &self.path).is_ok() {
                self.dirty = false;
            }
        }
    }

    // ---- shows ----------------------------------------------------------------------------

    pub fn shows(&self) -> Vec<&Show> {
        let mut v: Vec<&Show> = self.podcasts.iter().collect();
        v.sort_by_key(|p| p.title.to_lowercase());
        v
    }

    pub fn show(&self, feed: &str) -> Option<&Show> {
        self.podcasts.iter().find(|p| p.feed == feed)
    }

    pub fn is_subscribed(&self, feed: &str) -> bool {
        self.show(feed).is_some()
    }

    /// Adds a freshly read show. Episodes already out (past the newest three) count as seen, so
    /// subscribing doesn't flood New Episodes.
    pub fn subscribe(&mut self, mut show: Show) {
        if self.is_subscribed(&show.feed) {
            return;
        }
        show.added = now();
        show.refreshed = now();
        for ep in show.episodes.iter().skip(3) {
            self.state.entry(ep.id.clone()).or_default().seen = true;
        }
        self.podcasts.push(show);
        self.changed();
    }

    /// Removes a show with everything tied to it. Returns the downloaded files to delete.
    pub fn unsubscribe(&mut self, feed: &str) -> Vec<String> {
        let Some(i) = self.podcasts.iter().position(|p| p.feed == feed) else { return Vec::new() };
        let show = self.podcasts.remove(i);
        let mut files = Vec::new();
        for ep in &show.episodes {
            if let Some(st) = self.state.remove(&ep.id) {
                files.extend(st.file);
            }
        }
        let ids: std::collections::HashSet<&str> = show.episodes.iter().map(|e| e.id.as_str()).collect();
        self.queue.retain(|q| !ids.contains(q.as_str()));
        self.changed();
        files
    }

    /// Merges a refreshed copy of a show. Returns the ids of episodes that are new.
    pub fn apply_refresh(&mut self, mut fresh: Show) -> Vec<String> {
        let Some(old) = self.podcasts.iter_mut().find(|p| p.feed == fresh.feed) else { return Vec::new() };
        let known: std::collections::HashSet<&str> = old.episodes.iter().map(|e| e.id.as_str()).collect();
        let new: Vec<String> = fresh.episodes.iter().filter(|e| !known.contains(e.id.as_str())).map(|e| e.id.clone()).collect();
        fresh.added = old.added;
        fresh.refreshed = now();
        fresh.extra = std::mem::take(&mut old.extra);
        *old = fresh;
        self.changed();
        new
    }

    pub fn needs_refresh(&self, hours: u32) -> bool {
        hours > 0 && self.podcasts.iter().any(|p| now() - p.refreshed > hours as i64 * 3600)
    }

    // ---- episodes ---------------------------------------------------------------------------

    pub fn episode(&self, id: &str) -> Option<(&Show, &Episode)> {
        self.podcasts.iter().find_map(|s| s.episodes.iter().find(|e| e.id == id).map(|e| (s, e)))
    }

    pub fn st(&self, id: &str) -> EpState {
        self.state.get(id).cloned().unwrap_or_default()
    }

    pub fn is_new(&self, ep: &Episode) -> bool {
        let s = self.state.get(&ep.id);
        ep.date >= now() - NEW_DAYS * 86400 && !s.is_some_and(|s| s.played || s.seen)
    }

    pub fn new_episodes(&self) -> Vec<(&Show, &Episode)> {
        let mut out: Vec<(&Show, &Episode)> =
            self.podcasts.iter().flat_map(|s| s.episodes.iter().filter(|e| self.is_new(e)).map(move |e| (s, e))).collect();
        out.sort_by(|a, b| b.1.date.cmp(&a.1.date));
        out
    }

    pub fn new_count(&self) -> usize {
        self.podcasts.iter().map(|s| s.episodes.iter().filter(|e| self.is_new(e)).count()).sum()
    }

    pub fn downloaded(&self, downloading: &dyn Fn(&str) -> bool) -> Vec<(&Show, &Episode)> {
        let mut out: Vec<(&Show, &Episode)> = self
            .podcasts
            .iter()
            .flat_map(|s| {
                s.episodes
                    .iter()
                    .filter(|e| self.state.get(&e.id).is_some_and(|st| st.file.is_some()) || downloading(&e.id))
                    .map(move |e| (s, e))
            })
            .collect();
        out.sort_by(|a, b| b.1.date.cmp(&a.1.date));
        out
    }

    /// Remembers how far in an episode is. Near the end counts as played.
    pub fn set_position(&mut self, id: &str, pos: f64, duration: f64) {
        if duration > 60.0 && pos > duration - 30.0 {
            self.mark_played(id, true);
            return;
        }
        let s = self.state.entry(id.to_string()).or_default();
        let pos = (pos * 10.0).round() / 10.0;
        if s.pos == Some(pos) && s.seen {
            return;
        }
        s.pos = Some(pos);
        s.seen = true;
        self.dirty = true; // no revision bump: positions change every few seconds
    }

    /// Returns a downloaded file to delete when "delete played downloads" applies.
    pub fn mark_played(&mut self, id: &str, played: bool) {
        let s = self.state.entry(id.to_string()).or_default();
        s.played = played;
        s.seen = true;
        if played {
            s.pos = None;
            self.queue.retain(|q| q != id);
        }
        self.changed();
    }

    /// Marks many episodes played. Returns what they were before, for Undo. Downloads stay.
    pub fn mark_all_played(&mut self, ids: &[String]) -> Vec<(String, Option<EpState>)> {
        let before = ids.iter().map(|i| (i.clone(), self.state.get(i).cloned())).collect();
        for i in ids {
            let s = self.state.entry(i.clone()).or_default();
            s.played = true;
            s.seen = true;
            s.pos = None;
        }
        self.queue.retain(|q| !ids.contains(q));
        self.changed();
        before
    }

    pub fn restore_states(&mut self, before: Vec<(String, Option<EpState>)>) {
        for (i, old) in before {
            let file = self.state.get(&i).and_then(|s| s.file.clone());
            match old {
                None if file.is_none() => {
                    self.state.remove(&i);
                }
                old => {
                    let mut s = old.unwrap_or_default();
                    s.file = file;
                    self.state.insert(i, s);
                }
            }
        }
        self.changed();
    }

    pub fn mark_seen(&mut self, ids: &[String]) {
        for i in ids {
            self.state.entry(i.clone()).or_default().seen = true;
        }
        self.changed();
    }

    /// The local file if it's downloaded, else the web address.
    pub fn play_location(&self, ep: &Episode) -> String {
        match self.state.get(&ep.id).and_then(|s| s.file.as_ref()) {
            Some(f) if Path::new(f).exists() => f.clone(),
            _ => ep.url.clone(),
        }
    }

    // ---- Up Next ----------------------------------------------------------------------------

    pub fn enqueue(&mut self, id: &str, front: bool) {
        self.queue.retain(|q| q != id);
        if front { self.queue.insert(0, id.to_string()) } else { self.queue.push(id.to_string()) }
        self.changed();
    }

    pub fn dequeue(&mut self, id: &str) {
        let before = self.queue.len();
        self.queue.retain(|q| q != id);
        if self.queue.len() != before {
            self.changed();
        }
    }

    pub fn move_in_queue(&mut self, id: &str, step: isize) {
        let Some(i) = self.queue.iter().position(|q| q == id) else { return };
        let j = (i as isize + step).clamp(0, self.queue.len() as isize - 1) as usize;
        let item = self.queue.remove(i);
        self.queue.insert(j, item);
        self.changed();
    }

    pub fn clear_queue(&mut self) {
        self.queue.clear();
        self.changed();
    }

    // ---- downloads --------------------------------------------------------------------------

    pub fn download_path(&self, id: &str, dir: &Path) -> Option<PathBuf> {
        let (show, ep) = self.episode(id)?;
        let base = ep.url.split('?').next().unwrap_or("");
        let mut ext = Path::new(base).extension().and_then(|e| e.to_str()).map(|e| format!(".{}", e.to_lowercase())).unwrap_or_default();
        if !crate::feeds::AUDIO_EXT.contains(&ext.as_str()) {
            ext = if ep.is_video() { ".mp4".into() } else { ".mp3".into() };
        }
        let date = chrono::DateTime::from_timestamp(if ep.date > 0 { ep.date } else { now() }, 0)
            .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string())
            .unwrap_or_default();
        Some(dir.join(slug(&show.title)).join(format!("{date} {}{ext}", slug(&ep.title))))
    }

    pub fn set_file(&mut self, id: &str, file: &Path) {
        self.state.entry(id.to_string()).or_default().file = Some(file.to_string_lossy().to_string());
        self.changed();
    }

    /// Forgets a download and deletes the file (and the show's folder if it's now empty).
    pub fn delete_download(&mut self, id: &str) {
        if let Some(f) = self.state.get_mut(id).and_then(|s| s.file.take()) {
            let _ = std::fs::remove_file(&f);
            if let Some(dir) = Path::new(&f).parent() {
                let _ = std::fs::remove_dir(dir);
            }
            self.changed();
        }
    }

    pub fn download_size(&self) -> u64 {
        self.state.values().filter_map(|s| s.file.as_ref()).filter_map(|f| std::fs::metadata(f).ok()).map(|m| m.len()).sum()
    }

    // ---- radio ------------------------------------------------------------------------------

    pub fn is_favorite(&self, st: &Station) -> bool {
        let k = st.key();
        self.favorites.iter().any(|s| s.key() == k)
    }

    pub fn toggle_favorite(&mut self, st: &Station) {
        let k = st.key();
        if self.is_favorite(st) {
            self.favorites.retain(|s| s.key() != k);
        } else {
            self.favorites.push(st.clone());
        }
        self.changed();
    }

    pub fn played_station(&mut self, st: &Station) {
        let k = st.key();
        self.recent.retain(|s| s.key() != k);
        self.recent.insert(0, st.clone());
        self.recent.truncate(30);
        self.changed();
    }

    pub fn clear_recent(&mut self) {
        self.recent.clear();
        self.changed();
    }
}
