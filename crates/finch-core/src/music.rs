//! The music library: songs found in the music folders, read for their tags, grouped into
//! albums and artists. The list is kept in music.json so opening Finch doesn't rescan; a scan
//! only re-reads files that changed.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use lofty::prelude::*;
use serde::{Deserialize, Serialize};

pub const MUSIC_EXT: &[&str] = &["mp3", "m4a", "aac", "flac", "ogg", "oga", "wav", "aif", "aiff", "mp4"];

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Track {
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub track: u32,
    pub disc: u32,
    pub year: u32,
    pub genre: String,
    /// Seconds.
    pub duration: f64,
    pub mtime: i64,
    /// A picture for the album: an extracted embedded cover in the cache, or a cover file
    /// beside the songs. Empty when there's none.
    pub cover: String,
}

impl Track {
    /// The artist an album is filed under.
    pub fn shelf_artist(&self) -> &str {
        if !self.album_artist.is_empty() { &self.album_artist } else { &self.artist }
    }

    pub fn album_key(&self) -> String {
        format!("{}\u{1f}{}", self.shelf_artist().to_lowercase(), self.album.to_lowercase())
    }
}

#[derive(Clone, Debug)]
pub struct Album {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub year: u32,
    pub cover: String,
    /// Indexes into `MusicIndex::tracks`, in disc/track order.
    pub tracks: Vec<usize>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MusicIndex {
    pub tracks: Vec<Track>,
    #[serde(skip)]
    pub albums: Vec<Album>,
    #[serde(skip)]
    pub revision: u64,
}

fn mtime(p: &Path) -> i64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 12 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            walk(&p, out, depth + 1);
        } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| MUSIC_EXT.contains(&x.to_ascii_lowercase().as_str())) {
            out.push(p);
        }
    }
}

fn folder_cover(dir: &Path) -> String {
    for name in ["cover", "folder", "front", "album", "Cover", "Folder", "Front", "Album"] {
        for ext in ["jpg", "jpeg", "png", "webp"] {
            let p = dir.join(format!("{name}.{ext}"));
            if p.exists() {
                return p.to_string_lossy().to_string();
            }
        }
    }
    String::new()
}

fn read_track(path: &Path, covers: &Path, cover_done: &mut HashMap<String, String>) -> Track {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mut t = Track { path: path.to_string_lossy().to_string(), title: stem, mtime: mtime(path), ..Default::default() };
    if let Ok(f) = lofty::read_from_path(path) {
        t.duration = f.properties().duration().as_secs_f64();
        if let Some(tag) = f.primary_tag().or_else(|| f.first_tag()) {
            let s = |v: Option<std::borrow::Cow<'_, str>>| v.map(|x| x.trim().to_string()).unwrap_or_default();
            let title = s(tag.title());
            if !title.is_empty() {
                t.title = title;
            }
            t.artist = s(tag.artist());
            t.album = s(tag.album());
            t.genre = s(tag.genre());
            t.album_artist = tag.get_string(ItemKey::AlbumArtist).map(|x| x.trim().to_string()).unwrap_or_default();
            t.track = tag.track().unwrap_or(0);
            t.disc = tag.disk().unwrap_or(0);
            t.year = tag
                .date()
                .map(|d| d.year as u32)
                .or_else(|| {
                    [ItemKey::Year, ItemKey::RecordingDate, ItemKey::OriginalReleaseDate]
                        .into_iter()
                        .find_map(|k| tag.get_string(k).and_then(|v| v.trim().get(..4)).and_then(|y| y.parse().ok()))
                })
                .unwrap_or(0);
            // One cover per album, pulled out of the first song that has one.
            let key = t.album_key();
            if let Some(c) = cover_done.get(&key) {
                t.cover = c.clone();
            } else if let Some(pic) = tag.pictures().first() {
                let mut h = sha1_smol::Sha1::new();
                h.update(key.as_bytes());
                let file = covers.join(format!("{}.img", &h.digest().to_string()[..20]));
                if std::fs::create_dir_all(covers).is_ok() && std::fs::write(&file, pic.data()).is_ok() {
                    t.cover = file.to_string_lossy().to_string();
                    cover_done.insert(key, t.cover.clone());
                }
            }
        }
    }
    if t.artist.is_empty() {
        t.artist = "Unknown Artist".into();
    }
    if t.album.is_empty() {
        t.album = path.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Unknown Album".into());
    }
    if t.cover.is_empty() {
        if let Some(dir) = path.parent() {
            t.cover = folder_cover(dir);
        }
    }
    t
}

