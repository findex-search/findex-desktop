//! Thumbnails for the grid view: fetched from the Server by a few worker threads and decoded off
//! the UI thread; the UI turns the pixels into images (kept in [`crate::hits::Hits`]).

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use slint::{Rgba8Pixel, SharedPixelBuffer};

use crate::api::{Api, Hit, Thumb};

/// Long-side size asked from the Server.
pub const SIZE: u32 = 256;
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

/// Decoded pixels, ready to become a `slint::Image` on the UI thread.
pub type Pixels = SharedPixelBuffer<Rgba8Pixel>;

/// A finished fetch: the Entry's id, its pixels (if any), and whether to ask again later.
pub struct Done {
    pub key: Vec<i64>,
    pub pixels: Option<Pixels>,
    pub later: bool,
}

enum Slot {
    Loading,
    None,
    Later(Instant),
}

pub struct Thumbs {
    slots: HashMap<Vec<i64>, Slot>,
    /// Requests for the workers (newest first is what's on screen).
    queue: Arc<Mutex<VecDeque<Hit>>>,
    wake: mpsc::Sender<()>,
}

impl Thumbs {
    /// Starts the workers; `deliver` hands each finished fetch to the UI.
    pub fn new(api: &Api, deliver: impl Fn(Done) + Send + Sync + 'static) -> Self {
        let queue: Arc<Mutex<VecDeque<Hit>>> = Arc::new(Mutex::new(VecDeque::new()));
        let (wake_tx, wake_rx) = mpsc::channel::<()>();
        let wake_rx = Arc::new(Mutex::new(wake_rx));
        let deliver = Arc::new(deliver);
        for _ in 0..WORKERS {
            let (api, queue, wake_rx, deliver) = (
                api.clone(),
                Arc::clone(&queue),
                Arc::clone(&wake_rx),
                Arc::clone(&deliver),
            );
            std::thread::spawn(move || {
                loop {
                    let next = queue.lock().ok().and_then(|mut q| q.pop_front());
                    let Some(hit) = next else {
                        // Sleep until new work arrives; ends when the UI drops its sender.
                        let got = wake_rx.lock().map(|rx| rx.recv());
                        if !matches!(got, Ok(Ok(()))) {
                            return;
                        }
                        continue;
                    };
                    let (pixels, later) = match api.thumbnail(&hit, SIZE) {
                        Ok(Thumb::Image(bytes)) => (decode(&bytes), false),
                        Ok(Thumb::None) => (None, false),
                        Ok(Thumb::Later) | Err(_) => (None, true),
                    };
                    deliver(Done {
                        key: hit.id.clone(),
                        pixels,
                        later,
                    });
                }
            });
        }
        Self {
            slots: HashMap::new(),
            queue,
            wake: wake_tx,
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

    /// Records a finished fetch that brought no image.
    pub fn finished(&mut self, done: &Done) {
        if done.pixels.is_some() {
            self.slots.remove(&done.key);
        } else if done.later {
            self.slots
                .insert(done.key.clone(), Slot::Later(Instant::now()));
        } else {
            self.slots.insert(done.key.clone(), Slot::None);
        }
    }

    /// Asks for thumbnails of the Results on screen that don't have one yet.
    pub fn request(&mut self, hits: &[Hit], has_image: impl Fn(&[i64]) -> bool) {
        let mut asked = false;
        // Reversed, so the first tile on screen ends up first in the queue.
        for hit in hits.iter().rev() {
            if !has_thumbnail(hit) || hit.id.len() != 3 || has_image(&hit.id) {
                continue;
            }
            match self.slots.get(&hit.id) {
                Some(Slot::Loading | Slot::None) => continue,
                Some(Slot::Later(at)) if at.elapsed() < RETRY => continue,
                _ => {}
            }
            self.slots.insert(hit.id.clone(), Slot::Loading);
            if let Ok(mut q) = self.queue.lock() {
                q.push_front(hit.clone());
            }
            asked = true;
        }
        if asked {
            for _ in 0..WORKERS {
                let _ = self.wake.send(());
            }
        }
    }
}

fn decode(bytes: &[u8]) -> Option<Pixels> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some(SharedPixelBuffer::clone_from_slice(
        img.as_raw(),
        img.width(),
        img.height(),
    ))
}
