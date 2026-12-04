//! The system's media controls: MPRIS on Linux (top-bar player, media keys), Now Playing on
//! Mac and the media overlay on Windows.

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};

use crate::app::Action;

pub struct Media {
    controls: MediaControls,
    rx: Receiver<MediaControlEvent>,
    last: (String, String, String),
}

impl Media {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Option<Self> {
        #[cfg(target_os = "windows")]
        let hwnd = {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            match cc.window_handle().ok()?.as_raw() {
                RawWindowHandle::Win32(h) => Some(h.hwnd.get() as *mut std::ffi::c_void),
                _ => None,
            }
        };
        #[cfg(not(target_os = "windows"))]
        let hwnd = {
            let _ = cc;
            None
        };
        let config = PlatformConfig { display_name: "Finch", dbus_name: "io.github.webhookstudios.Finch", hwnd };
        let mut controls = MediaControls::new(config).ok()?;
        let (tx, rx) = channel();
        controls.attach(move |e| {
            let _ = tx.send(e);
        }).ok()?;
        Some(Self { controls, rx, last: Default::default() })
    }

    pub fn poll(&mut self) -> Vec<Action> {
        let mut out = Vec::new();
        while let Ok(e) = self.rx.try_recv() {
            out.push(match e {
                MediaControlEvent::Play | MediaControlEvent::Pause | MediaControlEvent::Toggle => Action::Toggle,
                MediaControlEvent::Next => Action::SkipBy(30.0),
                MediaControlEvent::Previous => Action::SkipBy(-15.0),
                MediaControlEvent::Stop => Action::Stop,
                MediaControlEvent::Seek(SeekDirection::Forward) => Action::SkipBy(30.0),
                MediaControlEvent::Seek(SeekDirection::Backward) => Action::SkipBy(-15.0),
                MediaControlEvent::SeekBy(SeekDirection::Forward, d) => Action::SkipBy(d.as_secs_f64()),
                MediaControlEvent::SeekBy(SeekDirection::Backward, d) => Action::SkipBy(-d.as_secs_f64()),
                MediaControlEvent::SetPosition(MediaPosition(d)) => Action::Seek(d.as_secs_f64()),
                _ => continue,
            });
        }
        out
    }

    pub fn update(&mut self, title: &str, artist: &str, art: &str, duration: f64, playing: bool, position: f64) {
        let key = (title.to_string(), artist.to_string(), art.to_string());
        if key != self.last {
            let _ = self.controls.set_metadata(MediaMetadata {
                title: Some(title),
                artist: Some(artist),
                album: None,
                cover_url: if art.is_empty() { None } else { Some(art) },
                duration: if duration > 0.0 { Some(Duration::from_secs_f64(duration)) } else { None },
            });
            self.last = key;
        }
        let progress = Some(MediaPosition(Duration::from_secs_f64(position.max(0.0))));
        let _ = self.controls.set_playback(if playing { MediaPlayback::Playing { progress } } else { MediaPlayback::Paused { progress } });
    }
}
