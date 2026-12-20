//! Everything Finch draws. Views read the app and queue Actions; they never change it directly.

use std::time::Instant;

use egui::{Align, Color32, CornerRadius, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};
use finch_audio::State;
use finch_core::{Episode, Show, Station};
use sedge_kit::{self as kit, icons};

use crate::app::{Action, FinchApp, Load, Page, Playing};

const SIDEBAR_W: f32 = 236.0;
const ROW_H: f32 = 68.0;

// ---- formatting ----------------------------------------------------------------------------

pub fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

pub(crate) fn length(secs: i64) -> String {
    if secs <= 0 {
        return String::new();
    }
    let m = (secs + 30) / 60;
    if m >= 60 { format!("{} h {} min", m / 60, m % 60) } else { format!("{m} min") }
}

pub(crate) fn day(ts: i64) -> String {
    use chrono::{Datelike, Local, TimeZone};
    let Some(d) = Local.timestamp_opt(ts, 0).single() else { return String::new() };
    let today = Local::now().date_naive();
    let days = (today - d.date_naive()).num_days();
    match days {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => d.format("%A").to_string(),
        _ if d.year() == today.year() => d.format("%b %-d").to_string(),
        _ => d.format("%b %-d, %Y").to_string(),
    }
}

pub(crate) fn muted(ui: &Ui, text: impl Into<String>) -> RichText {
    RichText::new(text).color(kit::palette(ui.ctx()).muted)
}

// ---- pictures ------------------------------------------------------------------------------

pub(crate) fn art(app: &FinchApp, ui: &mut Ui, url: &str, side: f32, radius: u8, fallback: &str) -> egui::Response {
    let p = kit::palette(ui.ctx());
    match app.art.get(url) {
        Some(tex) => ui.add(
            egui::Image::from_texture(egui::load::SizedTexture::from_handle(&tex))
                .fit_to_exact_size(Vec2::splat(side))
                .corner_radius(CornerRadius::same(radius))
                .sense(Sense::click()),
        ),
        None => {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
            ui.painter().rect_filled(rect, CornerRadius::same(radius), kit::mix(p.window_bg, p.fg, 0.08));
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, fallback, egui::FontId::proportional(side * 0.4), p.muted);
            resp
        }
    }
}

// ---- the window ----------------------------------------------------------------------------

pub fn window(app: &FinchApp, ui: &mut Ui) {
    let p = kit::palette(ui.ctx());
    keys(app, ui);

    if app.playing.is_some() {
        egui::Panel::bottom("player")
            .exact_size(80.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(p.header_bg).inner_margin(Margin::symmetric(14, 8)).stroke(Stroke::new(1.0, p.line)))
            .show(ui, |ui| player_bar(app, ui));
    }

    egui::Panel::left("sidebar")
        .exact_size(SIDEBAR_W)
        .resizable(false)
        .frame(egui::Frame::new().fill(p.sidebar_bg).inner_margin(Margin::symmetric(10, 8)).stroke(Stroke::new(1.0, p.line)))
        .show(ui, |ui| sidebar(app, ui));

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.view_bg).inner_margin(Margin { left: 28, right: 20, top: 12, bottom: 0 }))
        .show(ui, |ui| {
            header(app, ui);
            ui.add_space(6.0);
            match app.page.clone() {
                Page::New => new_episodes(app, ui),
                Page::Subscriptions => subscriptions(app, ui),
                Page::UpNext => up_next(app, ui),
                Page::Downloads => downloads(app, ui),
                Page::Discover => discover(app, ui),
                Page::Show(feed) => show_page(app, ui, &feed),
                Page::Episode(id) => episode_page(app, ui, &id),
                Page::Radio => radio(app, ui),
                Page::Favorites => station_list(app, ui, &app.lib.favorites, "No favorite stations yet", "Tap the star on a station to keep it here."),
                Page::Recent => station_list(app, ui, &app.lib.recent, "Nothing played yet", "Stations you listen to show up here."),
                Page::Albums => crate::music_views::albums(app, ui),
                Page::Album(key) => crate::music_views::album(app, ui, &key),
                Page::Artists => crate::music_views::artists(app, ui),
                Page::Artist(name) => crate::music_views::artist(app, ui, &name),
                Page::Songs => crate::music_views::songs(app, ui),
            }
        });

    toast(app, ui);
    dialogs(app, ui);
}

fn keys(app: &FinchApp, ui: &mut Ui) {
    if ui.ctx().memory(|m| m.focused().is_some()) {
        return;
    }
    let (back, fwd) = {
        let s = app.settings.borrow();
        (s.skip_back as f64, s.skip_forward as f64)
    };
    ui.input(|i| {
        if i.key_pressed(egui::Key::Space) {
            app.act(Action::Toggle);
        }
        if i.key_pressed(egui::Key::ArrowLeft) {
            app.act(Action::SkipBy(-back));
        }
        if i.key_pressed(egui::Key::ArrowRight) {
            app.act(Action::SkipBy(fwd));
        }
    });
}

// ---- sidebar -------------------------------------------------------------------------------

fn nav_item(app: &FinchApp, ui: &mut Ui, page: Page, icon: &str, label: &str, count: usize) {
    let p = kit::palette(ui.ctx());
    let selected = app.page.key() == page.key() && !matches!(app.page, Page::Show(_) | Page::Episode(_)) || app.page == page;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
    let fill = if selected { kit::mix(p.sidebar_bg, p.fg, 0.1) } else if resp.hovered() { kit::mix(p.sidebar_bg, p.fg, 0.05) } else { Color32::TRANSPARENT };
    ui.painter().rect_filled(rect, CornerRadius::same(9), fill);
    let fg = p.fg;
    ui.painter().text(rect.left_center() + Vec2::new(14.0, 0.0), egui::Align2::LEFT_CENTER, icon, egui::FontId::proportional(18.0), if selected { p.accent } else { fg });
    ui.painter().text(rect.left_center() + Vec2::new(42.0, 0.0), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(14.5), fg);
    if count > 0 {
        ui.painter().text(rect.right_center() - Vec2::new(12.0, 0.0), egui::Align2::RIGHT_CENTER, count.to_string(), egui::FontId::proportional(13.0), p.muted);
    }
    if resp.clicked() {
        app.act(Action::Go(page));
    }
}

