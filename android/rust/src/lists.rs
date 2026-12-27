//! Playlists: episodes from any show, in the order the person wants, and playing through them.

use finch_core::Episode;
use finch_core::store::now;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::core::{Core, Loose, downloads};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub episodes: Vec<String>,
    /// Kept on the phone: what's added to it later downloads as well.
    pub offline: bool,
}

/// The playlist being played, and how far along it is.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub playlist: String,
    pub at: String,
    /// Where `at` was, in case it's taken out while it plays.
    pub index: usize,
    /// Every episode had been heard when it was started, so none are passed over.
    pub again: bool,
    /// Asked to play next in the meantime. After these, the playlist goes on.
    pub first: Vec<String>,
}

const GONE: &str = "That playlist is no longer here.";

impl Core {
    pub fn playlist(&self, id: &str) -> Result<&Playlist, String> {
        self.mobile.playlists.iter().find(|p| p.id == id).ok_or_else(|| GONE.into())
    }

    fn playlist_mut(&mut self, id: &str) -> Result<&mut Playlist, String> {
        self.mobile.playlists.iter_mut().find(|p| p.id == id).ok_or_else(|| GONE.into())
    }

    pub fn listed(&self, episode: &str) -> bool {
        self.mobile.playlists.iter().any(|p| p.episodes.iter().any(|e| e == episode))
    }

