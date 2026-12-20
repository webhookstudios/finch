//! Finch's state and everything that changes it. The views (views.rs) only read this and queue
//! [`Action`]s, which are applied once per frame here.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::Arc;
use std::time::{Duration, Instant};

use finch_audio::{Player, State};
use finch_core::directory::{self, StationQuery};
use finch_core::{EpState, Library, Paths, Settings, Show, Station};

use crate::art::Art;
use crate::media::Media;

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    New,
    Subscriptions,
    UpNext,
    Downloads,
    Discover,
    Show(String),
    Episode(String),
    Radio,
    Favorites,
    Recent,
    Albums,
    Album(String),
    Artists,
    Artist(String),
    Songs,
}

impl Page {
    pub fn key(&self) -> &'static str {
        match self {
            Page::New => "new",
            Page::Subscriptions => "subscriptions",
            Page::UpNext => "queue",
            Page::Downloads => "downloads",
            Page::Discover => "discover",
            Page::Radio => "radio",
            Page::Favorites => "favorites",
            Page::Recent => "recent",
            Page::Show(_) | Page::Episode(_) => "subscriptions",
            Page::Albums | Page::Album(_) => "albums",
            Page::Artists | Page::Artist(_) => "artists",
            Page::Songs => "songs",
        }
    }

    pub fn from_key(k: &str) -> Page {
        match k {
            "subscriptions" => Page::Subscriptions,
            "queue" => Page::UpNext,
            "downloads" => Page::Downloads,
            "discover" => Page::Discover,
            "radio" => Page::Radio,
            "favorites" => Page::Favorites,
            "recent" => Page::Recent,
            "albums" => Page::Albums,
            "artists" => Page::Artists,
            "songs" => Page::Songs,
            _ => Page::New,
        }
    }
}