fn sidebar(app: &FinchApp, ui: &mut Ui) {
    let p = kit::palette(ui.ctx());
    ui.horizontal(|ui| {
        let refreshing = app.refreshing;
        let r = kit::icon_button_sized(ui, if refreshing { icons::HOURGLASS } else { icons::ARROWS_CLOCKWISE }, "Check for new episodes", 17.0, !refreshing, Some("checking now"));
        if r.clicked() {
            app.act(Action::Refresh);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let menu = kit::icon_button_sized(ui, icons::LIST, "Main menu", 18.0, true, None);
            main_menu(app, &menu);
            ui.with_layout(Layout::centered_and_justified(egui::Direction::LeftToRight), |ui| {
                ui.label(kit::display("Finch", 18.0));
            });
        });
    });
    ui.add_space(8.0);
    let section = |ui: &mut Ui, t: &str| {
        ui.add_space(6.0);
        ui.label(RichText::new(t).size(13.0).strong().color(p.muted));
        ui.add_space(2.0);
    };
    section(ui, "Podcasts");
    nav_item(app, ui, Page::New, icons::ENVELOPE_SIMPLE, "New Episodes", app.lib.new_count());
    nav_item(app, ui, Page::Subscriptions, icons::MICROPHONE, "Subscriptions", 0);
    nav_item(app, ui, Page::UpNext, icons::LIST_NUMBERS, "Up Next", app.lib.queue.len());
    nav_item(app, ui, Page::Downloads, icons::DOWNLOAD_SIMPLE, "Downloads", app.downloads.len());
    nav_item(app, ui, Page::Discover, icons::MAGNIFYING_GLASS, "Discover", 0);
    section(ui, "Music");
    nav_item(app, ui, Page::Albums, icons::VINYL_RECORD, "Albums", 0);
    nav_item(app, ui, Page::Artists, icons::MICROPHONE_STAGE, "Artists", 0);
    nav_item(app, ui, Page::Songs, icons::MUSIC_NOTES, "Songs", 0);
    section(ui, "Radio");
    nav_item(app, ui, Page::Radio, icons::RADIO, "Browse Stations", 0);
    nav_item(app, ui, Page::Favorites, icons::STAR, "Favorites", 0);
    nav_item(app, ui, Page::Recent, icons::CLOCK_COUNTER_CLOCKWISE, "Recently Played", 0);

    // A quiet link to the legal pages, tucked in the bottom-left corner.
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        ui.add_space(2.0);
        let r = ui
            .add(egui::Label::new(RichText::new("Policies").size(12.0).color(p.muted)).sense(Sense::click()))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Privacy, terms and credits");
        if r.hovered() {
            let y = r.rect.bottom() - 1.0;
            ui.painter().hline(r.rect.x_range(), y, Stroke::new(1.0, p.muted));
        }
        if r.clicked() {
            app.ui.borrow_mut().show_policies = true;
        }
    });
}

fn main_menu(app: &FinchApp, button: &egui::Response) {
    // A click on the themes header or switch keeps the menu open; the items close it themselves.
    egui::Popup::menu(button).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        let changed = {
            let mut s = app.settings.borrow_mut();
            let s = &mut *s;
            kit::shared::theme_section(ui, &mut app.follower.borrow_mut(), &mut s.theme, &mut s.scheme, &mut s.accent).changed
        };
        if changed {
            app.act(Action::SettingsChanged);
        }
        ui.separator();
        if ui.button(format!("{}  Add a Podcast by Address…", icons::LINK)).clicked() {
            app.ui.borrow_mut().show_add_feed = true;
            ui.close();
        }
        if ui.button(format!("{}  Import Subscriptions…", icons::FILE_ARROW_DOWN)).clicked() {
            app.act(Action::ImportOpml);
            ui.close();
        }
        let none = app.lib.podcasts.is_empty();
        if ui.add_enabled(!none, egui::Button::new(format!("{}  Export Subscriptions…", icons::FILE_ARROW_UP))).on_disabled_hover_text("Subscribe to a show first").clicked() {
            app.act(Action::ExportOpml);
            ui.close();
        }
        ui.separator();
        if ui.button(format!("{}  Preferences", icons::GEAR)).clicked() {
            app.ui.borrow_mut().show_prefs = true;
            ui.close();
        }
    });
}

// ---- page header ---------------------------------------------------------------------------

fn header(app: &FinchApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.set_min_height(36.0);
        if app.can_go_back() && kit::icon_button(ui, icons::CARET_LEFT, "Back").clicked() {
            app.act(Action::Back);
        }
        let title = match &app.page {
            Page::New => "New Episodes",
            Page::Subscriptions => "Subscriptions",
            Page::UpNext => "Up Next",
            Page::Downloads => "Downloads",
            Page::Discover => "Discover",
            Page::Radio => "Browse Stations",
            Page::Favorites => "Favorite Stations",
            Page::Recent => "Recently Played",
            Page::Albums => "Albums",
            Page::Artists => "Artists",
            Page::Songs => "Songs",
            Page::Show(_) | Page::Episode(_) | Page::Album(_) | Page::Artist(_) => "",
        };
        if !title.is_empty() {
            ui.label(kit::display(title, 24.0));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| match &app.page {
            Page::New if app.lib.new_count() > 0 => {
                if kit::icon_button(ui, icons::CHECKS, "Mark all as seen").clicked() {
                    app.act(Action::MarkAllSeen);
                }
            }
            Page::UpNext if !app.lib.queue.is_empty() => {
                if kit::icon_button(ui, icons::TRASH, "Clear Up Next").clicked() {
                    app.act(Action::ClearQueue);
                }
            }
            Page::Albums | Page::Artists | Page::Songs => {
                let r = kit::icon_button_sized(ui, if app.scanning { icons::HOURGLASS } else { icons::ARROWS_CLOCKWISE }, "Look for new music", 17.0, !app.scanning, Some("looking now"));
                if r.clicked() {
                    app.act(Action::Rescan);
                }
                if kit::icon_button(ui, icons::FOLDER_PLUS, "Add a music folder").clicked() {
                    app.act(Action::AddMusicFolder);
                }
                if matches!(app.page, Page::Songs | Page::Albums) && !app.music.tracks.is_empty() && kit::icon_button(ui, icons::SHUFFLE, "Shuffle all songs").clicked() {
                    app.act(Action::PlayTracks(app.music.tracks.iter().map(|t| t.path.clone()).collect(), 0, true));
                }
            }
            Page::Recent if !app.lib.recent.is_empty() => {
                if kit::icon_button(ui, icons::TRASH, "Clear the list").clicked() {
                    app.act(Action::ClearRecent);
                }
            }
            _ => {}
        });
    });
}

pub(crate) fn empty(ui: &mut Ui, icon: &str, title: &str, body: &str) -> bool {
    let p = kit::palette(ui.ctx());
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.22);
        ui.label(RichText::new(icon).size(56.0).color(kit::mix(p.muted, p.view_bg, 0.3)));
        ui.add_space(8.0);
        ui.label(kit::display(title, 22.0));
        ui.label(RichText::new(body).color(p.muted));
        let _ = &mut clicked;
    });
    clicked
}

pub(crate) fn spinner_page(ui: &mut Ui, text: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.3);
        ui.spinner();
        ui.label(muted(ui, text));
    });
}

fn failed(app: &FinchApp, ui: &mut Ui, msg: &str, retry: Action) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.25);
        ui.label(RichText::new(icons::WIFI_SLASH).size(48.0));
        ui.label(kit::display("Couldn't load this", 20.0));
        ui.label(muted(ui, msg));
        ui.add_space(6.0);
        if kit::suggested_button(ui, "Try Again").clicked() {
            app.act(retry);
        }
    });
}

// ---- episode rows ----------------------------------------------------------------------------

