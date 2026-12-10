//! A logged-in search: the Query and its parts, sorting, paging ("Load all"), columns, and the
//! status bar. Searches run on the worker thread; answers come back through [`Session::receive`].

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use slint::{Model as _, ModelRc, VecModel};

use crate::api::{Api, Counts, Sort};
use crate::columns::{self, Col};
use crate::config::Config;
use crate::hits::{self, Hits};
use crate::sidebar::Side;
use crate::thumbs::{Done, Thumbs};
use crate::worker::{Request, Response};
use crate::{Column, ColumnChoice, MainWindow, format};

/// Rows per request; more load while scrolling.
const PAGE: u64 = 500;
/// Page size while "Load all" fetches the rest (the Server's largest).
const ALL_PAGE: u64 = 1000;
/// Load the next page when the view gets this close to the end.
const AHEAD: usize = 100;
/// Pause after the last keystroke before searching.
pub const TYPING: Duration = Duration::from_millis(80);
/// How long a status message replaces the selection info.
pub const MESSAGE: Duration = Duration::from_secs(5);

/// What is on its way from the Server.
#[derive(Default)]
struct Paging {
    /// A new search is running.
    searching: bool,
    /// The next page is loading.
    more: bool,
    /// "Load all" is fetching the rest, a large page at a time.
    all: bool,
}

pub struct Session {
    pub api: Api,
    tx: Option<mpsc::Sender<Request>>,
    /// The typed Query.
    pub query: String,
    /// The sidebar Filter's Query fragment ("" for Everything).
    pub filter: String,
    /// The sidebar Location's Query fragment ("" for all).
    pub location: String,
    sort: Sort,
    desc: bool,
    generation: u64,
    paging: Paging,
    total: u64,
    matched: Counts,
    indexed: Counts,
    millis: u128,
    error: String,
    /// The latest status message, shown while `message_until` lasts.
    pub message: String,
    pub showing_message: bool,
    pub hits: Rc<Hits>,
    pub cols: Vec<Col>,
    pub widths: BTreeMap<String, f32>,
    columns: Rc<VecModel<Column>>,
    pub grid: bool,
    thumbs: Option<Thumbs>,
    /// First and last Result on screen.
    visible: (usize, usize),
    pub side: Side,
    pub typing: slint::Timer,
    pub message_timer: slint::Timer,
}

impl Session {
    /// A session for `config`'s Server; `worker` delivers search answers. Without a worker
    /// (screenshots) nothing is sent anywhere.
    pub fn new(
        api: Api,
        config: &Config,
        worker: Option<mpsc::Sender<Request>>,
        thumbs: Option<Thumbs>,
    ) -> Self {
        let cols = if config.columns.is_empty() {
            columns::from_keys(&columns::DEFAULT.map(String::from))
        } else {
            columns::from_keys(&config.columns)
        };
        Self {
            api,
            tx: worker,
            query: String::new(),
            filter: String::new(),
            location: String::new(),
            sort: Sort::Name,
            desc: false,
            generation: 0,
            paging: Paging::default(),
            total: 0,
            matched: Counts::default(),
            indexed: Counts::default(),
            millis: 0,
            error: String::new(),
            message: String::new(),
            showing_message: false,
            hits: Rc::new(Hits::default()),
            cols,
            widths: config.widths.clone(),
            columns: Rc::new(VecModel::default()),
            grid: false,
            thumbs,
            visible: (0, 0),
            side: Side::default(),
            typing: slint::Timer::default(),
            message_timer: slint::Timer::default(),
        }
    }

    /// Hands the models to the window.
    pub fn attach(&self, ui: &MainWindow) {
        ui.set_rows(ModelRc::from(Rc::clone(&self.hits)));
        ui.set_columns(ModelRc::from(Rc::clone(&self.columns)));
        ui.set_selected(-1);
        ui.set_grid(self.grid);
        ui.set_query(self.query.as_str().into());
        self.show_columns(ui);
        self.show_sort(ui);
        self.show_status(ui);
    }

    pub fn full_query(&self) -> String {
        format!("{} {} {}", self.filter, self.location, self.query.trim())
            .trim()
            .to_owned()
    }

