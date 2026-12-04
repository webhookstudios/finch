//! Settings, kept as a small JSON file (settings.json in the config folder). The keys match the
//! original app; ones this version doesn't use are kept as they were.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

fn country() -> String {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            if let Some((_, rest)) = val.split_once('_') {
                let cc: String = rest.chars().take(2).collect();
                if cc.len() == 2 && cc.chars().all(|c| c.is_ascii_alphabetic()) {
                    return cc.to_uppercase();
                }
            }
        }
    }
    "US".into()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    /// "system", "light" or "dark".
    pub scheme: String,
    /// "" means the theme's own accent.
    pub accent: String,
    pub volume: f32,
    pub muted: bool,
    pub speed: f32,
    pub skip_back: u32,
    pub skip_forward: u32,
    /// Play the next item in Up Next when an episode ends.
    pub continuous: bool,
    /// 0 = only when asked.
    pub refresh_hours: u32,
    pub auto_download: u32,
    pub delete_played: bool,
    pub download_dir: String,
    /// "all", "unplayed" or "downloaded".
    pub episode_filter: String,
    pub country: String,
    /// Folders the music library is read from; empty means the system's Music folder.
    pub music_folders: Vec<String>,
    pub width: f32,
    pub height: f32,
    pub last_page: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "sedge".into(),
            scheme: "system".into(),
            accent: String::new(),
            volume: 0.8,
            muted: false,
            speed: 1.0,
            skip_back: 15,
            skip_forward: 30,
            continuous: true,
            refresh_hours: 6,
            auto_download: 0,
            delete_played: false,
            download_dir: String::new(),
            episode_filter: "all".into(),
            country: country(),
            music_folders: Vec::new(),
            width: 1120.0,
            height: 740.0,
            last_page: "new".into(),
            extra: Map::new(),
        }
    }
}

/// Where Finch keeps its files. `FINCH_DATA_DIR` / `FINCH_CONFIG_DIR` override them (used for
/// testing without touching a real library).
pub struct Paths {
    pub data: PathBuf,
    pub config: PathBuf,
    pub cache: PathBuf,
}

impl Paths {
    pub fn get() -> Self {
        let pick = |env: &str, base: Option<PathBuf>| {
            std::env::var_os(env).map(PathBuf::from).unwrap_or_else(|| base.unwrap_or_else(std::env::temp_dir).join("finch"))
        };
        Self {
            data: pick("FINCH_DATA_DIR", dirs::data_dir()),
            config: pick("FINCH_CONFIG_DIR", dirs::config_dir()),
            cache: pick("FINCH_CACHE_DIR", dirs::cache_dir()),
        }
    }
}

impl Settings {
    pub fn load(config_dir: &Path) -> Self {
        let mut s: Settings = std::fs::read(config_dir.join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        s.speed = s.speed.clamp(0.5, 3.0);
        s.volume = s.volume.clamp(0.0, 1.0);
        s
    }

    pub fn save(&self, config_dir: &Path) {
        let _ = std::fs::create_dir_all(config_dir);
        let path = config_dir.join("settings.json");
        let tmp = path.with_extension("json.tmp");
        if let Ok(bytes) = serde_json::to_vec_pretty(self) {
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }

    pub fn music_folders(&self) -> Vec<PathBuf> {
        if self.music_folders.is_empty() { crate::music::default_folders() } else { self.music_folders.iter().filter(|f| !f.is_empty()).map(PathBuf::from).collect() }
    }

    pub fn download_dir(&self, data_dir: &Path) -> PathBuf {
        if self.download_dir.is_empty() { data_dir.join("episodes") } else { PathBuf::from(&self.download_dir) }
    }
}