fn episode_menu(app: &FinchApp, ui: &mut Ui, ep: &Episode, with_show: Option<&Show>) {
    let st = app.lib.st(&ep.id);
    let queued = app.lib.queue.contains(&ep.id);
    if ui.button(format!("{}  Play Next", icons::ARROW_LINE_UP)).clicked() {
        app.act(Action::Enqueue(ep.id.clone(), true));
        ui.close();
    }
    if queued {
        if ui.button(format!("{}  Remove from Up Next", icons::MINUS_CIRCLE)).clicked() {
            app.act(Action::Dequeue(ep.id.clone()));
            ui.close();
        }
    } else if ui.button(format!("{}  Add to Up Next", icons::LIST_PLUS)).clicked() {
        app.act(Action::Enqueue(ep.id.clone(), false));
        ui.close();
    }
    let (label, val) = if st.played { ("Mark as Unplayed", false) } else { ("Mark as Played", true) };
    if ui.button(format!("{}  {label}", icons::CHECK_CIRCLE)).clicked() {
        app.act(Action::MarkPlayed(ep.id.clone(), val));
        ui.close();
    }
    if st.file.is_some() && ui.button(format!("{}  Delete Download", icons::TRASH)).clicked() {
        app.act(Action::DeleteDownload(ep.id.clone()));
        ui.close();
    }
    if ep.is_video() && ui.button(format!("{}  Watch Video", icons::VIDEO_CAMERA)).clicked() {
        app.act(Action::WatchVideo(ep.id.clone()));
        ui.close();
    }
    if ui.button(format!("{}  Episode Details", icons::INFO)).clicked() {
        app.act(Action::Go(Page::Episode(ep.id.clone())));
        ui.close();
    }
    if let Some(show) = with_show {
        if ui.button(format!("{}  Go to Show", icons::MICROPHONE)).clicked() {
            app.act(Action::Go(Page::Show(show.feed.clone())));
            ui.close();
        }
    }
}

fn episode_row(app: &FinchApp, ui: &mut Ui, show: &Show, ep: &Episode, show_name: bool, subscribed: bool) {
    let p = kit::palette(ui.ctx());
    let st = app.lib.st(&ep.id);
    let is_current = app.playing == Some(Playing::Episode(ep.id.clone()));
    let playing_now = is_current && app.player.is_playing();
    let (rect, row) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::click());
    if row.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(10), p.hover);
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(10.0, 8.0))).layout(Layout::left_to_right(Align::Center)));
    let ui = &mut child;
    let img = if ep.image.is_empty() { &show.image } else { &ep.image };
    art(app, ui, img, 50.0, 8, icons::MICROPHONE);
    ui.add_space(4.0);
    let right_w = 132.0;
    let text_w = (ui.available_width() - right_w).max(80.0);
    ui.allocate_ui_with_layout(Vec2::new(text_w, 50.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(text_w);
        let title_color = if st.played { p.muted } else { p.fg };
        ui.add(egui::Label::new(RichText::new(&ep.title).strong().color(title_color)).truncate());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if subscribed && app.lib.is_new(ep) {
                kit::badge(ui, "New");
            }
            if ep.is_video() {
                ui.label(RichText::new(icons::VIDEO_CAMERA).size(14.0).color(p.muted)).on_hover_text("Video episode: Finch plays its sound");
            }
            let mut bits = Vec::new();
            if show_name {
                bits.push(show.title.clone());
            }
            bits.push(day(ep.date));
            if let Some(pos) = st.pos.filter(|_| !st.played && ep.duration > 0) {
                bits.push(format!("{} left", length(ep.duration - pos as i64)));
            } else if ep.duration > 0 {
                bits.push(length(ep.duration));
            }
            if st.played {
                bits.push("Played".into());
            }
            ui.add(egui::Label::new(muted(ui, bits.into_iter().filter(|b| !b.is_empty()).collect::<Vec<_>>().join(" · ")).size(13.0)).truncate());
        });
        if let (Some(pos), true) = (st.pos, ep.duration > 0 && !st.played) {
            let (bar, _) = ui.allocate_exact_size(Vec2::new(120.0, 3.0), Sense::hover());
            ui.painter().rect_filled(bar, CornerRadius::same(2), p.line);
            let mut done = bar;
            done.set_width(bar.width() * (pos as f32 / ep.duration as f32).clamp(0.0, 1.0));
            ui.painter().rect_filled(done, CornerRadius::same(2), p.accent);
        }
    });
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let more = kit::icon_button_sized(ui, icons::DOTS_THREE_VERTICAL, "More", 18.0, true, None);
        egui::Popup::menu(&more).show(|ui| episode_menu(app, ui, ep, if show_name { Some(show) } else { None }));
        let play_icon = if playing_now { icons::PAUSE } else { icons::PLAY };
        if kit::icon_button_sized(ui, play_icon, if playing_now { "Pause" } else { "Play" }, 18.0, true, None).clicked() {
            app.act(Action::PlayEpisode(ep.id.clone()));
        }
        if subscribed {
            if let Some((f, _)) = app.downloads.get(&ep.id) {
                let pct = if *f >= 0.0 { format!("{:.0}%", f * 100.0) } else { "…".into() };
                if kit::icon_button_sized(ui, icons::X, &format!("Downloading {pct} — click to stop"), 16.0, true, None).clicked() {
                    app.act(Action::CancelDownload(ep.id.clone()));
                }
                ui.label(muted(ui, pct).size(12.0));
            } else if st.file.is_some() {
                ui.label(RichText::new(icons::CHECK_CIRCLE).size(18.0).color(p.accent)).on_hover_text("Downloaded");
            } else if kit::icon_button_sized(ui, icons::DOWNLOAD_SIMPLE, "Download", 18.0, true, None).clicked() {
                app.act(Action::Download(ep.id.clone()));
            }
        }
    });
    if row.clicked() {
        app.act(Action::Go(Page::Episode(ep.id.clone())));
    }
    if row.double_clicked() {
        app.act(Action::PlayEpisode(ep.id.clone()));
    }
}

fn episode_list(app: &FinchApp, ui: &mut Ui, items: &[(&Show, &Episode)], show_name: bool, subscribed: bool) {
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW_H, items.len(), |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (show, ep) in &items[range] {
            episode_row(app, ui, show, ep, show_name, subscribed);
        }
        ui.add_space(12.0);
    });
}

// ---- podcast pages -----------------------------------------------------------------------------

fn new_episodes(app: &FinchApp, ui: &mut Ui) {
    if app.lib.podcasts.is_empty() {
        no_subscriptions(app, ui);
        return;
    }
    let items = app.lib.new_episodes();
    if items.is_empty() {
        empty(ui, icons::CHECK_CIRCLE, "You're all caught up", "New episodes from your shows land here.");
        return;
    }
    episode_list(app, ui, &items, true, true);
}

fn no_subscriptions(app: &FinchApp, ui: &mut Ui) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.22);
        ui.label(RichText::new(icons::MICROPHONE).size(56.0).color(kit::palette(ui.ctx()).muted));
        ui.label(kit::display("No shows yet", 22.0));
        ui.label(muted(ui, "Find shows to follow in Discover, or add one by its feed address."));
        ui.add_space(8.0);
        if kit::suggested_button(ui, "Discover Shows").clicked() {
            app.act(Action::Go(Page::Discover));
        }
    });
}

