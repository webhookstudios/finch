//! What gets downloaded on its own, how much of it stays, and when it goes again.

use std::collections::HashSet;

use finch_core::store::now;
use finch_core::{Settings, Show};
use serde_json::{Value, json};

use crate::core::{Core, downloads};

/// "All of them", as a number of episodes.
pub const ALL: u32 = 9999;
/// Something marked as played keeps its download this long, so Undo still has it to give back.
const GRACE: i64 = 20;
/// Most feeds say how big an episode is. This stands in for those that don't.
const GUESS: u64 = 60_000_000;

fn number(s: &Settings, key: &str) -> Option<i64> {
    s.extra.get(key).and_then(Value::as_i64)
}

fn on(s: &Settings, key: &str, otherwise: bool) -> bool {
    s.extra.get(key).and_then(Value::as_bool).unwrap_or(otherwise)
}

/// Hours a download stays after it's been heard, or -1 for as long as the person likes.
fn hours_after(s: &Settings) -> i64 {
    number(s, "remove_after").unwrap_or(if s.delete_played { 0 } else { -1 })
}

/// Fills in what a settings file from an earlier version doesn't have, so the screens needn't.
pub fn complete(s: &Settings, v: &mut Value) {
    v["remove_after"] = json!(hours_after(s));
    v["auto_keep"] = json!(number(s, "auto_keep").unwrap_or(if s.auto_download > 0 { s.auto_download as i64 } else { 3 }));
}

/// `delete_played` and `auto_download` are the desktop's names for part of this. They're kept
/// true to what was chosen here.
pub fn settle(s: &mut Settings, changed: &Value) {
    if let Some(h) = changed["remove_after"].as_i64() {
        s.delete_played = h == 0;
    }
    if let (Some(n), true) = (changed["auto_keep"].as_i64(), s.auto_download > 0) {
        s.auto_download = n.clamp(1, ALL as i64) as u32;
    }
}

impl Core {
    /// Whether this show's new episodes download on their own.
    pub fn is_auto(&self, feed: &str) -> bool {
        self.settings.auto_download > 0 && self.chosen(feed)
    }

    fn chosen(&self, feed: &str) -> bool {
        on(&self.settings, "auto_all", true) || self.settings.extra.get("auto_feeds").and_then(Value::as_array).is_some_and(|l| l.iter().any(|f| f == feed))
    }

    /// Turns automatic downloads on or off for one show, leaving the others as they are.
    pub fn set_auto(&mut self, feed: &str, wanted: bool) {
        let was_on = self.settings.auto_download > 0;
        if !wanted && !was_on {
            return;
        }
        // Off for everyone and wanted here: only here, then.
        let mut feeds: Vec<String> = if was_on { self.lib.podcasts.iter().map(|p| p.feed.clone()).filter(|f| self.chosen(f)).collect() } else { Vec::new() };
        feeds.retain(|f| f != feed);
        if wanted {
            feeds.push(feed.to_string());
        }
        if was_on && self.lib.podcasts.iter().all(|p| self.chosen(&p.feed) == feeds.contains(&p.feed)) {
            return;
        }
        if wanted && !was_on {
            self.settings.auto_download = number(&self.settings, "auto_keep").unwrap_or(3).clamp(1, ALL as i64) as u32;
        }
        self.settings.extra.insert("auto_all".into(), json!(false));
        self.settings.extra.insert("auto_feeds".into(), json!(feeds));
        self.settings.save(&self.data);
    }

    /// Notes which of the episodes that just came out should download on their own.
    pub fn arrived(&mut self, new: &[String]) {
        let due: Vec<String> = self
            .lib
            .podcasts
            .iter()
            .filter(|x| self.is_auto(&x.feed))
            .flat_map(|x| x.episodes.iter().filter(|e| new.contains(&e.id)).map(|e| e.id.clone()))
            .filter(|id| !self.mobile.due.contains(id))
            .collect();
        self.mobile.due.extend(due);
    }

