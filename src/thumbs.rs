//! Thumbnails for the grid view: fetched from the Server by a few worker threads, decoded off the
//! UI thread, uploaded as textures, and kept in a bounded cache (oldest dropped first).

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::api::{Api, Hit, Thumb};

/// Long-side size asked from the Server.
pub const SIZE: u32 = 256;
/// Textures kept; about 256 KB each at 256 px.
const CAP: usize = 600;
/// Parallel fetches (the Agent rate-limits per minute; a few at once fill a screen quickly).
const WORKERS: usize = 4;
/// A "not now" answer is retried after this.
const RETRY: Duration = Duration::from_secs(20);

/// Extensions the Agents make thumbnails for (images).
const IMAGES: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "ico", "jfif",
];

#[must_use]
pub fn has_thumbnail(h: &Hit) -> bool {
    !h.folder && IMAGES.contains(&crate::columns::extension(&h.name).as_str())
}

enum Slot {
    Loading,
    Ready(egui::TextureHandle),
    None,
    Later(Instant),
}

type Key = Vec<i64>;

pub struct Thumbs {
    slots: HashMap<Key, Slot>,
    order: VecDeque<Key>,
    /// Requests for the workers (newest first is what's on screen).
    queue: Arc<Mutex<VecDeque<Hit>>>,
    wake: mpsc::Sender<()>,
    done: mpsc::Receiver<(Key, Option<egui::ColorImage>, bool)>,
}

impl Thumbs {
    pub fn new(api: &Api, ctx: &egui::Context) -> Self {
        let queue: Arc<Mutex<VecDeque<Hit>>> = Arc::new(Mutex::new(VecDeque::new()));
        let (wake_tx, wake_rx) = mpsc::channel::<()>();
        let wake_rx = Arc::new(Mutex::new(wake_rx));
        let (done_tx, done) = mpsc::channel();
        for _ in 0..WORKERS {
            let (api, queue, wake_rx, done_tx, ctx) = (
                api.clone(),
                Arc::clone(&queue),
                Arc::clone(&wake_rx),
                done_tx.clone(),
                ctx.clone(),
            );
            std::thread::spawn(move || {
                loop {
                    let next = queue.lock().ok().and_then(|mut q| q.pop_front());
                    let Some(hit) = next else {
                        // Sleep until new work arrives.
                        let got = wake_rx.lock().map(|rx| rx.recv());
                        if !matches!(got, Ok(Ok(()))) {
                            return;
                        }
                        continue;
                    };
                    let (image, later) = match api.thumbnail(&hit, SIZE) {
                        Ok(Thumb::Image(bytes)) => (decode(&bytes), false),
                        Ok(Thumb::None) => (None, false),
                        Ok(Thumb::Later) | Err(_) => (None, true),
                    };
                    if done_tx.send((hit.id.clone(), image, later)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        Self {
            slots: HashMap::new(),
            order: VecDeque::new(),
            queue,
            wake: wake_tx,
            done,
        }
    }

    /// Forgets queued requests (a new search replaced the results), and their `Loading` slots so
    /// the same files are asked for again when they show up in the new results.
    pub fn clear_queue(&mut self) {
        if let Ok(mut q) = self.queue.lock() {
            for hit in q.drain(..) {
                if matches!(self.slots.get(&hit.id), Some(Slot::Loading)) {
                    self.slots.remove(&hit.id);
                }
            }
        }
    }

    /// Takes finished fetches and turns them into textures.
    pub fn receive(&mut self, ctx: &egui::Context) {
        while let Ok((key, image, later)) = self.done.try_recv() {
            let slot = match image {
                Some(img) => Slot::Ready(ctx.load_texture(
                    format!("thumb-{key:?}"),
                    img,
                    egui::TextureOptions::LINEAR,
                )),
                None if later => Slot::Later(Instant::now()),
                None => Slot::None,
            };
            self.slots.insert(key.clone(), slot);
            self.order.push_back(key);
            while self.order.len() > CAP {
                if let Some(old) = self.order.pop_front() {
                    self.slots.remove(&old);
                }
            }
        }
    }

    /// The texture for `hit`, asking for it if needed; `None` while loading or without one.
    pub fn get(&mut self, hit: &Hit) -> Option<egui::TextureHandle> {
        if !has_thumbnail(hit) || hit.id.len() != 3 {
            return None;
        }
        match self.slots.get(&hit.id) {
            Some(Slot::Ready(t)) => return Some(t.clone()),
            Some(Slot::Loading | Slot::None) => return None,
            Some(Slot::Later(at)) if at.elapsed() < RETRY => return None,
            _ => {}
        }
        self.slots.insert(hit.id.clone(), Slot::Loading);
        if let Ok(mut q) = self.queue.lock() {
            // On-screen tiles first.
            q.push_front(hit.clone());
        }
        let _ = self.wake.send(());
        None
    }
}

fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}