fn tile(app: &FinchApp, ui: &mut Ui, show: &Show, side: f32) {
    let subscribed = app.lib.is_subscribed(&show.feed);
    ui.allocate_ui_with_layout(Vec2::new(side, side + 44.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(side);
        let r = art(app, ui, &show.image, side, 12, icons::MICROPHONE);
        // Quick subscribe from Discover: a round + over the corner, shown on hover.
        if !subscribed || app.subscribing.contains(&show.feed) {
            let hovered = ui.rect_contains_pointer(r.rect);
            if hovered || app.subscribing.contains(&show.feed) {
                let p = kit::palette(ui.ctx());
                let c = r.rect.right_top() + Vec2::new(-22.0, 22.0);
                let btn = egui::Rect::from_center_size(c, Vec2::splat(30.0));
                let resp = ui.interact(btn, ui.scope_id().with(("quick", &show.feed)), Sense::click());
                ui.painter().circle_filled(c, 15.0, if resp.hovered() { kit::mix(p.accent_bg, p.fg, 0.15) } else { p.accent_bg });
                let icon = if app.subscribing.contains(&show.feed) { icons::HOURGLASS } else { icons::PLUS };
                ui.painter().text(c, egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(16.0), p.accent_fg);
                if resp.on_hover_text("Subscribe").clicked() {
                    app.act(Action::Subscribe(show.clone()));
                }
            }
        } else if !show.episodes.is_empty() || subscribed {
            let p = kit::palette(ui.ctx());
            if ui.rect_contains_pointer(r.rect) && app.previews.contains_key(&show.feed) {
                ui.painter().text(r.rect.right_top() + Vec2::new(-20.0, 20.0), egui::Align2::CENTER_CENTER, icons::CHECK_CIRCLE, egui::FontId::proportional(22.0), p.accent);
            }
        }
        if r.clicked() {
            app.act(Action::Go(Page::Show(show.feed.clone())));
        }
        ui.add(egui::Label::new(RichText::new(&show.title).strong()).truncate());
        ui.add(egui::Label::new(muted(ui, &show.author).size(12.5)).truncate());
    });
}

fn tile_grid(app: &FinchApp, ui: &mut Ui, shows: &[&Show]) {
    let gap = 18.0;
    let avail = ui.available_width() - 8.0;
    let cols = ((avail + gap) / (170.0 + gap)).floor().max(1.0) as usize;
    let side = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    for chunk in shows.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for s in chunk {
                tile(app, ui, s, side);
            }
        });
        ui.add_space(14.0);
    }
}

fn subscriptions(app: &FinchApp, ui: &mut Ui) {
    if app.lib.podcasts.is_empty() {
        no_subscriptions(app, ui);
        return;
    }
    let shows = app.lib.shows();
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| tile_grid(app, ui, &shows));
}

fn up_next(app: &FinchApp, ui: &mut Ui) {
    let items: Vec<(&Show, &Episode)> = app.lib.queue.iter().filter_map(|id| app.lib.episode(id)).collect();
    if items.is_empty() {
        empty(ui, icons::LIST_NUMBERS, "Up Next is empty", "Add episodes from their ⋮ menu to line them up.");
        return;
    }
    let n = items.len();
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for (i, (show, ep)) in items.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(ui.available_width() - 110.0, ROW_H), Layout::left_to_right(Align::Center), |ui| {
                    episode_row(app, ui, show, ep, true, true);
                });
                if kit::icon_button_sized(ui, icons::ARROW_UP, "Move up", 16.0, i > 0, Some("already first")).clicked() {
                    app.act(Action::MoveQueue(ep.id.clone(), -1));
                }
                if kit::icon_button_sized(ui, icons::ARROW_DOWN, "Move down", 16.0, i + 1 < n, Some("already last")).clicked() {
                    app.act(Action::MoveQueue(ep.id.clone(), 1));
                }
                if kit::icon_button_sized(ui, icons::X, "Remove", 16.0, true, None).clicked() {
                    app.act(Action::Dequeue(ep.id.clone()));
                }
            });
        }
    });
}

fn downloads(app: &FinchApp, ui: &mut Ui) {
    let items = app.lib.downloaded(&|id| app.downloads.contains_key(id));
    if items.is_empty() {
        empty(ui, icons::DOWNLOAD_SIMPLE, "No downloads", "Downloaded episodes play without a connection.");
        return;
    }
    let size = app.lib.download_size();
    ui.label(muted(ui, format!("{} episodes · {:.1} GB", items.len(), size as f64 / 1e9)));
    episode_list(app, ui, &items, true, true);
}

fn discover(app: &FinchApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        let resp = {
            let mut st = app.ui.borrow_mut();
            ui.add(
                egui::TextEdit::singleline(&mut st.search)
                    .hint_text(format!("{}  Search shows, or paste a feed address", icons::MAGNIFYING_GLASS))
                    .desired_width(ui.available_width().min(560.0))
                    .margin(Margin::symmetric(12, 8)),
            )
        };
        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            app.act(Action::Search);
        }
        if resp.changed() && app.ui.borrow().search.trim().is_empty() {
            app.act(Action::Search);
        }
    });
    ui.add_space(12.0);
    let searching = !app.searched.is_empty();
    let (title, load, retry) = if searching {
        (format!("Results for “{}”", app.searched), &app.results, Action::Search)
    } else {
        ("Top Shows".to_string(), &app.chart, Action::LoadChart)
    };
    match load {
        Load::Idle => {}
        Load::Loading => spinner_page(ui, if searching { "Searching…" } else { "Loading the chart…" }),
        Load::Failed(e) => failed(app, ui, e, retry),
        Load::Ready(shows) if shows.is_empty() => {
            empty(ui, icons::MAGNIFYING_GLASS, "Nothing found", "Try other words.");
        }
        Load::Ready(shows) => {
            ui.label(kit::display(title, 19.0));
            ui.add_space(8.0);
            let refs: Vec<&Show> = shows.iter().collect();
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| tile_grid(app, ui, &refs));
        }
    }
}