pub enum Load<T> {
    Idle,
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> Load<T> {
    pub fn is_idle(&self) -> bool {
        matches!(self, Load::Idle)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Playing {
    Episode(String),
    Station(Station),
    /// A song from the music library, by file path.
    Track(String),
}

pub enum Undo {
    States(Vec<(String, Option<EpState>)>),
}

pub struct Toast {
    pub text: String,
    pub until: Instant,
    pub undo: Option<Undo>,
}

pub enum Action {
    Go(Page),
    Back,
    PlayEpisode(String),
    PlayStation(Station),
    Toggle,
    Seek(f64),
    SkipBy(f64),
    Stop,
    Enqueue(String, bool),
    Dequeue(String),
    MoveQueue(String, isize),
    ClearQueue,
    MarkPlayed(String, bool),
    MarkAllPlayed(String),
    MarkAllSeen,
    Download(String),
    CancelDownload(String),
    DeleteDownload(String),
    Subscribe(Show),
    SubscribeFeed(String),
    Unsubscribe(String),
    Refresh,
    Search,
    LoadChart,
    RadioSearch,
    RadioCountry(String),
    RadioTag(String),
    ToggleFavorite(Station),
    ClearRecent,
    SetSpeed(f32),
    SetVolume(f32),
    ToggleMute,
    OpenUrl(String),
    Undo,
    Toast(String),
    SettingsChanged,
    ImportOpml,
    /// Plays these songs (file paths) starting at an index, shuffled or not.
    PlayTracks(Vec<String>, usize, bool),
    Next,
    Previous,
    Rescan,
    AddMusicFolder,
    RemoveMusicFolder(usize),
    WatchVideo(String),
    ExportOpml,
}

pub enum Msg {
    Chart(Result<Vec<Show>, String>),
    Search(String, Result<Vec<Show>, String>),
    Preview(String, Result<Show, String>),
    Subscribed(String, Result<Show, String>),
    Refreshed(Vec<Show>),
    Stations(StationQuery, Result<Vec<Station>, String>),
    Countries(Result<Vec<(String, String)>, String>),
    DlProgress(String, f32),
    DlDone(String, Result<std::path::PathBuf, String>),
    Imported(Vec<Show>, usize),
    Scanned(Vec<finch_core::music::Track>),
    MusicFolder(String),
    Note(String),
}

/// Things the views edit directly (text fields, the open dialogs).
pub struct UiState {
    pub search: String,
    pub radio_text: String,
    pub add_feed: String,
    pub show_add_feed: bool,
    pub show_prefs: bool,
    pub show_policies: bool,
    pub policies_tab: crate::policies::Tab,
    /// Seek bar being dragged: the position under the pointer.
    pub scrub: Option<f64>,
    pub volume_shown: Option<Instant>,
}

pub struct FinchApp {
    pub paths: Paths,
    pub settings: RefCell<Settings>,
    /// Keeps Finch in the shared Sedge look (webhookstudios/theme.json).
    pub follower: RefCell<sedge_kit::shared::Follower>,
    pub lib: Library,
    pub player: Player,
    pub art: Art,
    pub ui: RefCell<UiState>,
    actions: RefCell<Vec<Action>>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    ctx: egui::Context,

    pub page: Page,
    history: Vec<Page>,
    pub chart: Load<Vec<Show>>,
    pub results: Load<Vec<Show>>,
    pub searched: String,
    pub previews: HashMap<String, Load<Show>>,
    pub subscribing: HashSet<String>,
    pub stations: Load<Vec<Station>>,
    pub radio_query: StationQuery,
    pub countries: Load<Vec<(String, String)>>,
    pub refreshing: bool,
    pub downloads: HashMap<String, (f32, Arc<AtomicBool>)>,
    pub playing: Option<Playing>,
    pub toast: Option<Toast>,
    pub music: finch_core::music::MusicIndex,
    pub scanning: bool,
    /// The songs lined up to play, and which one is current.
    pub tracks: Vec<String>,
    pub track_at: usize,

    look: (String, String, String, bool),
    last_save: Instant,
    last_pos: Instant,
    last_state: State,
    media: Option<Media>,
}

impl FinchApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        sedge_kit::install_fonts(&ctx);
        let paths = Paths::get();
        let existed = paths.config.join("settings.json").exists();
        let mut settings = Settings::load(&paths.config);
        let follower = sedge_kit::shared::Follower::new("io.github.webhookstudios.Finch", "Finch", &mut settings.theme, &mut settings.scheme, &mut settings.accent, existed);
        let lib = Library::load(&paths.data);
        let mut player = Player::new();
        player.set_volume(if settings.muted { 0.0 } else { settings.volume });
        player.set_speed(settings.speed);
        let (tx, rx) = channel();
        let page = Page::from_key(&settings.last_page);
        let art = Art::new(ctx.clone(), paths.cache.clone());
        let mut app = Self {
            settings: RefCell::new(settings),
            follower: RefCell::new(follower),
            lib,
            player,
            art,
            ui: RefCell::new(UiState {
                search: String::new(),
                radio_text: String::new(),
                add_feed: String::new(),
                show_add_feed: false,
                show_prefs: false,
                show_policies: false,
                policies_tab: Default::default(),
                scrub: None,
                volume_shown: None,
            }),
            actions: RefCell::new(Vec::new()),
            tx,
            rx,
            ctx: ctx.clone(),
            paths,
            page,
            history: Vec::new(),
            chart: Load::Idle,
            results: Load::Idle,
            searched: String::new(),
            previews: HashMap::new(),
            subscribing: HashSet::new(),
            stations: Load::Idle,
            radio_query: StationQuery::default(),
            countries: Load::Idle,
            refreshing: false,
            downloads: HashMap::new(),
            playing: None,
            toast: None,
            music: finch_core::music::MusicIndex::default(),
            scanning: false,
            tracks: Vec::new(),
            track_at: 0,
            look: Default::default(),
            last_save: Instant::now(),
            last_pos: Instant::now(),
            last_state: State::Idle,
            media: None,
        };
        app.media = Media::new(cc);
        app.music = finch_core::music::MusicIndex::load(&app.paths.data);
        app.rescan();
        let hours = app.settings.borrow().refresh_hours;
        if app.lib.needs_refresh(hours) {
            app.refresh();
        }
        app
    }

    /// Queues something for the end of the frame.
    pub fn act(&self, a: Action) {
        self.actions.borrow_mut().push(a);
    }

    fn spawn(&self, work: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }

    pub fn toast(&mut self, text: impl Into<String>, undo: Option<Undo>) {
        self.toast = Some(Toast { text: text.into(), until: Instant::now() + Duration::from_secs(if undo.is_some() { 8 } else { 4 }), undo });
    }

    // ---- per frame ------------------------------------------------------------------------

    pub fn frame_start(&mut self, ctx: &egui::Context) {
        let moved = {
            let mut s = self.settings.borrow_mut();
            let s = &mut *s;
            self.follower.borrow_mut().poll(ctx, &mut s.theme, &mut s.scheme, &mut s.accent)
        };
        if moved {
            self.save_settings();
        }
        let s = self.settings.borrow();
        let system_dark = ctx.system_theme().map(|t| t == egui::Theme::Dark).unwrap_or(true);
        let look = (s.theme.clone(), s.scheme.clone(), s.accent.clone(), system_dark);
        drop(s);
        if look != self.look {
            let p = sedge_kit::Palette::resolve(&look.0, &look.1, &look.2, look.3);
            sedge_kit::apply(ctx, &p);
            self.look = look;
        }
        self.art.poll(ctx);
        while let Ok(msg) = self.rx.try_recv() {
            self.handle(msg);
        }
        self.track_player();
        if let Some(m) = &mut self.media {
            for a in m.poll() {
                self.actions.borrow_mut().push(a);
            }
        }
        if self.toast.as_ref().is_some_and(|t| Instant::now() > t.until) {
            self.toast = None;
        }
    }

    pub fn frame_end(&mut self) {
        let actions: Vec<Action> = std::mem::take(&mut *self.actions.borrow_mut());
        for a in actions {
            self.apply(a);
        }
        if self.last_save.elapsed() > Duration::from_secs(3) {
            self.lib.save();
            self.last_save = Instant::now();
        }
    }

    pub fn on_exit(&mut self) {
        self.save_position();
        self.lib.save();
        let mut s = self.settings.borrow_mut();
        s.last_page = self.page.key().into();
        s.save(&self.paths.config);
    }

    fn save_position(&mut self) {
        if let Some(Playing::Episode(id)) = &self.playing {
            let st = self.player.status();
            if st.position > 1.0 {
                let id = id.clone();
                let dur = self.duration_of(&id, st.duration);
                self.lib.set_position(&id, st.position, dur);
            }
        }
    }

    pub fn duration_of(&self, id: &str, reported: f64) -> f64 {
        if reported > 0.0 {
            return reported;
        }
        self.lib.episode(id).map(|(_, e)| e.duration as f64).unwrap_or(0.0)
    }

    fn track_player(&mut self) {
        let st = self.player.status();
        if st.state == State::Playing && self.last_pos.elapsed() > Duration::from_secs(5) {
            self.save_position();
            self.last_pos = Instant::now();
        }
        if st.state != self.last_state {
            if st.state == State::Paused {
                self.save_position();
            }
            if st.state == State::Ended {
                if let Some(Playing::Track(_)) = &self.playing {
                    if self.track_at + 1 < self.tracks.len() {
                        self.track_at += 1;
                        self.play_current_track();
                    }
                }
                if let Some(Playing::Episode(id)) = self.playing.clone() {
                    self.lib.mark_played(&id, true);
                    self.after_played(&id);
                    let next = self.lib.queue.first().cloned();
                    match next {
                        Some(n) if self.settings.borrow().continuous => self.play_episode(&n),
                        _ => {}
                    }
                }
            }
            if let State::Error(e) = &st.state {
                let e = e.clone();
                self.toast(e, None);
            }
            self.last_state = st.state.clone();
            self.update_media();
        }
        if matches!(st.state, State::Playing | State::Loading) {
            self.ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn after_played(&mut self, id: &str) {
        if self.settings.borrow().delete_played {
            self.lib.delete_download(id);
        }
    }

    fn update_media(&mut self) {
        let Some(m) = &mut self.media else { return };
        let st = self.player.status();
        let (title, artist, art) = match &self.playing {
            Some(Playing::Episode(id)) => match self.lib.episode(id) {
                Some((s, e)) => (e.title.clone(), s.title.clone(), if e.image.is_empty() { s.image.clone() } else { e.image.clone() }),
                None => return,
            },
            Some(Playing::Station(s)) => (st.now_playing.clone().unwrap_or_else(|| s.name.clone()), s.name.clone(), s.favicon.clone()),
            Some(Playing::Track(path)) => match self.music.track_by_path(path) {
                Some(t) => (t.title.clone(), t.artist.clone(), if t.cover.is_empty() { String::new() } else { format!("file://{}", t.cover) }),
                None => return,
            },
            None => return,
        };
        m.update(&title, &artist, &art, st.duration, matches!(st.state, State::Playing | State::Loading), st.position);
    }

    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Chart(r) => self.chart = r.map(Load::Ready).unwrap_or_else(Load::Failed),
            Msg::Search(term, r) => {
                if term == self.searched {
                    self.results = r.map(Load::Ready).unwrap_or_else(Load::Failed);
                }
            }
            Msg::Preview(feed, r) => {
                self.previews.insert(feed, r.map(Load::Ready).unwrap_or_else(Load::Failed));
            }
            Msg::Subscribed(feed, r) => {
                self.subscribing.remove(&feed);
                match r {
                    Ok(show) => {
                        let title = show.title.clone();
                        self.lib.subscribe(show);
                        self.toast(format!("Subscribed to {title}"), None);
                    }
                    Err(e) => self.toast(format!("Couldn't subscribe. {e}"), None),
                }
            }
            Msg::Refreshed(shows) => {
                self.refreshing = false;
                let n = self.settings.borrow().auto_download as usize;
                for s in shows {
                    let new = self.lib.apply_refresh(s);
                    for id in new.into_iter().take(n) {
                        self.download(&id);
                    }
                }
            }
            Msg::Stations(q, r) => {
                if q == self.radio_query {
                    self.stations = r.map(Load::Ready).unwrap_or_else(Load::Failed);
                }
            }
            Msg::Imported(shows, failed) => {
                let n = shows.len();
                for s in shows {
                    self.lib.subscribe(s);
                }
                let mut text = match n {
                    0 => "No new shows were in that list".to_string(),
                    1 => "Added 1 show".to_string(),
                    n => format!("Added {n} shows"),
                };
                if failed > 0 {
                    text.push_str(&format!(" · {failed} couldn't be reached"));
                }
                self.toast(text, None);
            }
            Msg::Scanned(tracks) => {
                self.scanning = false;
                if tracks != self.music.tracks {
                    self.music.set_tracks(tracks);
                    self.music.save(&self.paths.data);
                }
            }
            Msg::MusicFolder(f) => {
                if !f.is_empty() {
                    let mut s = self.settings.borrow_mut();
                    if s.music_folders.is_empty() {
                        s.music_folders = finch_core::music::default_folders().into_iter().map(|p| p.to_string_lossy().to_string()).collect();
                    }
                    if !s.music_folders.contains(&f) {
                        s.music_folders.push(f);
                    }
                    drop(s);
                    self.save_settings();
                    self.rescan();
                }
            }
            Msg::Note(t) => {
                if t.is_empty() {
                    self.toast = None;
                } else {
                    self.toast(t, None);
                }
            }
            Msg::Countries(r) => self.countries = r.map(Load::Ready).unwrap_or_else(Load::Failed),
            Msg::DlProgress(id, f) => {
                if let Some(d) = self.downloads.get_mut(&id) {
                    d.0 = f;
                }
            }
            Msg::DlDone(id, r) => {
                self.downloads.remove(&id);
                match r {
                    Ok(path) => self.lib.set_file(&id, &path),
                    Err(e) if e != "Cancelled." => {
                        let title = self.lib.episode(&id).map(|(_, e)| e.title.clone()).unwrap_or_default();
                        self.toast(format!("Couldn't download “{title}”. {e}"), None);
                    }
                    Err(_) => {}
                }
            }
        }
    }

    // ---- actions ----------------------------------------------------------------------------

    pub fn go(&mut self, page: Page) {
        if page != self.page {
            let prev = std::mem::replace(&mut self.page, page);
            if matches!(self.page, Page::Show(_) | Page::Episode(_)) {
                self.history.push(prev);
            } else {
                self.history.clear();
            }
        }
        self.on_page_shown();
    }

    pub fn can_go_back(&self) -> bool {
        !self.history.is_empty()
    }

    fn on_page_shown(&mut self) {
        match self.page.clone() {
            Page::Discover if self.chart.is_idle() => self.load_chart(),
            Page::Radio if self.stations.is_idle() => {
                if self.countries.is_idle() {
                    self.countries = Load::Loading;
                    self.spawn(|| Msg::Countries(directory::countries()));
                }
                self.radio_search();
            }
            Page::Show(feed) if !self.lib.is_subscribed(&feed) && !self.previews.contains_key(&feed) => {
                self.previews.insert(feed.clone(), Load::Loading);
                self.spawn(move || Msg::Preview(feed.clone(), finch_core::net::fetch(&feed).and_then(|d| finch_core::feeds::parse(&d, &feed))));
            }
            _ => {}
        }
    }

    fn load_chart(&mut self) {
        self.chart = Load::Loading;
        let cc = self.settings.borrow().country.clone();
        self.spawn(move || Msg::Chart(directory::top_podcasts(&cc)));
    }

    fn radio_search(&mut self) {
        self.radio_query.name = self.ui.borrow().radio_text.trim().to_string();
        let q = self.radio_query.clone();
        self.stations = Load::Loading;
        self.spawn(move || Msg::Stations(q.clone(), directory::stations(&q)));
    }

    pub fn refresh(&mut self) {
        if self.refreshing || self.lib.podcasts.is_empty() {
            return;
        }
        self.refreshing = true;
        let feeds: Vec<String> = self.lib.podcasts.iter().map(|p| p.feed.clone()).collect();
        self.spawn(move || {
            // A few at a time, so a long list doesn't take forever.
            let out = Arc::new(std::sync::Mutex::new(Vec::new()));
            let feeds = Arc::new(std::sync::Mutex::new(feeds));
            let workers: Vec<_> = (0..4)
                .map(|_| {
                    let (out, feeds) = (out.clone(), feeds.clone());
                    std::thread::spawn(move || {
                        loop {
                            let Some(feed) = feeds.lock().unwrap().pop() else { break };
                            if let Ok(show) = finch_core::net::fetch(&feed).and_then(|d| finch_core::feeds::parse(&d, &feed)) {
                                out.lock().unwrap().push(show);
                            }
                        }
                    })
                })
                .collect();
            for w in workers {
                let _ = w.join();
            }
            Msg::Refreshed(std::mem::take(&mut *out.lock().unwrap()))
        });
    }

    pub fn play_episode(&mut self, id: &str) {
        self.save_position();
        let Some((_, ep)) = self.lib.episode(id) else { return };
        let st = self.lib.st(id);
        let start = if st.played { 0.0 } else { st.pos.unwrap_or(0.0) };
        let loc = self.lib.play_location(ep);
        self.player.load(&loc, start, false);
        if st.played {
            self.lib.mark_played(id, false);
        }
        self.lib.mark_seen(&[id.to_string()]);
        self.lib.dequeue(id);
        self.playing = Some(Playing::Episode(id.to_string()));
        self.last_state = State::Idle;
        self.update_media();
    }

    pub fn rescan(&mut self) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        let folders = self.settings.borrow().music_folders();
        let prev = self.music.tracks.clone();
        let cache = self.paths.cache.clone();
        self.spawn(move || Msg::Scanned(finch_core::music::MusicIndex::scan(&folders, &prev, &cache)));
    }

