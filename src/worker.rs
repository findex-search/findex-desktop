//! Searches run on a background thread so typing never waits on the network. Only the newest
//! request counts: older ones still queued are skipped.

use std::sync::mpsc;
use std::time::Instant;

use crate::api::{Api, Page, Sort, Unauthorized};

pub struct Request {
    pub generation: u64,
    pub query: String,
    pub sort: Sort,
    pub desc: bool,
    pub offset: u64,
    pub count: u64,
}

pub struct Response {
    pub generation: u64,
    /// More rows for the same search (offset > 0).
    pub append: bool,
    pub page: Result<Page, String>,
    pub unauthorized: bool,
    pub millis: u128,
}

/// Starts the worker; `repaint` wakes the UI after each answer.
pub fn start(
    api: Api,
    repaint: impl Fn() + Send + 'static,
) -> (mpsc::Sender<Request>, mpsc::Receiver<Response>) {
    let (tx, rx) = mpsc::channel::<Request>();
    let (out_tx, out_rx) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(mut req) = rx.recv() {
            // Skip to the newest request.
            while let Ok(newer) = rx.try_recv() {
                req = newer;
            }
            let started = Instant::now();
            let result = api.search(&req.query, req.sort, req.desc, req.offset, req.count);
            let unauthorized = result
                .as_ref()
                .err()
                .is_some_and(anyhow::Error::is::<Unauthorized>);
            let resp = Response {
                generation: req.generation,
                append: req.offset > 0,
                page: result.map_err(|e| format!("{e:#}")),
                unauthorized,
                millis: started.elapsed().as_millis(),
            };
            if out_tx.send(resp).is_err() {
                return;
            }
            repaint();
        }
    });
    (tx, out_rx)
}