fn show_page(app: &FinchApp, ui: &mut Ui, feed: &str) {
    let show: &Show = match app.lib.show(feed) {
        Some(s) => s,
        None => match app.previews.get(feed) {
            Some(Load::Ready(s)) => s,
            Some(Load::Failed(e)) => {
                failed(app, ui, e, Action::Go(Page::Show(feed.to_string())));
                return;
            }
            _ => {
                spinner_page(ui, "Loading the show…");
                return;
            }
        },
    };
    let subscribed = app.lib.is_subscribed(feed);
    let p = kit::palette(ui.ctx());
    let filter = app.settings.borrow().episode_filter.clone();
    let eps: Vec<(&Show, &Episode)> = show
        .episodes
        .iter()
        .filter(|e| match filter.as_str() {
            "unplayed" => !app.lib.st(&e.id).played,
            "downloaded" => app.lib.st(&e.id).file.is_some(),
            _ => true,
        })
        .map(|e| (show, e))
        .collect();

    egui::ScrollArea::vertical().auto_shrink(false).show_viewport(ui, |ui, viewport| {
        ui.horizontal_top(|ui| {
            art(app, ui, &show.image, 180.0, 14, icons::MICROPHONE);
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.label(kit::display(&show.title, 28.0));
                ui.label(RichText::new(&show.author).color(p.muted).size(15.0));
                ui.add_space(6.0);
                let id = ui.scope_id().with(("more-desc", feed));
                let open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
                let desc = if open || show.description.chars().count() < 420 {
                    show.description.clone()
                } else {
                    format!("{}…", show.description.chars().take(400).collect::<String>())
                };
                ui.label(desc);
                if show.description.chars().count() >= 420 && ui.link(if open { "Less" } else { "More" }).clicked() {
                    ui.data_mut(|d| d.insert_temp(id, !open));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if subscribed {
                        if ui.button("Unsubscribe").clicked() {
                            app.act(Action::Unsubscribe(feed.to_string()));
                        }
                    } else if app.subscribing.contains(feed) {
                        ui.spinner();
                    } else if kit::suggested_button(ui, &format!("{}  Subscribe", icons::PLUS)).clicked() {
                        app.act(Action::Subscribe(show.clone()));
                    }
                    if let Some((_, first)) = eps.first() {
                        if ui.button(format!("{}  Latest", icons::PLAY)).on_hover_text(&first.title).clicked() {
                            app.act(Action::PlayEpisode(first.id.clone()));
                        }
                    }
                    let more = kit::icon_button(ui, icons::DOTS_THREE, "More");
                    egui::Popup::menu(&more).show(|ui| {
                        if subscribed && ui.button(format!("{}  Mark All as Played", icons::CHECKS)).clicked() {
                            app.act(Action::MarkAllPlayed(feed.to_string()));
                            ui.close();
                        }
                        if !show.link.is_empty() && ui.button(format!("{}  Open Website", icons::GLOBE)).clicked() {
                            app.act(Action::OpenUrl(show.link.clone()));
                            ui.close();
                        }
                        if ui.button(format!("{}  Copy Feed Address", icons::COPY)).clicked() {
                            ui.ctx().copy_text(feed.to_string());
                            app.act(Action::Toast("Feed address copied".into()));
                            ui.close();
                        }
                    });
                });
            });
        });
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.label(kit::display(format!("{} episodes", eps.len()), 20.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut f = filter.clone();
                egui::ComboBox::from_id_salt("ep-filter")
                    .selected_text(match f.as_str() {
                        "unplayed" => "Unplayed",
                        "downloaded" => "Downloaded",
                        _ => "All episodes",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut f, "all".to_string(), "All episodes");
                        ui.selectable_value(&mut f, "unplayed".to_string(), "Unplayed");
                        ui.selectable_value(&mut f, "downloaded".to_string(), "Downloaded");
                    });
                if f != filter {
                    app.settings.borrow_mut().episode_filter = f;
                    app.act(Action::SettingsChanged);
                }
            });
        });
        ui.add_space(4.0);
        // Only build the rows that are on screen; some shows have a thousand episodes.
        ui.spacing_mut().item_spacing.y = 0.0;
        let top = ui.cursor().top() - ui.min_rect().top();
        let first = (((viewport.top() - top) / ROW_H).floor().max(0.0)) as usize;
        let last = ((((viewport.bottom() - top) / ROW_H).ceil()).max(0.0) as usize + 1).min(eps.len());
        ui.add_space(first as f32 * ROW_H);
        for (s, e) in eps.iter().take(last).skip(first) {
            episode_row(app, ui, s, e, false, subscribed);
        }
        ui.add_space(eps.len().saturating_sub(last) as f32 * ROW_H + 16.0);
    });
}

fn episode_page(app: &FinchApp, ui: &mut Ui, id: &str) {
    let Some((show, ep)) = app.lib.episode(id) else {
        empty(ui, icons::QUESTION, "Episode not found", "It may have left the feed.");
        return;
    };
    let p = kit::palette(ui.ctx());
    let st = app.lib.st(id);
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            art(app, ui, if ep.image.is_empty() { &show.image } else { &ep.image }, 140.0, 12, icons::MICROPHONE);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.label(kit::display(&ep.title, 24.0));
                if ui.link(RichText::new(&show.title).size(15.0)).clicked() {
                    app.act(Action::Go(Page::Show(show.feed.clone())));
                }
                ui.label(RichText::new([day(ep.date), length(ep.duration)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")).color(p.muted));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let current = app.playing == Some(Playing::Episode(id.to_string()));
                    let label = if current && app.player.is_playing() {
                        format!("{}  Pause", icons::PAUSE)
                    } else if st.pos.is_some() && !st.played {
                        format!("{}  Resume", icons::PLAY)
                    } else {
                        format!("{}  Play", icons::PLAY)
                    };
                    if kit::suggested_button(ui, &label).clicked() {
                        app.act(Action::PlayEpisode(id.to_string()));
                    }
                    if ep.is_video() && ui.button(format!("{}  Watch Video", icons::VIDEO_CAMERA)).on_hover_text("Opens in your video player or browser").clicked() {
                        app.act(Action::WatchVideo(id.to_string()));
                    }
                    if ui.button(format!("{}  Add to Up Next", icons::LIST_PLUS)).clicked() {
                        app.act(Action::Enqueue(id.to_string(), false));
                    }
                    let more = kit::icon_button(ui, icons::DOTS_THREE, "More");
                    egui::Popup::menu(&more).show(|ui| {
                        episode_menu(app, ui, ep, None);
                        if !ep.link.is_empty() && ui.button(format!("{}  Open Web Page", icons::GLOBE)).clicked() {
                            app.act(Action::OpenUrl(ep.link.clone()));
                            ui.close();
                        }
                    });
                });
            });
        });
        ui.add_space(16.0);
        ui.add(egui::Label::new(if ep.notes.is_empty() { muted(ui, "This episode has no notes.") } else { RichText::new(&ep.notes) }).selectable(true));
        ui.add_space(20.0);
    });
}

// ---- radio -------------------------------------------------------------------------------------

fn station_row(app: &FinchApp, ui: &mut Ui, st: &Station) {
    let p = kit::palette(ui.ctx());
    let current = matches!(&app.playing, Some(Playing::Station(s)) if s.key() == st.key());
    let playing_now = current && app.player.is_playing();
    let (rect, row) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::click());
    if row.hovered() || current {
        ui.painter().rect_filled(rect, CornerRadius::same(10), if current { kit::mix(p.view_bg, p.accent_bg, 0.12) } else { p.hover });
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(10.0, 6.0))).layout(Layout::left_to_right(Align::Center)));
    let ui = &mut child;
    art(app, ui, &st.favicon, 44.0, 8, icons::RADIO);
    ui.add_space(4.0);
    let w = (ui.available_width() - 90.0).max(80.0);
    ui.allocate_ui_with_layout(Vec2::new(w, 46.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(w);
        ui.add(egui::Label::new(RichText::new(&st.name).strong()).truncate());
        let mut bits: Vec<String> = Vec::new();
        if !st.tags.is_empty() {
            bits.push(st.tags.iter().take(3).cloned().collect::<Vec<_>>().join(", "));
        }
        if !st.country.is_empty() {
            bits.push(st.country.clone());
        }
        if !st.codec.is_empty() {
            bits.push(if st.bitrate > 0 { format!("{} {} kbps", st.codec, st.bitrate) } else { st.codec.clone() });
        }
        ui.add(egui::Label::new(muted(ui, bits.join(" · ")).size(13.0)).truncate());
    });
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let fav = app.lib.is_favorite(st);
        let r = kit::icon_button_sized(ui, if fav { icons::STAR_FOUR } else { icons::STAR }, if fav { "Remove from Favorites" } else { "Add to Favorites" }, 18.0, true, None);
        if fav {
            ui.painter().text(r.rect.center(), egui::Align2::CENTER_CENTER, icons::STAR, egui::FontId::proportional(18.0), p.accent);
        }
        if r.clicked() {
            app.act(Action::ToggleFavorite(st.clone()));
        }
        if kit::icon_button_sized(ui, if playing_now { icons::PAUSE } else { icons::PLAY }, if playing_now { "Pause" } else { "Play" }, 18.0, true, None).clicked() {
            app.act(Action::PlayStation(st.clone()));
        }
    });
    if row.clicked() {
        app.act(Action::PlayStation(st.clone()));
    }
}