    fn name_for(&self, asked: &str, id: &str) -> Result<String, String> {
        let name = asked.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            return Err("Give the playlist a name.".into());
        }
        if self.mobile.playlists.iter().any(|p| p.id != id && p.name.to_lowercase() == name.to_lowercase()) {
            return Err(format!("There's already a playlist called “{name}”."));
        }
        Ok(name)
    }

    pub fn playlist_new(&mut self, name: &str) -> Result<String, String> {
        let name = self.name_for(name, "")?;
        let mut n = now();
        while self.mobile.playlists.iter().any(|p| p.id == n.to_string()) {
            n += 1;
        }
        self.mobile.playlists.push(Playlist { id: n.to_string(), name, ..Default::default() });
        Ok(n.to_string())
    }

    pub fn playlist_rename(&mut self, id: &str, name: &str) -> Result<(), String> {
        let name = self.name_for(name, id)?;
        self.playlist_mut(id)?.name = name;
        Ok(())
    }

    /// Takes a playlist away and hands it back, with its place, for Undo.
    pub fn playlist_delete(&mut self, id: &str) -> Result<Value, String> {
        let at = self.mobile.playlists.iter().position(|p| p.id == id).ok_or(GONE)?;
        let p = self.mobile.playlists.remove(at);
        Ok(json!({ "at": at, "playlist": p }))
    }

    pub fn playlist_restore(&mut self, was: &Value) -> Result<(), String> {
        let p: Playlist = serde_json::from_value(was["playlist"].clone()).map_err(|e| e.to_string())?;
        let at = (was["at"].as_u64().unwrap_or(0) as usize).min(self.mobile.playlists.len());
        if self.playlist(&p.id).is_err() {
            self.mobile.playlists.insert(at, p);
        }
        Ok(())
    }

    /// Adds episodes to the end, leaving out ones already there. Returns how many were added and
    /// which of them to download.
    pub fn playlist_add(&mut self, id: &str, episodes: &[String]) -> Result<Value, String> {
        let there = self.playlist(id)?.episodes.clone();
        let mut new: Vec<String> = Vec::new();
        for e in episodes {
            if !there.contains(e) && !new.contains(e) && self.episode(e).is_some() {
                self.keep_loose(e);
                new.push(e.clone());
            }
        }
        let p = self.playlist_mut(id)?;
        p.episodes.extend(new.iter().cloned());
        let offline = p.offline;
        Ok(json!({ "added": new.len(), "download": if offline { self.missing(&new) } else { Vec::new() } }))
    }

    /// Sets the whole order at once: for moving, sorting, taking out and undoing any of those.
    pub fn playlist_set(&mut self, id: &str, episodes: Vec<String>) -> Result<Vec<String>, String> {
        let known: Vec<String> = episodes.into_iter().filter(|e| self.episode(e).is_some()).collect();
        Ok(std::mem::replace(&mut self.playlist_mut(id)?.episodes, known))
    }

    pub fn playlist_sort(&mut self, id: &str, newest_first: bool) -> Result<Vec<String>, String> {
        let mut dated: Vec<(i64, String)> = self.playlist(id)?.episodes.iter().map(|e| (self.episode(e).map_or(0, |l| l.episode.date), e.clone())).collect();
        dated.sort_by_key(|x| if newest_first { -x.0 } else { x.0 });
        self.playlist_set(id, dated.into_iter().map(|x| x.1).collect())
    }

    /// The ones neither on the phone nor on their way.
    pub fn missing(&self, episodes: &[String]) -> Vec<String> {
        let going = downloads();
        episodes.iter().filter(|e| self.lib.st(e).file.is_none() && !going.contains_key(*e) && self.episode(e).is_some()).cloned().collect()
    }

    pub fn playlist_download(&mut self, id: &str) -> Result<Vec<String>, String> {
        let p = self.playlist_mut(id)?;
        p.offline = true;
        let all = p.episodes.clone();
        Ok(self.missing(&all))
    }

    /// Stops keeping a playlist on the phone. Returns the downloads still under way, to stop;
    /// with `files`, what's already here goes too. Episodes another kept playlist has stay.
    pub fn playlist_let_go(&mut self, id: &str, files: bool, playing: &str) -> Result<Vec<String>, String> {
        let p = self.playlist_mut(id)?;
        p.offline = false;
        let mine: Vec<String> = p.episodes.clone();
        let mine: Vec<String> = mine.into_iter().filter(|e| !self.mobile.playlists.iter().any(|p| p.offline && p.episodes.contains(e))).collect();
        if files {
            for e in mine.iter().filter(|e| *e != playing) {
                self.drop_file(e);
            }
        }
        let going = downloads();
        Ok(mine.into_iter().filter(|e| going.contains_key(e)).collect())
    }

    fn members(&self, p: &Playlist) -> Vec<Loose> {
        p.episodes.iter().filter_map(|e| self.episode(e)).collect()
    }

    pub fn playlist_json(&self, p: &Playlist) -> (Value, Vec<Loose>) {
        let all = self.members(p);
        let (mut images, mut left, mut unheard, mut here, mut need, mut bytes, mut waiting) = (Vec::<String>::new(), 0i64, 0, 0, 0, 0u64, Vec::new());
        for l in &all {
            let e: &Episode = &l.episode;
            let st = self.lib.st(&e.id);
            if !l.image.is_empty() && images.len() < 4 && !images.contains(&l.image) {
                images.push(l.image.clone());
            }
            if !st.played {
                unheard += 1;
                left += (e.duration - st.pos.unwrap_or(0.0) as i64).max(0);
            }
            if st.file.is_some() {
                here += 1;
            } else if downloads().contains_key(&e.id) {
                waiting.push(e.id.clone());
            } else {
                bytes += e.size;
                // One that was heard and then removed, as Settings says, isn't missed.
                if !(p.offline && st.played) {
                    need += 1;
                }
            }
        }
        let v = json!({
            "id": p.id,
            "name": p.name,
            "count": all.len(),
            "unheard": unheard,
            "left": left,
            "images": images,
            "show": all.first().map(|l| l.show.clone()).unwrap_or_default(),
            "downloaded": here,
            "going": waiting,
            "need": need,
            "need_bytes": bytes,
        });
        (v, all)
    }

    // ---- playing one ------------------------------------------------------------------------

    /// Turns "pl:<playlist>" or "pl:<playlist>/<episode>" into the episode to play, and remembers
    /// to go on through the playlist from there. Anything else that's asked for ends that.
    pub fn line_up(&mut self, media: &str) -> Result<String, String> {
        let Some(rest) = media.strip_prefix("pl:") else {
            // Coming back to the episode the playlist is at isn't leaving it.
            if self.mobile.line.as_ref().is_some_and(|l| media.strip_prefix("ep:").is_none_or(|e| l.at != e && !l.first.iter().any(|f| f == e))) {
                self.mobile.line = None;
            }
            return Ok(media.to_string());
        };
        let (id, episode) = rest.split_once('/').map_or((rest, None), |(p, e)| (p, Some(e)));
        let there: Vec<String> = self.playlist(id)?.episodes.iter().filter(|e| self.episode(e).is_some()).cloned().collect();
        let unheard = |e: &&String| !self.lib.st(e).played;
        let started = |e: &&String| unheard(e) && self.lib.st(e).pos.is_some_and(|p| p > 5.0);
        let again = !there.iter().any(|e| unheard(&e));
        let at = match episode {
            Some(e) => there.iter().find(|x| *x == e),
            None => self.mobile.recent.iter().filter(started).find(|e| there.contains(e)).or_else(|| there.iter().find(unheard)).or(there.first()),
        }
        .ok_or("This playlist is empty.")?
        .clone();
        let index = self.playlist(id)?.episodes.iter().position(|e| *e == at).unwrap_or(0);
        self.mobile.line = Some(Line { playlist: id.to_string(), at: at.clone(), index, again, first: Vec::new() });
        Ok(format!("ep:{at}"))
    }

    /// What follows when an episode ends: something asked to play next, then the rest of the
    /// playlist, then Up Next.
    pub fn follows(&mut self) -> Option<String> {
        let up_next = self.lib.queue.iter().find(|q| self.episode(q).is_some()).cloned();
        if let Some(line) = self.mobile.line.clone() {
            if up_next.as_ref().is_some_and(|q| line.first.contains(q)) {
                return up_next;
            }
            if let Ok(p) = self.playlist(&line.playlist) {
                let from = p.episodes.iter().position(|e| *e == line.at).map_or(line.index, |i| i + 1);
                let next = p.episodes.iter().enumerate().skip(from).find(|(_, e)| self.episode(e).is_some() && (line.again || !self.lib.st(e).played));
                if let Some((index, e)) = next {
                    let at = e.clone();
                    self.mobile.line = Some(Line { at: at.clone(), index, ..line });
                    return Some(at);
                }
            }
            self.mobile.line = None;
        }
        up_next
    }
}