    pub fn search_now(&mut self, ui: &MainWindow) {
        self.typing.stop();
        if let Some(t) = &mut self.thumbs {
            t.clear_queue();
        }
        self.generation += 1;
        self.paging.more = false;
        self.paging.all = false;
        self.paging.searching = true;
        self.send(0, PAGE);
        ui.set_searching(true);
        self.show_status(ui);
    }

    fn send(&self, offset: u64, count: u64) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Request {
                generation: self.generation,
                query: self.full_query(),
                sort: self.sort,
                desc: self.desc,
                offset,
                count,
            });
        }
    }

    fn load_more(&mut self, ui: &MainWindow) {
        let have = self.hits.len() as u64;
        if self.paging.more || have >= self.total {
            return;
        }
        self.paging.more = true;
        self.send(have, if self.paging.all { ALL_PAGE } else { PAGE });
        self.show_status(ui);
    }

    pub fn load_all(&mut self, ui: &MainWindow) {
        self.paging.all = true;
        self.load_more(ui);
        self.show_status(ui);
    }

    /// Takes a worker answer; returns true when the token was refused.
    pub fn receive(&mut self, ui: &MainWindow, r: Response) -> bool {
        if r.generation != self.generation {
            return false; // an older search
        }
        if r.unauthorized {
            return true;
        }
        self.paging.searching = false;
        ui.set_searching(false);
        match r.page {
            Ok(page) => {
                self.total = page.total;
                self.matched = page.matched;
                self.indexed = page.indexed;
                self.millis = r.millis;
                self.error.clear();
                if r.append {
                    let empty = page.results.is_empty();
                    self.hits.extend(page.results);
                    self.paging.more = false;
                    if self.paging.all && !empty && (self.hits.len() as u64) < self.total {
                        self.load_more(ui);
                    } else {
                        self.paging.all = false;
                    }
                } else {
                    self.hits.replace(page.results);
                    ui.set_selected(-1);
                    ui.invoke_results_to_top();
                    self.visible = (0, 0);
                }
            }
            Err(e) => {
                self.paging.more = false;
                self.paging.all = false;
                if !r.append {
                    self.hits.clear();
                    self.total = 0;
                    self.matched = Counts::default();
                }
                self.error = e;
            }
        }
        self.show_status(ui);
        self.want_thumbs();
        false
    }

    /// The views report the Results on screen: fetch thumbnails, load ahead.
    pub fn on_visible(&mut self, ui: &MainWindow, first: i32, last: i32) {
        let first = usize::try_from(first).unwrap_or(0);
        let last = usize::try_from(last).unwrap_or(0);
        self.visible = (first, last.max(first));
        self.want_thumbs();
        if self.hits.len() > 0 && last + AHEAD >= self.hits.len() {
            self.load_more(ui);
        }
    }

    fn want_thumbs(&mut self) {
        if !self.grid {
            return;
        }
        let Some(t) = &mut self.thumbs else { return };
        let on_screen = self.hits.range(self.visible.0, self.visible.1 + 8);
        let hits = Rc::clone(&self.hits);
        t.request(&on_screen, |k| hits.has_image(k));
    }

    pub fn thumb(&mut self, done: Done) {
        if let Some(t) = &mut self.thumbs {
            t.finished(&done);
        }
        if let Some(px) = done.pixels {
            let near = (self.visible.0, self.visible.1 + 64);
            self.hits
                .set_image(&done.key, slint::Image::from_rgba8(px), near);
        }
    }

    pub fn set_grid(&mut self, ui: &MainWindow, grid: bool) {
        self.grid = grid;
        ui.set_grid(grid);
        self.want_thumbs();
    }

    pub fn sort_by(&mut self, ui: &MainWindow, key: i32) {
        let Some(sort) = col_of(key).and_then(Col::sort) else {
            return;
        };
        if self.sort == sort {
            self.desc = !self.desc;
        } else {
            self.sort = sort;
            // Largest and newest first are what people look for.
            self.desc = sort != Sort::Name;
        }
        self.show_sort(ui);
        self.search_now(ui);
    }

    fn show_sort(&self, ui: &MainWindow) {
        let key = columns::ALL
            .iter()
            .position(|c| c.sort() == Some(self.sort))
            .and_then(|i| i32::try_from(i).ok())
            .unwrap_or(0);
        ui.set_sort_key(key);
        ui.set_sort_desc(self.desc);
    }

    /// Shows or hides a column; true when the set changed (to be saved).
    pub fn toggle_column(&mut self, ui: &MainWindow, key: i32) -> bool {
        let Some(col) = col_of(key) else { return false };
        if col == Col::Name {
            return false;
        }
        if self.cols.contains(&col) {
            self.cols.retain(|c| *c != col);
        } else {
            self.cols.push(col);
            self.cols = columns::ALL
                .iter()
                .copied()
                .filter(|c| self.cols.contains(c))
                .collect();
        }
        self.show_columns(ui);
        true
    }

    /// A header edge was dragged. Only that column's row changes, so the drag keeps going.
    pub fn resize_column(&mut self, ui: &MainWindow, index: i32, width: f32) {
        let Some(i) = usize::try_from(index).ok() else {
            return;
        };
        let Some(col) = self.cols.get(i).copied() else {
            return;
        };
        let width = width.clamp(48.0, 2000.0).round();
        self.widths.insert(col.key().to_owned(), width);
        if let Some(mut c) = self.columns.row_data(i) {
            c.width = width;
            self.columns.set_row_data(i, c);
        }
        ui.set_columns_width(self.columns_width());
    }

    fn width_of(&self, col: Col) -> f32 {
        self.widths
            .get(col.key())
            .copied()
            .unwrap_or_else(|| col.width())
    }

    fn columns_width(&self) -> f32 {
        self.cols.iter().map(|c| self.width_of(*c)).sum()
    }

    fn show_columns(&self, ui: &MainWindow) {
        let cols: Vec<Column> = self
            .cols
            .iter()
            .map(|c| Column {
                key: key_of(*c),
                label: c.label().into(),
                width: self.width_of(*c),
                sortable: c.sort().is_some(),
                right: c.right_aligned(),
            })
            .collect();
        self.columns.set_vec(cols);
        ui.set_columns_width(self.columns_width());
        let choices: Vec<ColumnChoice> = columns::ALL
            .iter()
            .map(|c| ColumnChoice {
                key: key_of(*c),
                label: c.label().into(),
                shown: self.cols.contains(c),
                fixed: *c == Col::Name,
            })
            .collect();
        ui.set_choices(ModelRc::new(VecModel::from(choices)));
    }

    /// The status bar: counts or the error, the selection or a message, time, size, "Load all".
    pub fn show_status(&self, ui: &MainWindow) {
        ui.set_status_counts(
            format::counts(self.matched, self.indexed.items, &self.full_query()).into(),
        );
        ui.set_status_error(self.error.as_str().into());
        ui.set_status_time(if self.millis > 0 && self.error.is_empty() {
            format!("{} ms", self.millis).into()
        } else {
            "".into()
        });
        ui.set_status_size(format!("Size: {}", format::size_u64(self.matched.size)).into());
        let have = self.hits.len() as u64;
        let left = self.total.saturating_sub(have);
        ui.set_load_all_busy(self.paging.all);
        ui.set_load_all_text(if left == 0 || !self.error.is_empty() {
            "".into()
        } else if self.paging.all {
            format!("Loading… {}", format::thousands(have)).into()
        } else {
            format!("Load all ({} more)", format::thousands(left)).into()
        });
        self.show_middle(ui);
    }

    /// The selection's details, or the latest message while it is fresh.
    pub fn show_middle(&self, ui: &MainWindow) {
        let selected = usize::try_from(ui.get_selected())
            .ok()
            .and_then(|i| self.hits.get(i));
        let text = match selected {
            Some(h) if !self.showing_message => hits::describe(&h),
            _ => self.message.as_str().into(),
        };
        ui.set_status_middle(text);
    }

    /// Back to a fresh search: no query, Filter or Location.
    pub fn home(&mut self, ui: &MainWindow) {
        self.query.clear();
        self.filter.clear();
        self.location.clear();
        ui.set_query("".into());
        ui.invoke_focus_search();
        self.search_now(ui);
    }
}

/// A column's number in the UI.
fn key_of(c: Col) -> i32 {
    columns::ALL
        .iter()
        .position(|x| *x == c)
        .and_then(|i| i32::try_from(i).ok())
        .unwrap_or(0)
}

fn col_of(key: i32) -> Option<Col> {
    usize::try_from(key)
        .ok()
        .and_then(|i| columns::ALL.get(i).copied())
}