    /// The episodes to download now: the newest of each show, for as long as there's room.
    /// Ones there's no room for stay due, and are looked at again after the next check.
    pub fn due(&mut self) -> Vec<String> {
        let keep = self.settings.auto_download as usize;
        let going: HashSet<String> = downloads().keys().cloned().collect();
        let mut found: Vec<(i64, String, u64)> = Vec::new();
        for x in self.lib.podcasts.iter().filter(|x| self.is_auto(&x.feed)) {
            for e in x.episodes.iter().take(keep).filter(|e| self.mobile.due.contains(&e.id)) {
                let st = self.lib.st(&e.id);
                if !st.played && st.file.is_none() && !going.contains(&e.id) {
                    found.push((e.date, e.id.clone(), if e.size > 0 { e.size } else { GUESS }));
                }
            }
        }
        found.sort_by(|a, b| b.0.cmp(&a.0));
        // Anything else has been heard, fetched, or pushed out by newer ones.
        self.mobile.due = found.iter().map(|x| x.1.clone()).collect();
        let room = number(&self.settings, "space_limit").filter(|m| *m > 0).map(|m| m as u64 * 1_000_000);
        let mut used = self.lib.download_size();
        found
            .into_iter()
            .filter(|(_, _, size)| {
                let fits = room.is_none_or(|r| used + size <= r);
                if fits {
                    used += size;
                }
                fits
            })
            .map(|x| x.1)
            .collect()
    }

    /// The newest unheard episode of every show that downloads on its own.
    pub fn latest(&self) -> Vec<String> {
        let newest = |x: &Show| x.episodes.first().filter(|e| !self.lib.st(&e.id).played && self.lib.st(&e.id).file.is_none()).map(|e| e.id.clone());
        self.lib.podcasts.iter().filter(|x| self.is_auto(&x.feed)).filter_map(newest).collect()
    }

    /// Remembers when a downloaded episode was heard, which is what its removal is counted from.
    pub fn heard(&mut self, id: &str) {
        let st = self.lib.st(id);
        if !st.played {
            self.mobile.heard.remove(id);
        } else if st.file.is_some() {
            self.mobile.heard.entry(id.to_string()).or_insert_with(now);
        }
    }

    pub fn drop_file(&mut self, id: &str) {
        self.lib.delete_download(id);
        self.mobile.heard.remove(id);
    }

    /// An episode that just ended goes at once, if that's what was chosen.
    pub fn ended(&mut self, id: &str) {
        self.heard(id);
        if hours_after(&self.settings) == 0 {
            self.drop_file(id);
        }
    }

    /// Removes what has had its time: heard episodes, and automatic downloads that newer ones
    /// have pushed out. Never `playing`, the one in the player. Says whether anything went.
    pub fn tidy(&mut self, playing: &str, at: i64) -> bool {
        self.mobile.heard.retain(|id, _| self.lib.state.get(id).is_some_and(|st| st.played && st.file.is_some()));
        let mut gone: Vec<String> = Vec::new();
        let hours = hours_after(&self.settings);
        if hours >= 0 {
            let wait = (hours * 3600).max(GRACE);
            gone.extend(self.mobile.heard.iter().filter(|(_, t)| at - **t >= wait).map(|(id, _)| id.clone()));
        }
        let keep = self.settings.auto_download as usize;
        for x in self.lib.podcasts.iter().filter(|_| keep > 0) {
            let auto = x.episodes.iter().filter(|e| self.mobile.auto.contains(&e.id) && self.lib.st(&e.id).file.is_some());
            gone.extend(auto.skip(keep).filter(|e| !self.wanted(&e.id)).map(|e| e.id.clone()));
        }
        gone.retain(|id| id != playing);
        for id in &gone {
            self.drop_file(id);
        }
        self.mobile.auto.retain(|id| self.lib.episode(id).is_some());
        !gone.is_empty()
    }

    /// Started, lined up or put in a playlist: someone means to hear it.
    fn wanted(&self, id: &str) -> bool {
        let st = self.lib.st(id);
        (!st.played && st.pos.is_some_and(|p| p > 5.0)) || self.lib.queue.iter().any(|q| q == id) || self.listed(id)
    }

    pub fn storage(&self) -> Value {
        let size = |f: &String| std::fs::metadata(f).map(|m| m.len()).unwrap_or(0);
        let files: Vec<(bool, u64)> = self.lib.state.values().filter_map(|st| st.file.as_ref().map(|f| (st.played, size(f)))).collect();
        json!({
            "episodes": files.len(),
            "bytes": files.iter().map(|x| x.1).sum::<u64>(),
            "heard": files.iter().filter(|x| x.0).count(),
            "heard_bytes": files.iter().filter(|x| x.0).map(|x| x.1).sum::<u64>(),
        })
    }

    /// Removes every download, or only the played ones. The one in the player stays.
    pub fn clear_downloads(&mut self, only_heard: bool, playing: &str) -> usize {
        let ids: Vec<String> =
            self.lib.state.iter().filter(|(id, st)| st.file.is_some() && (st.played || !only_heard) && *id != playing).map(|(id, _)| id.clone()).collect();
        for id in &ids {
            self.drop_file(id);
        }
        if !only_heard {
            for p in &mut self.mobile.playlists {
                p.offline = false;
            }
        }
        ids.len()
    }
}