fn station_list(app: &FinchApp, ui: &mut Ui, list: &[Station], title: &str, body: &str) {
    if list.is_empty() {
        empty(ui, icons::RADIO, title, body);
        return;
    }
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 62.0, list.len(), |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for st in &list[range] {
            station_row(app, ui, st);
        }
    });
}

fn radio(app: &FinchApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        let resp = {
            let mut st = app.ui.borrow_mut();
            ui.add(
                egui::TextEdit::singleline(&mut st.radio_text)
                    .hint_text(format!("{}  Search stations", icons::MAGNIFYING_GLASS))
                    .desired_width(ui.available_width().min(420.0))
                    .margin(Margin::symmetric(12, 8)),
            )
        };
        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            app.act(Action::RadioSearch);
        }
        // Country picker.
        let current = app.radio_query.countrycode.clone();
        let label = match &app.countries {
            Load::Ready(list) => list.iter().find(|(c, _)| *c == current).map(|(_, n)| n.clone()).unwrap_or_else(|| "Every country".into()),
            _ => "Every country".into(),
        };
        egui::ComboBox::from_id_salt("country").selected_text(label).height(380.0).show_ui(ui, |ui| {
            let mut pick = current.clone();
            ui.selectable_value(&mut pick, String::new(), "Every country");
            if let Load::Ready(list) = &app.countries {
                for (code, name) in list {
                    ui.selectable_value(&mut pick, code.clone(), name);
                }
            }
            if pick != current {
                app.act(Action::RadioCountry(pick));
            }
        });
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for g in finch_core::directory::GENRES {
            let on = app.radio_query.tag == *g;
            if ui.add(egui::Button::new(*g).selected(on).corner_radius(CornerRadius::same(14))).clicked() {
                app.act(Action::RadioTag(if on { String::new() } else { g.to_string() }));
            }
        }
    });
    ui.add_space(10.0);
    match &app.stations {
        Load::Idle | Load::Loading => spinner_page(ui, "Finding stations…"),
        Load::Failed(e) => failed(app, ui, e, Action::RadioSearch),
        Load::Ready(list) => station_list(app, ui, list, "No stations found", "Try another word, genre or country."),
    }
}

// ---- the player bar ----------------------------------------------------------------------------

fn seek_bar(app: &FinchApp, ui: &mut Ui, rect: egui::Rect, pos: f64, dur: f64, seekable: bool) {
    let p = kit::palette(ui.ctx());
    let scrub = app.ui.borrow().scrub;
    let shown = scrub.unwrap_or(pos);
    let font = egui::FontId::monospace(12.0);
    let time_w = 58.0;
    let cy = rect.center().y;
    ui.painter().text(egui::pos2(rect.left() + time_w - 8.0, cy), egui::Align2::RIGHT_CENTER, clock(shown), font.clone(), p.muted);
    ui.painter().text(
        egui::pos2(rect.right() - time_w + 8.0, cy),
        egui::Align2::LEFT_CENTER,
        if dur > 0.0 { clock(dur) } else { "--:--".into() },
        font,
        p.muted,
    );
    let hit = egui::Rect::from_min_max(egui::pos2(rect.left() + time_w, rect.top()), egui::pos2(rect.right() - time_w, rect.bottom()));
    let resp = ui.interact(hit, egui::Id::unique("seek-bar"), if seekable { Sense::click_and_drag() } else { Sense::hover() });
    let active = seekable && (resp.hovered() || scrub.is_some());
    let track = egui::Rect::from_center_size(hit.center(), Vec2::new(hit.width(), if active { 6.0 } else { 4.0 }));
    ui.painter().rect_filled(track, CornerRadius::same(3), p.line);
    let frac = if dur > 0.0 { (shown / dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let mut done = track;
    done.set_width(track.width() * frac);
    ui.painter().rect_filled(done, CornerRadius::same(3), p.accent_bg);
    if active {
        ui.painter().circle_filled(egui::pos2(track.left() + track.width() * frac, track.center().y), 6.5, p.accent_bg);
    }
    if seekable && dur > 0.0 {
        if resp.is_pointer_button_down_on() || resp.dragged() {
            if let Some(ptr) = resp.interact_pointer_pos() {
                let f = ((ptr.x - track.left()) / track.width()).clamp(0.0, 1.0) as f64;
                app.ui.borrow_mut().scrub = Some(f * dur);
            }
        }
        if resp.drag_stopped() || resp.clicked() {
            if let Some(s) = app.ui.borrow_mut().scrub.take() {
                app.act(Action::Seek(s));
            }
        }
        if let Some(h) = resp.hover_pos() {
            if scrub.is_none() {
                let f = ((h.x - track.left()) / track.width()).clamp(0.0, 1.0) as f64;
                resp.on_hover_text_at_pointer(clock(f * dur));
            }
        }
    }
}

/// Lays a child Ui into a fixed rect.
fn zone<R>(ui: &mut Ui, rect: egui::Rect, layout: Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect).layout(layout), add).inner
}