    fn play_current_track(&mut self) {
        let Some(path) = self.tracks.get(self.track_at).cloned() else { return };
        self.player.load(&path, 0.0, false);
        self.playing = Some(Playing::Track(path));
        self.last_state = State::Idle;
        self.update_media();
    }

    pub fn play_station(&mut self, st: Station) {
        self.save_position();
        self.player.load(&st.url, 0.0, true);
        self.lib.played_station(&st);
        let uuid = st.uuid.clone();
        std::thread::spawn(move || directory::count_click(&uuid));
        self.playing = Some(Playing::Station(st));
        self.last_state = State::Idle;
        self.update_media();
    }

    fn download(&mut self, id: &str) {
        if self.downloads.contains_key(id) || self.lib.st(id).file.is_some() {
            return;
        }
        let dir = self.settings.borrow().download_dir(&self.paths.data);
        let (Some(path), Some((_, ep))) = (self.lib.download_path(id, &dir), self.lib.episode(id)) else { return };
        let url = ep.url.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.downloads.insert(id.to_string(), (0.0, cancel.clone()));
        let (tx, ctx, id) = (self.tx.clone(), self.ctx.clone(), id.to_string());
        std::thread::spawn(move || {
            let mut last = 0.0f32;
            let r = finch_core::net::download(
                &url,
                &path,
                |got, total| {
                    let f = if total > 0 { got as f32 / total as f32 } else { -1.0 };
                    if f < 0.0 || f - last >= 0.01 {
                        last = f;
                        let _ = tx.send(Msg::DlProgress(id.clone(), f));
                        ctx.request_repaint();
                    }
                },
                || !cancel.load(Ordering::Relaxed),
            );
            let _ = tx.send(Msg::DlDone(id, r));
            ctx.request_repaint();
        });
    }

