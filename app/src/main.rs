//! Finch: podcasts and internet radio, for Linux, Windows and Mac.

#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod app;
mod art;
mod media;
mod music_views;
mod policies;
mod views;

struct Shell(app::FinchApp, Option<Shots>);

/// Test mode: `FINCH_SHOT=<dir>` visits the pages in `FINCH_SHOT_PAGES` (comma-separated page
/// keys, or `show:<feed>` / `play:<n>` for the n-th new episode / `radio-play`), saves a
/// screenshot of each, then quits.
struct Shots {
    dir: std::path::PathBuf,
    steps: Vec<String>,
    at: usize,
    since: std::time::Instant,
    waiting: bool,
    slot: std::sync::Arc<std::sync::Mutex<Option<std::sync::Arc<egui::ColorImage>>>>,
}

impl Shots {
    fn from_env() -> Option<Self> {
        let dir = std::env::var_os("FINCH_SHOT")?;
        let steps = std::env::var("FINCH_SHOT_PAGES").unwrap_or_else(|_| "new,subscriptions,discover,radio".into());
        Some(Self { dir: dir.into(), steps: steps.split(',').map(String::from).collect(), at: 0, since: std::time::Instant::now(), waiting: false, slot: Default::default() })
    }

    fn tick(&mut self, ctx: &egui::Context, app: &mut app::FinchApp) {
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        let shot = self.slot.lock().unwrap().take();
        if let Some(img) = shot {
            let name = self.steps[self.at].replace([':', '/', '.'], "_");
            let path = self.dir.join(format!("{:02}-{}.png", self.at, &name[..name.len().min(40)]));
            let raw: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
            let _ = image::save_buffer(&path, &raw, img.width() as u32, img.height() as u32, image::ColorType::Rgba8);
            self.at += 1;
            self.waiting = false;
            self.since = std::time::Instant::now();
            if self.at >= self.steps.len() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        }
        if self.at >= self.steps.len() || self.waiting {
            return;
        }
        let step = self.steps[self.at].clone();
        let el = self.since.elapsed().as_secs_f32();
        if el < 0.3 {
            return;
        }
        if el < 0.6 {
            app.shot_step(&step);
            self.since -= std::time::Duration::from_millis(400);
            return;
        }
        if el > 7.0 {
            let slot = self.slot.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                *slot.lock().unwrap() = Some(img);
            })));
            self.waiting = true;
        }
    }
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.0.frame_start(&ctx);
        views::window(&self.0, ui);
        self.0.theme_overlays(&ctx);
        self.0.frame_end();
        if let Some(s) = &mut self.1 {
            s.tick(&ctx, &mut self.0);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.0.on_exit();
    }
}

fn main() -> eframe::Result {
    let settings = finch_core::Settings::load(&finch_core::Paths::get().config);
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/finch-256.png")).ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Finch")
        .with_app_id("io.github.webhookstudios.Finch")
        .with_inner_size([settings.width.max(760.0), settings.height.max(520.0)])
        .with_min_inner_size([760.0, 520.0]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, persist_window: true, ..Default::default() };
    eframe::run_native("Finch", options, Box::new(|cc| Ok(Box::new(Shell(app::FinchApp::new(cc), Shots::from_env())))))
}
