//! The music pages: Albums, an album, Artists, an artist, and Songs.

use egui::{Align, CornerRadius, Layout, RichText, Sense, Ui, Vec2};
use finch_core::music::{Album, Track};
use sedge_kit::{self as kit, icons};

use crate::app::{Action, FinchApp, Page, Playing};
use crate::views::{art, clock, empty, muted, spinner_page};

const ROW_H: f32 = 48.0;

fn no_music(app: &FinchApp, ui: &mut Ui) {
    if app.scanning {
        spinner_page(ui, "Looking for music…");
        return;
    }
    let folders = app.settings.borrow().music_folders();
    let where_ = match folders.len() {
        0 => "No music folder is set.".to_string(),
        1 => format!("Nothing playable was found in {}.", folders[0].display()),
        n => format!("Nothing playable was found in your {n} music folders."),
    };
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.2);
        ui.label(RichText::new(icons::VINYL_RECORD).size(56.0).color(kit::palette(ui.ctx()).muted));
        ui.label(kit::display("No music yet", 22.0));
        ui.label(muted(ui, where_));
        ui.label(muted(ui, "Finch plays MP3, AAC/M4A, FLAC, Ogg Vorbis and WAV files."));
        ui.add_space(8.0);
        if kit::suggested_button(ui, &format!("{}  Choose a Music Folder…", icons::FOLDER_PLUS)).clicked() {
            app.act(Action::AddMusicFolder);
        }
    });
}

fn album_tile(app: &FinchApp, ui: &mut Ui, a: &Album, side: f32) {
    ui.allocate_ui_with_layout(Vec2::new(side, side + 44.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(side);
        let r = art(app, ui, &a.cover, side, 10, icons::VINYL_RECORD);
        // A play button over the cover on hover.
        if ui.rect_contains_pointer(r.rect) {
            let p = kit::palette(ui.ctx());
            let c = r.rect.right_bottom() + Vec2::new(-26.0, -26.0);
            let resp = ui.interact(egui::Rect::from_center_size(c, Vec2::splat(36.0)), ui.scope_id().with(("play-album", &a.key)), Sense::click());
            ui.painter().circle_filled(c, 18.0, if resp.hovered() { kit::mix(p.accent_bg, p.fg, 0.15) } else { p.accent_bg });
            ui.painter().text(c, egui::Align2::CENTER_CENTER, icons::PLAY, egui::FontId::proportional(17.0), p.accent_fg);
            if resp.on_hover_text("Play the album").clicked() {
                app.act(Action::PlayTracks(paths(app, &a.tracks), 0, false));
                return;
            }
        }
        if r.clicked() {
            app.act(Action::Go(Page::Album(a.key.clone())));
        }
        ui.add(egui::Label::new(RichText::new(&a.title).strong()).truncate());
        ui.add(egui::Label::new(muted(ui, if a.year > 0 { format!("{} · {}", a.artist, a.year) } else { a.artist.clone() }).size(12.5)).truncate());
    });
}

fn album_grid(app: &FinchApp, ui: &mut Ui, albums: &[&Album]) {
    let gap = 18.0;
    let avail = ui.available_width() - 8.0;
    let cols = ((avail + gap) / (160.0 + gap)).floor().max(1.0) as usize;
    let side = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    let rows: Vec<&[&Album]> = albums.chunks(cols).collect();
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, side + 58.0, rows.len(), |ui, range| {
        for row in &rows[range] {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for a in *row {
                    album_tile(app, ui, a, side);
                }
            });
            ui.add_space(14.0);
        }
    });
}

fn paths(app: &FinchApp, ids: &[usize]) -> Vec<String> {
    ids.iter().filter_map(|&i| app.music.tracks.get(i)).map(|t| t.path.clone()).collect()
}

pub fn albums(app: &FinchApp, ui: &mut Ui) {
    if app.music.tracks.is_empty() {
        no_music(app, ui);
        return;
    }
    let list: Vec<&Album> = app.music.albums.iter().collect();
    album_grid(app, ui, &list);
}