    fn apply(&mut self, a: Action) {
        match a {
            Action::Go(p) => self.go(p),
            Action::Back => {
                if let Some(p) = self.history.pop() {
                    self.page = p;
                }
            }
            Action::PlayEpisode(id) => {
                if self.playing == Some(Playing::Episode(id.clone())) {
                    self.player.toggle();
                } else {
                    self.play_episode(&id);
                }
            }
            Action::PlayStation(st) => {
                if matches!(&self.playing, Some(Playing::Station(s)) if s.key() == st.key()) {
                    self.player.toggle();
                } else {
                    self.play_station(st);
                }
            }
            Action::Toggle => {
                if self.playing.is_some() {
                    self.player.toggle();
                }
            }
            Action::Seek(s) => self.player.seek(s),
            Action::SkipBy(d) => {
                let p = self.player.position();
                self.player.seek((p + d).max(0.0));
            }
            Action::Stop => {
                self.save_position();
                self.player.stop();
                self.playing = None;
            }
            Action::Enqueue(id, front) => {
                self.lib.enqueue(&id, front);
                self.toast(if front { "Plays next" } else { "Added to Up Next" }, None);
            }
            Action::Dequeue(id) => self.lib.dequeue(&id),
            Action::MoveQueue(id, d) => self.lib.move_in_queue(&id, d),
            Action::ClearQueue => self.lib.clear_queue(),
            Action::MarkPlayed(id, p) => {
                self.lib.mark_played(&id, p);
                if p {
                    self.after_played(&id);
                }
            }
            Action::MarkAllPlayed(feed) => {
                let ids: Vec<String> = self.lib.show(&feed).map(|s| s.episodes.iter().map(|e| e.id.clone()).collect()).unwrap_or_default();
                let before = self.lib.mark_all_played(&ids);
                self.toast("Marked all as played", Some(Undo::States(before)));
            }
            Action::MarkAllSeen => {
                let ids: Vec<String> = self.lib.new_episodes().into_iter().map(|(_, e)| e.id.clone()).collect();
                self.lib.mark_seen(&ids);
            }
            Action::Download(id) => self.download(&id),
            Action::CancelDownload(id) => {
                if let Some((_, c)) = self.downloads.get(&id) {
                    c.store(true, Ordering::Relaxed);
                }
            }
            Action::DeleteDownload(id) => self.lib.delete_download(&id),
            Action::Subscribe(show) => {
                if !show.episodes.is_empty() {
                    let title = show.title.clone();
                    self.lib.subscribe(show);
                    self.toast(format!("Subscribed to {title}"), None);
                } else {
                    self.apply(Action::SubscribeFeed(show.feed));
                }
            }
            Action::SubscribeFeed(feed) => {
                let feed = feed.trim().to_string();
                if feed.is_empty() || self.lib.is_subscribed(&feed) || !self.subscribing.insert(feed.clone()) {
                    return;
                }
                if let Some(Load::Ready(show)) = self.previews.get(&feed) {
                    let show = show.clone();
                    self.subscribing.remove(&feed);
                    self.apply(Action::Subscribe(show));
                    return;
                }
                self.spawn(move || Msg::Subscribed(feed.clone(), finch_core::net::fetch(&feed).and_then(|d| finch_core::feeds::parse(&d, &feed))));
            }
            Action::Unsubscribe(feed) => {
                if matches!(&self.playing, Some(Playing::Episode(id)) if self.lib.episode(id).is_some_and(|(s, _)| s.feed == feed)) {
                    self.apply(Action::Stop);
                }
                let title = self.lib.show(&feed).map(|s| s.title.clone()).unwrap_or_default();
                for f in self.lib.unsubscribe(&feed) {
                    let _ = std::fs::remove_file(f);
                }
                self.previews.remove(&feed);
                self.toast(format!("Unsubscribed from {title}"), None);
            }
            Action::Refresh => self.refresh(),
            Action::Search => {
                let term = self.ui.borrow().search.trim().to_string();
                if term.is_empty() {
                    self.results = Load::Idle;
                    self.searched.clear();
                    return;
                }
                if term == self.searched && !matches!(self.results, Load::Failed(_)) {
                    return;
                }
                // A pasted feed address goes straight to that show.
                if term.starts_with("http://") || term.starts_with("https://") {
                    self.go(Page::Show(term));
                    return;
                }
                self.searched = term.clone();
                self.results = Load::Loading;
                let cc = self.settings.borrow().country.clone();
                self.spawn(move || Msg::Search(term.clone(), directory::search_podcasts(&term, &cc)));
            }
            Action::LoadChart => self.load_chart(),
            Action::RadioSearch => self.radio_search(),
            Action::RadioCountry(c) => {
                self.radio_query.countrycode = c;
                self.radio_search();
            }
            Action::RadioTag(t) => {
                self.radio_query.tag = t;
                self.radio_search();
            }
            Action::ToggleFavorite(st) => self.lib.toggle_favorite(&st),
            Action::ClearRecent => self.lib.clear_recent(),
            Action::SetSpeed(s) => {
                self.player.set_speed(s);
                self.settings.borrow_mut().speed = s;
                self.save_settings();
            }
            Action::SetVolume(v) => {
                let mut s = self.settings.borrow_mut();
                s.volume = v;
                s.muted = false;
                drop(s);
                self.player.set_volume(v);
            }
            Action::ToggleMute => {
                let mut s = self.settings.borrow_mut();
                s.muted = !s.muted;
                let v = if s.muted { 0.0 } else { s.volume };
                drop(s);
                self.player.set_volume(v);
                self.save_settings();
            }
            Action::OpenUrl(u) => self.ctx.open_url(egui::OpenUrl::new_tab(u)),
            Action::Undo => {
                if let Some(Toast { undo: Some(Undo::States(before)), .. }) = self.toast.take() {
                    self.lib.restore_states(before);
                }
            }
            Action::Toast(t) => self.toast(t, None),
            Action::SettingsChanged => self.save_settings(),
            Action::PlayTracks(mut list, start, shuffle) => {
                if list.is_empty() {
                    return;
                }
                self.save_position();
                let mut at = start.min(list.len() - 1);
                if shuffle {
                    // A small xorshift is plenty for shuffling a play list.
                    let mut x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1;
                    for i in (1..list.len()).rev() {
                        x ^= x << 13;
                        x ^= x >> 7;
                        x ^= x << 17;
                        list.swap(i, (x % (i as u64 + 1)) as usize);
                    }
                    at = 0;
                }
                self.tracks = list;
                self.track_at = at;
                self.play_current_track();
            }
            Action::Next => match &self.playing {
                Some(Playing::Track(_)) => {
                    if self.track_at + 1 < self.tracks.len() {
                        self.track_at += 1;
                        self.play_current_track();
                    }
                }
                Some(Playing::Episode(_)) => {
                    let f = self.settings.borrow().skip_forward as f64;
                    self.apply(Action::SkipBy(f));
                }
                _ => {}
            },
            Action::Previous => match &self.playing {
                Some(Playing::Track(_)) => {
                    // Back to the start first, like a CD player; a second press goes back a song.
                    if self.player.position() > 3.0 || self.track_at == 0 {
                        self.player.seek(0.0);
                    } else {
                        self.track_at -= 1;
                        self.play_current_track();
                    }
                }
                Some(Playing::Episode(_)) => {
                    let b = self.settings.borrow().skip_back as f64;
                    self.apply(Action::SkipBy(-b));
                }
                _ => {}
            },
            Action::Rescan => self.rescan(),
            Action::AddMusicFolder => {
                self.spawn(|| {
                    let picked = pollster::block_on(rfd::AsyncFileDialog::new().set_title("Add a Music Folder").pick_folder());
                    Msg::MusicFolder(picked.map(|f| f.path().to_string_lossy().to_string()).unwrap_or_default())
                });
            }
            Action::RemoveMusicFolder(i) => {
                let mut s = self.settings.borrow_mut();
                if s.music_folders.is_empty() {
                    s.music_folders = finch_core::music::default_folders().into_iter().map(|p| p.to_string_lossy().to_string()).collect();
                }
                if i < s.music_folders.len() {
                    s.music_folders.remove(i);
                }
                if s.music_folders.is_empty() {
                    // An empty list would mean "the Music folder" again; keep a marker instead.
                    s.music_folders.push(String::new());
                }
                drop(s);
                self.save_settings();
                self.rescan();
            }
            Action::WatchVideo(id) => {
                let Some((_, ep)) = self.lib.episode(&id) else { return };
                let loc = self.lib.play_location(ep);
                // Pause the sound here; the video plays in the system's own player or browser.
                if self.playing == Some(Playing::Episode(id.clone())) && self.player.is_playing() {
                    self.player.pause();
                }
                if let Err(e) = open::that_detached(&loc) {
                    self.toast(format!("Couldn't open the video ({e})"), None);
                }
            }
            Action::ImportOpml => {
                let known: HashSet<String> = self.lib.podcasts.iter().map(|p| p.feed.clone()).collect();
                self.spawn(move || {
                    let picked = pollster::block_on(
                        rfd::AsyncFileDialog::new().set_title("Import Subscriptions").add_filter("Subscription lists (OPML)", &["opml", "xml"]).pick_file(),
                    );
                    let Some(file) = picked else { return Msg::Note(String::new()) };
                    let data = pollster::block_on(file.read());
                    let feeds = match finch_core::feeds::read_opml(&data) {
                        Ok(f) => f,
                        Err(e) => return Msg::Note(e),
                    };
                    let todo: Vec<String> = feeds.into_iter().filter(|f| !known.contains(f)).collect();
                    let results: Vec<Result<Show, String>> = std::thread::scope(|sc| {
                        let chunks: Vec<_> = todo.chunks(todo.len().div_ceil(4).max(1)).collect();
                        let handles: Vec<_> = chunks
                            .into_iter()
                            .map(|c| {
                                sc.spawn(move || {
                                    c.iter().map(|f| finch_core::net::fetch(f).and_then(|d| finch_core::feeds::parse(&d, f))).collect::<Vec<_>>()
                                })
                            })
                            .collect();
                        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
                    });
                    let failed = results.iter().filter(|r| r.is_err()).count();
                    Msg::Imported(results.into_iter().flatten().collect(), failed)
                });
                self.toast("Choose a subscription list to import…", None);
            }
            Action::ExportOpml => {
                let shows: Vec<Show> = self.lib.shows().into_iter().map(|s| Show { episodes: Vec::new(), ..s.clone() }).collect();
                self.spawn(move || {
                    let picked = pollster::block_on(
                        rfd::AsyncFileDialog::new()
                            .set_title("Export Subscriptions")
                            .set_file_name("Finch subscriptions.opml")
                            .add_filter("Subscription lists (OPML)", &["opml"])
                            .save_file(),
                    );
                    let Some(file) = picked else { return Msg::Note(String::new()) };
                    let refs: Vec<&Show> = shows.iter().collect();
                    match pollster::block_on(file.write(finch_core::feeds::write_opml(&refs).as_bytes())) {
                        Ok(()) => Msg::Note(format!("Exported {} shows", shows.len())),
                        Err(e) => Msg::Note(format!("Couldn't save the list ({e})")),
                    }
                });
            }
        }
    }

