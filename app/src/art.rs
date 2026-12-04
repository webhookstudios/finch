//! Cover art and station logos. Pictures are fetched on worker threads, shrunk (podcast covers
//! are often 3000 px), kept on disk in the cache folder, and handed to egui as textures.
//! The most recently asked-for picture is fetched first, so scrolling feels quick.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

use egui::{ColorImage, TextureHandle, TextureOptions};

const SIDE: u32 = 320;

enum Slot {
    Waiting,
    Ready(TextureHandle),
    Failed,
}

type Queue = Arc<(Mutex<Vec<String>>, Condvar)>;

pub struct Art {
    slots: RefCell<HashMap<String, Slot>>,
    queue: Queue,
    rx: Receiver<(String, Option<ColorImage>)>,
}

fn cache_file(dir: &std::path::Path, url: &str) -> PathBuf {
    let mut h = sha1_smol::Sha1::new();
    h.update(url.as_bytes());
    dir.join(format!("{}.png", &h.digest().to_string()[..24]))
}

fn load(url: &str, dir: &std::path::Path) -> Option<ColorImage> {
    let file = cache_file(dir, url);
    let img = match image::open(&file) {
        Ok(i) => i,
        Err(_) => {
            let bytes = if url.starts_with("http://") || url.starts_with("https://") {
                finch_core::net::fetch_with(url, Some(std::time::Duration::from_secs(20))).ok()?
            } else {
                std::fs::read(url).ok()?
            };
            let img = image::load_from_memory(&bytes).ok()?;
            let img = if img.width() > SIDE || img.height() > SIDE { img.thumbnail(SIDE, SIDE) } else { img };
            let _ = std::fs::create_dir_all(dir);
            let _ = img.save(&file);
            img
        }
    };
    let rgba = img.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba))
}

impl Art {
    pub fn new(ctx: egui::Context, cache_dir: PathBuf) -> Self {
        let queue: Queue = Arc::new((Mutex::new(Vec::new()), Condvar::new()));
        let (tx, rx): (Sender<(String, Option<ColorImage>)>, _) = channel();
        let dir = cache_dir.join("art");
        for _ in 0..4 {
            let (q, tx, ctx, dir) = (queue.clone(), tx.clone(), ctx.clone(), dir.clone());
            std::thread::spawn(move || loop {
                let url = {
                    let (lock, cv) = &*q;
                    let mut list = lock.lock().unwrap();
                    while list.is_empty() {
                        list = cv.wait(list).unwrap();
                    }
                    list.pop().unwrap()
                };
                let img = load(&url, &dir);
                if tx.send((url, img)).is_err() {
                    return;
                }
                ctx.request_repaint();
            });
        }
        Self { slots: RefCell::new(HashMap::new()), queue, rx }
    }

    /// Moves finished pictures into textures. Call once per frame.
    pub fn poll(&self, ctx: &egui::Context) {
        let mut slots = self.slots.borrow_mut();
        while let Ok((url, img)) = self.rx.try_recv() {
            let slot = match img {
                Some(img) => Slot::Ready(ctx.load_texture(&url, img, TextureOptions::LINEAR)),
                None => Slot::Failed,
            };
            slots.insert(url, slot);
        }
    }

    pub fn get(&self, url: &str) -> Option<TextureHandle> {
        if url.is_empty() {
            return None;
        }
        let mut slots = self.slots.borrow_mut();
        match slots.get(url) {
            Some(Slot::Ready(t)) => Some(t.clone()),
            Some(Slot::Waiting) => {
                // Still wanted: move it to the front of the line.
                let (lock, _) = &*self.queue;
                let mut list = lock.lock().unwrap();
                if let Some(i) = list.iter().position(|u| u == url) {
                    let u = list.remove(i);
                    list.push(u);
                }
                None
            }
            Some(Slot::Failed) => None,
            None => {
                slots.insert(url.to_string(), Slot::Waiting);
                let (lock, cv) = &*self.queue;
                lock.lock().unwrap().push(url.to_string());
                cv.notify_one();
                None
            }
        }
    }
}