fn player_bar(app: &FinchApp, ui: &mut Ui) {
    let p = kit::palette(ui.ctx());
    let st = app.player.status();
    let (title, subtitle, image, live, ep_id) = match &app.playing {
        Some(Playing::Episode(id)) => match app.lib.episode(id) {
            Some((s, e)) => (e.title.clone(), s.title.clone(), if e.image.is_empty() { s.image.clone() } else { e.image.clone() }, false, Some(id.clone())),
            None => ("Episode".into(), String::new(), String::new(), false, None),
        },
        Some(Playing::Station(s)) => (s.name.clone(), st.now_playing.clone().unwrap_or_else(|| s.tags.join(", ")), s.favicon.clone(), true, None),
        Some(Playing::Track(path)) => match app.music.track_by_path(path) {
            Some(t) => (t.title.clone(), format!("{} · {}", t.artist, t.album), t.cover.clone(), false, None),
            None => (path.rsplit(['/', '\\']).next().unwrap_or("").to_string(), String::new(), String::new(), false, None),
        },
        None => return,
    };
    let song = matches!(app.playing, Some(Playing::Track(_)));
    let dur = match &ep_id {
        Some(id) => app.duration_of(id, st.duration),
        None if song => {
            if st.duration > 0.0 { st.duration } else if let Some(Playing::Track(p)) = &app.playing { app.music.track_by_path(p).map(|t| t.duration).unwrap_or(0.0) } else { 0.0 }
        }
        None => 0.0,
    };
    let full = ui.max_rect();
    let side = (full.width() * 0.27).clamp(220.0, 330.0);
    let left = egui::Rect::from_min_size(full.min, Vec2::new(side, full.height()));
    let right = egui::Rect::from_min_max(egui::pos2(full.right() - side, full.top()), full.max);
    let mid_w = (full.width() - 2.0 * side - 24.0).clamp(220.0, 640.0);
    let mid = egui::Rect::from_center_size(full.center(), Vec2::new(mid_w, full.height()));

    // Left: what's playing.
    zone(ui, left, Layout::left_to_right(Align::Center), |ui| {
        let r = art(app, ui, &image, 56.0, 8, if live { icons::RADIO } else if song { icons::MUSIC_NOTE } else { icons::MICROPHONE });
        if r.clicked() {
            if let Some(id) = &ep_id {
                app.act(Action::Go(Page::Episode(id.clone())));
            }
        }
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width() - 8.0);
            ui.add_space(8.0);
            ui.add(egui::Label::new(RichText::new(&title).strong()).truncate());
            let sub = match &st.state {
                State::Loading => "Opening…".to_string(),
                State::Error(e) => e.clone(),
                _ if st.buffering => "Buffering…".into(),
                _ => subtitle.clone(),
            };
            ui.add(egui::Label::new(RichText::new(sub).size(13.0).color(p.muted)).truncate());
        });
    });

    // Middle: transport row, seek bar under it.
    let (back, fwd) = {
        let s = app.settings.borrow();
        (s.skip_back, s.skip_forward)
    };
    let playing = app.player.is_playing();
    let controls_h = 42.0;
    let top = if live { mid.center().y - controls_h / 2.0 } else { mid.top() + 2.0 };
    let controls = egui::Rect::from_center_size(egui::pos2(mid.center().x, top + controls_h / 2.0), Vec2::new(160.0, controls_h));
    zone(ui, controls, Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if live {
            ui.add_space(26.0);
            if kit::accent_button(ui, if playing { icons::PAUSE } else { icons::PLAY }, if playing { "Pause (Space)" } else { "Play (Space)" }, 40.0).clicked() {
                app.act(Action::Toggle);
            }
            if kit::icon_button(ui, icons::STOP, "Stop").clicked() {
                app.act(Action::Stop);
            }
        } else if song {
            let first = app.track_at == 0;
            if kit::icon_button(ui, icons::SKIP_BACK, if first { "Back to the start" } else { "Previous song" }).clicked() {
                app.act(Action::Previous);
            }
            if kit::accent_button(ui, if playing { icons::PAUSE } else { icons::PLAY }, if playing { "Pause (Space)" } else { "Play (Space)" }, 40.0).clicked() {
                app.act(Action::Toggle);
            }
            let last = app.track_at + 1 >= app.tracks.len();
            if kit::icon_button_sized(ui, icons::SKIP_FORWARD, "Next song", 18.0, !last, Some("this is the last song")).clicked() {
                app.act(Action::Next);
            }
        } else {
            if kit::icon_button(ui, icons::ARROW_COUNTER_CLOCKWISE, &format!("Back {back} s (←)")).clicked() {
                app.act(Action::SkipBy(-(back as f64)));
            }
            if kit::accent_button(ui, if playing { icons::PAUSE } else { icons::PLAY }, if playing { "Pause (Space)" } else { "Play (Space)" }, 40.0).clicked() {
                app.act(Action::Toggle);
            }
            if kit::icon_button(ui, icons::ARROW_CLOCKWISE, &format!("Forward {fwd} s (→)")).clicked() {
                app.act(Action::SkipBy(fwd as f64));
            }
        }
    });
    if !live {
        let bar = egui::Rect::from_min_max(egui::pos2(mid.left(), controls.bottom() + 4.0), egui::pos2(mid.right(), controls.bottom() + 22.0));
        seek_bar(app, ui, bar, st.position, dur, st.seekable || dur > 0.0);
    }

    // Right: speed, volume, Up Next.
    zone(ui, right, Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if song {
            if kit::icon_button(ui, icons::VINYL_RECORD, "Go to the album").clicked() {
                if let Some(Playing::Track(p)) = &app.playing {
                    if let Some(t) = app.music.track_by_path(p) {
                        app.act(Action::Go(Page::Album(t.album_key())));
                    }
                }
            }
        } else if kit::icon_button(ui, icons::LIST_NUMBERS, "Up Next").clicked() {
            app.act(Action::Go(Page::UpNext));
        }
        ui.add_space(6.0);
        volume(app, ui);
        if !live && !song {
            ui.add_space(6.0);
            let speed = app.player.speed();
            let text = format!("{}×", format!("{speed:.2}").trim_end_matches('0').trim_end_matches('.'));
            let r = ui
                .add(egui::Button::new(RichText::new(text).size(13.5).strong()).min_size(Vec2::new(48.0, 28.0)).corner_radius(CornerRadius::same(14)))
                .on_hover_text("Playback speed");
            egui::Popup::menu(&r).show(|ui| {
                for s in [0.75f32, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5] {
                    if ui.add(egui::Button::new(format!("{s}×")).selected((s - speed).abs() < 0.01)).clicked() {
                        app.act(Action::SetSpeed(s));
                        ui.close();
                    }
                }
            });
        }
    });
}

fn volume(app: &FinchApp, ui: &mut Ui) {
    let p = kit::palette(ui.ctx());
    let (vol, muted_now) = {
        let s = app.settings.borrow();
        (s.volume, s.muted)
    };
    let v = if muted_now { 0.0 } else { vol };
    // Laid out right to left: percentage, slider, speaker icon.
    // The percentage is shown on any change, kept while held, faded 0.9 s after.
    let shown = app.ui.borrow().volume_shown;
    let alpha = shown.map(|t| 1.0 - ((t.elapsed().as_secs_f32() - 0.9) / 0.3).clamp(0.0, 1.0)).unwrap_or(0.0);
    let (pct_rect, _) = ui.allocate_exact_size(Vec2::new(34.0, 20.0), Sense::hover());
    if alpha > 0.0 {
        ui.painter().text(pct_rect.left_center(), egui::Align2::LEFT_CENTER, format!("{:.0}%", v * 100.0), egui::FontId::proportional(12.5), p.muted.gamma_multiply(alpha));
        ui.ctx().request_repaint();
    }
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(96.0, 24.0), Sense::click_and_drag());
    let track = egui::Rect::from_center_size(rect.center(), Vec2::new(rect.width() - 10.0, 4.0));
    ui.painter().rect_filled(track, CornerRadius::same(2), p.line);
    let mut done = track;
    done.set_width(track.width() * v);
    ui.painter().rect_filled(done, CornerRadius::same(2), p.accent_bg);
    let knob = egui::pos2(track.left() + track.width() * v, track.center().y);
    ui.painter().circle_filled(knob, if resp.hovered() || resp.dragged() { 7.0 } else { 5.5 }, p.accent_bg);
    if let Some(ptr) = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on() || resp.dragged()) {
        let nv = ((ptr.x - track.left()) / track.width()).clamp(0.0, 1.0);
        if (nv - v).abs() > 0.001 {
            app.act(Action::SetVolume(nv));
        }
        app.ui.borrow_mut().volume_shown = Some(Instant::now());
    }
    if resp.drag_stopped() || resp.clicked() {
        app.act(Action::SettingsChanged);
    }
    let resp = resp.on_hover_text("Volume");
    if resp.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            app.act(Action::SetVolume((v + scroll / 400.0).clamp(0.0, 1.0)));
            app.ui.borrow_mut().volume_shown = Some(Instant::now());
        }
    }
    let icon = if muted_now || vol == 0.0 { icons::SPEAKER_SIMPLE_X } else if vol < 0.5 { icons::SPEAKER_SIMPLE_LOW } else { icons::SPEAKER_SIMPLE_HIGH };
    if kit::icon_button(ui, icon, if muted_now { "Unmute" } else { "Mute" }).clicked() {
        app.act(Action::ToggleMute);
        app.ui.borrow_mut().volume_shown = Some(Instant::now());
    }
}