pub fn artist(app: &FinchApp, ui: &mut Ui, name: &str) {
    let list: Vec<&Album> = app.music.albums.iter().filter(|a| a.artist.eq_ignore_ascii_case(name)).collect();
    ui.horizontal(|ui| {
        ui.label(kit::display(name, 26.0));
        let ids: Vec<usize> = list.iter().flat_map(|a| a.tracks.iter().copied()).collect();
        ui.add_space(12.0);
        if kit::suggested_button(ui, &format!("{}  Play", icons::PLAY)).clicked() {
            app.act(Action::PlayTracks(paths(app, &ids), 0, false));
        }
        if ui.button(format!("{}  Shuffle", icons::SHUFFLE)).clicked() {
            app.act(Action::PlayTracks(paths(app, &ids), 0, true));
        }
    });
    ui.add_space(10.0);
    if list.is_empty() {
        empty(ui, icons::MICROPHONE_STAGE, "No albums", "This artist's music may have moved.");
        return;
    }
    album_grid(app, ui, &list);
}

pub fn artists(app: &FinchApp, ui: &mut Ui) {
    if app.music.tracks.is_empty() {
        no_music(app, ui);
        return;
    }
    let p = kit::palette(ui.ctx());
    let list = app.music.artists();
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW_H, list.len(), |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (name, n) in &list[range] {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(rect, CornerRadius::same(10), p.hover);
            }
            let initial: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
            let c = rect.left_center() + Vec2::new(28.0, 0.0);
            ui.painter().circle_filled(c, 17.0, kit::mix(p.view_bg, p.accent_bg, 0.35));
            ui.painter().text(c, egui::Align2::CENTER_CENTER, initial, egui::FontId::new(16.0, kit::display_family()), p.fg);
            ui.painter().text(rect.left_center() + Vec2::new(58.0, 0.0), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(15.0), p.fg);
            let count = if *n == 1 { "1 album".to_string() } else { format!("{n} albums") };
            ui.painter().text(rect.right_center() - Vec2::new(14.0, 0.0), egui::Align2::RIGHT_CENTER, count, egui::FontId::proportional(13.0), p.muted);
            if resp.clicked() {
                app.act(Action::Go(Page::Artist(name.clone())));
            }
        }
    });
}

fn track_row(app: &FinchApp, ui: &mut Ui, t: &Track, number: Option<u32>, show_album: bool, play: impl FnOnce() -> Action) {
    let p = kit::palette(ui.ctx());
    let current = app.playing == Some(Playing::Track(t.path.clone()));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::click());
    if resp.hovered() || current {
        ui.painter().rect_filled(rect, CornerRadius::same(10), if current { kit::mix(p.view_bg, p.accent_bg, 0.12) } else { p.hover });
    }
    let mut x = rect.left() + 14.0;
    let cy = rect.center().y;
    if let Some(n) = number {
        let lead = if current && app.player.is_playing() {
            icons::SPEAKER_SIMPLE_HIGH.to_string()
        } else if resp.hovered() {
            icons::PLAY.to_string()
        } else if n > 0 {
            n.to_string()
        } else {
            "·".into()
        };
        ui.painter().text(egui::pos2(x + 12.0, cy), egui::Align2::CENTER_CENTER, lead, egui::FontId::proportional(14.0), if current { p.accent } else { p.muted });
        x += 36.0;
    } else {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(egui::pos2(x - 4.0, cy - 18.0), Vec2::splat(36.0))));
        art(app, &mut child, &t.cover, 36.0, 6, icons::MUSIC_NOTE);
        x += 44.0;
    }
    let right = rect.right() - 16.0;
    let dur = clock(t.duration);
    ui.painter().text(egui::pos2(right, cy), egui::Align2::RIGHT_CENTER, dur, egui::FontId::proportional(13.0), p.muted);
    let text_w = (right - 60.0 - x).max(40.0);
    let title_font = egui::FontId::proportional(14.5);
    let sub = if show_album { format!("{} · {}", t.artist, t.album) } else { t.artist.clone() };
    let fit = |s: &str, font: egui::FontId, color| {
        let mut job = egui::text::LayoutJob::simple_singleline(s.to_string(), font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(text_w);
        ui.ctx().fonts_mut(|f| f.layout_job(job))
    };
    let g1 = fit(&t.title, title_font, if current { p.accent } else { p.fg });
    let g2 = fit(&sub, egui::FontId::proportional(12.5), p.muted);
    ui.painter().galley(egui::pos2(x, cy - 17.0), g1, p.fg);
    ui.painter().galley(egui::pos2(x, cy + 2.0), g2, p.muted);
    if resp.clicked() {
        app.act(play());
    }
}