impl MusicIndex {
    pub fn load(data_dir: &Path) -> Self {
        let mut idx: MusicIndex = std::fs::read(data_dir.join("music.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        idx.group();
        idx
    }

    pub fn save(&self, data_dir: &Path) {
        let _ = std::fs::create_dir_all(data_dir);
        let path = data_dir.join("music.json");
        let tmp = path.with_extension("json.tmp");
        if let Ok(b) = serde_json::to_vec(self) {
            if std::fs::write(&tmp, b).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }

    /// Looks through the folders. Unchanged files keep what was read before. Blocking: run it
    /// on a worker thread.
    pub fn scan(folders: &[PathBuf], previous: &[Track], cache_dir: &Path) -> Vec<Track> {
        let mut files = Vec::new();
        for f in folders {
            walk(f, &mut files, 0);
        }
        files.sort();
        files.dedup();
        let known: HashMap<&str, &Track> = previous.iter().map(|t| (t.path.as_str(), t)).collect();
        let covers = cache_dir.join("covers");
        let mut cover_done = HashMap::new();
        files
            .iter()
            .map(|p| {
                let key = p.to_string_lossy();
                match known.get(key.as_ref()) {
                    Some(t) if t.mtime == mtime(p) => (*t).clone(),
                    _ => read_track(p, &covers, &mut cover_done),
                }
            })
            .collect()
    }

    pub fn set_tracks(&mut self, tracks: Vec<Track>) {
        self.tracks = tracks;
        self.group();
    }

    fn group(&mut self) {
        let mut by: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, t) in self.tracks.iter().enumerate() {
            by.entry(t.album_key()).or_default().push(i);
        }
        self.albums = by
            .into_iter()
            .map(|(key, mut ids)| {
                ids.sort_by_key(|&i| (self.tracks[i].disc, self.tracks[i].track, self.tracks[i].title.to_lowercase()));
                let first = &self.tracks[ids[0]];
                let cover = ids.iter().map(|&i| &self.tracks[i].cover).find(|c| !c.is_empty()).cloned().unwrap_or_default();
                let year = ids.iter().map(|&i| self.tracks[i].year).max().unwrap_or(0);
                // An album with several song artists and no album artist reads as "Various Artists".
                let artists: std::collections::HashSet<&str> = ids.iter().map(|&i| self.tracks[i].shelf_artist()).collect();
                let artist = if artists.len() > 2 { "Various Artists".to_string() } else { first.shelf_artist().to_string() };
                Album { key, title: first.album.clone(), artist, year, cover, tracks: ids }
            })
            .collect();
        self.albums.sort_by(|a, b| a.artist.to_lowercase().cmp(&b.artist.to_lowercase()).then(a.year.cmp(&b.year)).then(a.title.cmp(&b.title)));
        self.revision += 1;
    }

    pub fn album(&self, key: &str) -> Option<&Album> {
        self.albums.iter().find(|a| a.key == key)
    }

    /// Artist names with how many albums each has, A to Z.
    pub fn artists(&self) -> Vec<(String, usize)> {
        let mut m: BTreeMap<String, (String, usize)> = BTreeMap::new();
        for a in &self.albums {
            let e = m.entry(a.artist.to_lowercase()).or_insert((a.artist.clone(), 0));
            e.1 += 1;
        }
        m.into_values().collect()
    }

    pub fn track_by_path(&self, path: &str) -> Option<&Track> {
        self.tracks.iter().find(|t| t.path == path)
    }
}

/// The folders to look in when none are set: the system's Music folder.
pub fn default_folders() -> Vec<PathBuf> {
    dirs::audio_dir().into_iter().collect()
}