// ---- toast and dialogs ---------------------------------------------------------------------------

fn toast(app: &FinchApp, ui: &mut Ui) {
    let Some(t) = &app.toast else { return };
    let p = kit::palette(ui.ctx());
    let screen = ui.ctx().content_rect();
    let bottom = if app.playing.is_some() { 96.0 } else { 24.0 };
    egui::Area::new(egui::Id::unique("toast"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(SIDEBAR_W / 2.0, -bottom))
        .constrain_to(screen)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(if p.dark { kit::mix(p.popover_bg, p.fg, 0.08) } else { kit::mix(p.fg, p.window_bg, 0.1) })
                .corner_radius(CornerRadius::same(20))
                .inner_margin(Margin::symmetric(18, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let fg = if p.dark { p.fg } else { p.window_bg };
                        ui.label(RichText::new(&t.text).strong().color(fg));
                        if t.undo.is_some() && ui.add(egui::Button::new(RichText::new("Undo").strong().color(fg)).frame(false)).clicked() {
                            app.act(Action::Undo);
                        }
                    });
                });
        });
}

fn dialogs(app: &FinchApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();

    let mut open = app.ui.borrow().show_add_feed;
    if open {
        egui::Window::new("Add a Podcast").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).open(&mut open).show(&ctx, |ui| {
            ui.label("Paste the address of the show's feed (RSS).");
            let r = ui.add(egui::TextEdit::singleline(&mut app.ui.borrow_mut().add_feed).hint_text("https://…").desired_width(380.0));
            r.request_focus();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let go = kit::suggested_button(ui, "Subscribe").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                if go {
                    let url = std::mem::take(&mut app.ui.borrow_mut().add_feed);
                    if !url.trim().is_empty() {
                        app.act(Action::Go(Page::Show(url.trim().to_string())));
                    }
                    app.ui.borrow_mut().show_add_feed = false;
                }
            });
        });
        if !open {
            app.ui.borrow_mut().show_add_feed = false;
        }
    }

    let mut open = app.ui.borrow().show_policies;
    if open {
        egui::Window::new("Policies").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).open(&mut open).show(&ctx, |ui| {
            let mut tab = app.ui.borrow().policies_tab;
            if let Some(url) = crate::policies::show(ui, &mut tab) {
                app.act(Action::OpenUrl(url));
            }
            app.ui.borrow_mut().policies_tab = tab;
        });
        if !open {
            app.ui.borrow_mut().show_policies = false;
        }
    }

    let mut open = app.ui.borrow().show_prefs;
    if open {
        egui::Window::new("Preferences").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).open(&mut open).show(&ctx, |ui| {
            let mut s = app.settings.borrow_mut();
            let before = s.clone();
            ui.label(kit::display("Playback", 17.0));
            egui::Grid::new("prefs-play").num_columns(2).spacing(Vec2::new(16.0, 8.0)).show(ui, |ui| {
                ui.label("Skip back");
                ui.add(egui::DragValue::new(&mut s.skip_back).range(5..=120).suffix(" s"));
                ui.end_row();
                ui.label("Skip forward");
                ui.add(egui::DragValue::new(&mut s.skip_forward).range(5..=180).suffix(" s"));
                ui.end_row();
                ui.label("Keep playing Up Next");
                ui.checkbox(&mut s.continuous, "");
                ui.end_row();
            });
            ui.add_space(8.0);
            ui.label(kit::display("Podcasts", 17.0));
            egui::Grid::new("prefs-pod").num_columns(2).spacing(Vec2::new(16.0, 8.0)).show(ui, |ui| {
                ui.label("Check for new episodes");
                egui::ComboBox::from_id_salt("refresh").selected_text(match s.refresh_hours {
                    0 => "Only when asked".to_string(),
                    1 => "Every hour".to_string(),
                    h => format!("Every {h} hours"),
                }).show_ui(ui, |ui| {
                    for (h, t) in [(0, "Only when asked"), (1, "Every hour"), (3, "Every 3 hours"), (6, "Every 6 hours"), (12, "Every 12 hours"), (24, "Every day")] {
                        ui.selectable_value(&mut s.refresh_hours, h, t);
                    }
                });
                ui.end_row();
                ui.label("Download new episodes");
                ui.add(egui::DragValue::new(&mut s.auto_download).range(0..=5).custom_formatter(|v, _| if v == 0.0 { "Off".into() } else { format!("{v:.0} per show") }));
                ui.end_row();
                ui.label("Delete downloads once played");
                ui.checkbox(&mut s.delete_played, "");
                ui.end_row();
                ui.label("Download folder");
                ui.add(egui::TextEdit::singleline(&mut s.download_dir).hint_text(app.paths.data.join("episodes").to_string_lossy()).desired_width(260.0));
                ui.end_row();
            });
            ui.add_space(8.0);
            ui.label(kit::display("Music", 17.0));
            let folders: Vec<String> = s.music_folders().iter().map(|p| p.to_string_lossy().to_string()).collect();
            if folders.is_empty() {
                ui.label(muted(ui, "No music folders."));
            }
            for (i, f) in folders.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icons::FOLDER).color(kit::palette(ui.ctx()).muted));
                    ui.add(egui::Label::new(f.as_str()).truncate());
                    if kit::icon_button_sized(ui, icons::X, "Stop using this folder", 14.0, true, None).clicked() {
                        app.act(Action::RemoveMusicFolder(i));
                    }
                });
            }
            if ui.button(format!("{}  Add a Folder…", icons::FOLDER_PLUS)).clicked() {
                app.act(Action::AddMusicFolder);
            }
            ui.add_space(8.0);
            ui.label(kit::display("Discover", 17.0));
            egui::Grid::new("prefs-disc").num_columns(2).spacing(Vec2::new(16.0, 8.0)).show(ui, |ui| {
                ui.label("Chart country (two letters)");
                ui.add(egui::TextEdit::singleline(&mut s.country).char_limit(2).desired_width(40.0));
                ui.end_row();
            });
            let changed = s.skip_back != before.skip_back
                || s.skip_forward != before.skip_forward
                || s.continuous != before.continuous
                || s.refresh_hours != before.refresh_hours
                || s.auto_download != before.auto_download
                || s.delete_played != before.delete_played
                || s.download_dir != before.download_dir
                || s.country != before.country;
            drop(s);
            if changed {
                app.act(Action::SettingsChanged);
            }
        });
        if !open {
            app.ui.borrow_mut().show_prefs = false;
        }
    }
}