pub fn album(app: &FinchApp, ui: &mut Ui, key: &str) {
    let Some(a) = app.music.album(key) else {
        empty(ui, icons::VINYL_RECORD, "Album not found", "Its files may have moved.");
        return;
    };
    let p = kit::palette(ui.ctx());
    let total: f64 = a.tracks.iter().filter_map(|&i| app.music.tracks.get(i)).map(|t| t.duration).sum();
    let all = paths(app, &a.tracks);
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            art(app, ui, &a.cover, 180.0, 14, icons::VINYL_RECORD);
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.add_space(8.0);
                ui.label(kit::display(&a.title, 28.0));
                if ui.link(RichText::new(&a.artist).size(16.0)).clicked() {
                    app.act(Action::Go(Page::Artist(a.artist.clone())));
                }
                let mut bits = Vec::new();
                if a.year > 0 {
                    bits.push(a.year.to_string());
                }
                bits.push(if a.tracks.len() == 1 { "1 song".into() } else { format!("{} songs", a.tracks.len()) });
                bits.push(format!("{} min", (total / 60.0).round() as i64));
                ui.label(RichText::new(bits.join(" · ")).color(p.muted));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if kit::suggested_button(ui, &format!("{}  Play", icons::PLAY)).clicked() {
                        app.act(Action::PlayTracks(all.clone(), 0, false));
                    }
                    if ui.button(format!("{}  Shuffle", icons::SHUFFLE)).clicked() {
                        app.act(Action::PlayTracks(all.clone(), 0, true));
                    }
                });
            });
        });
        ui.add_space(16.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        let multi_disc = a.tracks.iter().filter_map(|&i| app.music.tracks.get(i)).any(|t| t.disc > 1);
        let mut last_disc = 0;
        for (n, &i) in a.tracks.iter().enumerate() {
            let Some(t) = app.music.tracks.get(i) else { continue };
            if multi_disc && t.disc != last_disc {
                last_disc = t.disc;
                ui.add_space(8.0);
                ui.label(RichText::new(format!("Disc {}", t.disc.max(1))).strong().color(p.muted));
                ui.add_space(4.0);
            }
            let list = &all;
            track_row(app, ui, t, Some(if t.track > 0 { t.track } else { n as u32 + 1 }), false, move || Action::PlayTracks(list.clone(), n, false));
        }
        ui.add_space(16.0);
    });
}

pub fn songs(app: &FinchApp, ui: &mut Ui) {
    if app.music.tracks.is_empty() {
        no_music(app, ui);
        return;
    }
    let id = egui::Id::unique("song-filter");
    let mut filter: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    ui.add(
        egui::TextEdit::singleline(&mut filter)
            .hint_text(format!("{}  Filter songs, artists or albums", icons::MAGNIFYING_GLASS))
            .desired_width(ui.available_width().min(420.0))
            .margin(egui::Margin::symmetric(12, 8)),
    );
    ui.data_mut(|d| d.insert_temp(id, filter.clone()));
    ui.add_space(8.0);
    let f = filter.trim().to_lowercase();
    let mut list: Vec<&Track> = app
        .music
        .tracks
        .iter()
        .filter(|t| f.is_empty() || t.title.to_lowercase().contains(&f) || t.artist.to_lowercase().contains(&f) || t.album.to_lowercase().contains(&f))
        .collect();
    list.sort_by_cached_key(|t| t.title.to_lowercase());
    if list.is_empty() {
        empty(ui, icons::MAGNIFYING_GLASS, "No songs match", "Try other words.");
        return;
    }
    let all: Vec<String> = list.iter().map(|t| t.path.clone()).collect();
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW_H, list.len(), |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for n in range {
            let paths = &all;
            track_row(app, ui, list[n], None, true, move || Action::PlayTracks(paths.clone(), n, false));
        }
    });
}