    /// One step of the screenshot test mode (see main.rs).
    pub fn shot_step(&mut self, step: &str) {
        if let Some(feed) = step.strip_prefix("show:") {
            self.go(Page::Show(feed.to_string()));
        } else if let Some(n) = step.strip_prefix("play:") {
            let n: usize = n.parse().unwrap_or(0);
            let id = self.lib.podcasts.first().and_then(|s| s.episodes.get(n)).map(|e| e.id.clone());
            if let Some(id) = id {
                self.play_episode(&id);
                self.go(Page::Episode(id));
            }
        } else if let Some(q) = step.strip_prefix("search:") {
            self.ui.borrow_mut().search = q.to_string();
            self.go(Page::Discover);
            self.apply(Action::Search);
        } else if step == "radio-play" {
            if let Load::Ready(list) = &self.stations {
                if let Some(st) = list.first().cloned() {
                    self.play_station(st);
                }
            }
        } else if step == "album_play" {
            if let Some(a) = self.music.albums.first() {
                let key = a.key.clone();
                let list: Vec<String> = a.tracks.iter().map(|&i| self.music.tracks[i].path.clone()).collect();
                self.apply(Action::PlayTracks(list, 1, false));
                self.go(Page::Album(key));
            }
        } else if step == "policies" {
            self.ui.borrow_mut().show_policies = true;
        } else if let Some(t) = step.strip_prefix("theme:") {
            self.settings.borrow_mut().theme = t.to_string();
        } else if let Some(t) = step.strip_prefix("scheme:") {
            self.settings.borrow_mut().scheme = t.to_string();
        } else {
            self.go(Page::from_key(step));
        }
    }

    /// The once-ever theme popup and the "Using your … theme" note, over everything else.
    pub fn theme_overlays(&self, ctx: &egui::Context) {
        let changed = {
            let mut s = self.settings.borrow_mut();
            let s = &mut *s;
            sedge_kit::shared::overlays(ctx, &mut self.follower.borrow_mut(), &mut s.theme, &mut s.scheme, &mut s.accent).changed
        };
        if changed {
            self.save_settings();
        }
    }

    pub fn save_settings(&self) {
        let mut s = self.settings.borrow_mut();
        s.last_page = self.page.key().into();
        s.save(&self.paths.config);
    }
}
