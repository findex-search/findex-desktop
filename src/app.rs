//! The search window: one query box, a virtualized results table, a status bar. Only the rows
//! on screen are laid out, so hundreds of thousands of Results scroll smoothly.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, Key, RichText};
use egui_extras::{Column, TableBuilder};

use crate::api::{Api, Counts, Hit, Sort};
use crate::columns::{self, Col};
use crate::config::Config;
use crate::format;
use crate::locations::Locations;
use crate::prefs::Prefs;
use crate::sources::SourcesWindow;
use crate::thumbs::Thumbs;
use crate::worker::{self, Request, Response};

/// Rows per request; more load while scrolling.
const PAGE: u64 = 500;
/// Page size while "Load all" fetches the rest (the Server's largest).
const ALL_PAGE: u64 = 1000;
/// Pause after the last keystroke before searching.
const TYPING: Duration = Duration::from_millis(80);

/// A new API Token, or why the login failed.
type LoginResult = Result<String, String>;

enum Screen {
    Login {
        server: String,
        user: String,
        password: String,
        busy: bool,
        error: String,
    },
    Search(Box<Search>),
}

pub(crate) struct Search {
    pub(crate) api: Api,
    tx: mpsc::Sender<Request>,
    rx: mpsc::Receiver<Response>,
    pub(crate) query: String,
    /// The sidebar Filter's Query fragment ("" for Everything).
    pub(crate) filter: String,
    sort: Sort,
    desc: bool,
    generation: u64,
    /// Search once typing has paused (deadline).
    pending: Option<Instant>,
    loading_more: bool,
    /// "Load all" is fetching the rest, a large page at a time.
    loading_all: bool,
    /// A Result picked for "Download" in a menu, handled after drawing.
    download: Option<usize>,
    hits: Vec<Hit>,
    total: u64,
    matched: Counts,
    indexed: Counts,
    millis: u128,
    selected: Option<usize>,
    error: String,
    message: String,
    cols: Vec<Col>,
    view: View,
    sources: SourcesWindow,
    thumbs: Thumbs,
    pub(crate) locations: Locations,
    pub(crate) prefs: Prefs,
}

/// Window state that isn't search data.
#[derive(Default)]
struct View {
    /// Put the cursor into the query box on the next frame.
    focus_query: bool,
    /// The search syntax window is open.
    show_help: bool,
    /// Thumbnail grid instead of the details table.
    grid: bool,
}

pub struct App {
    config_path: std::path::PathBuf,
    config: Config,
    screen: Screen,
    /// Messages from open/download threads.
    notes: (mpsc::Sender<String>, mpsc::Receiver<String>),
    /// Login answers from the token thread.
    login: (mpsc::Sender<LoginResult>, mpsc::Receiver<LoginResult>),
}

impl App {
    #[must_use]
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config_path: std::path::PathBuf,
        config: Config,
    ) -> Self {
        cc.egui_ctx.set_theme(egui::ThemePreference::System);
        let mut app = Self {
            config_path,
            screen: Screen::Login {
                server: config.server.clone(),
                user: String::new(),
                password: String::new(),
                busy: false,
                error: String::new(),
            },
            config,
            notes: mpsc::channel(),
            login: mpsc::channel(),
        };
        if !app.config.token.is_empty() && !app.config.server.is_empty() {
            app.screen = Screen::Search(Box::new(Search::new(&cc.egui_ctx, &app.config)));
        }
        app
    }

    fn logged_out(&mut self, why: &str) {
        self.config.token.clear();
        let _ = self.config.save(&self.config_path);
        self.screen = Screen::Login {
            server: self.config.server.clone(),
            user: String::new(),
            password: String::new(),
            busy: false,
            error: why.to_owned(),
        };
    }
}

impl Search {
    fn new(ctx: &egui::Context, config: &Config) -> Self {
        let cols = if config.columns.is_empty() {
            columns::from_keys(&columns::DEFAULT.map(String::from))
        } else {
            columns::from_keys(&config.columns)
        };
        let api = Api::new(&config.server, &config.token);
        let repaint = ctx.clone();
        let (tx, rx) = worker::start(api.clone(), move || repaint.request_repaint());
        let thumbs = Thumbs::new(&api, ctx);
        let locations = Locations::new(&api, ctx);
        let prefs = Prefs::new(&api, ctx);
        let mut s = Self {
            api,
            tx,
            rx,
            query: String::new(),
            filter: String::new(),
            sort: Sort::Name,
            desc: false,
            generation: 0,
            pending: None,
            loading_more: false,
            loading_all: false,
            download: None,
            hits: Vec::new(),
            total: 0,
            matched: Counts::default(),
            indexed: Counts::default(),
            millis: 0,
            selected: None,
            error: String::new(),
            message: String::new(),
            cols,
            view: View {
                focus_query: true,
                show_help: false,
                grid: false,
            },
            sources: SourcesWindow::new(),
            thumbs,
            locations,
            prefs,
        };
        s.search_now();
        s
    }

    fn full_query(&self) -> String {
        format!(
            "{} {} {}",
            self.filter,
            self.locations.active,
            self.query.trim()
        )
        .trim()
        .to_owned()
    }

    pub(crate) fn search_now(&mut self) {
        self.thumbs.clear_queue();
        self.generation += 1;
        self.pending = None;
        self.loading_more = false;
        self.loading_all = false;
        let _ = self.tx.send(Request {
            generation: self.generation,
            query: self.full_query(),
            sort: self.sort,
            desc: self.desc,
            offset: 0,
            count: PAGE,
        });
    }

    fn load_more(&mut self) {
        if self.loading_more || (self.hits.len() as u64) >= self.total {
            return;
        }
        self.loading_more = true;
        let _ = self.tx.send(Request {
            generation: self.generation,
            query: self.full_query(),
            sort: self.sort,
            desc: self.desc,
            offset: self.hits.len() as u64,
            // "Load all" asks for the Server's largest page.
            count: if self.loading_all { ALL_PAGE } else { PAGE },
        });
    }

    /// Takes worker answers; returns true when the token was refused.
    fn receive(&mut self) -> bool {
        while let Ok(r) = self.rx.try_recv() {
            if r.generation != self.generation {
                continue; // an older search
            }
            if r.unauthorized {
                return true;
            }
            match r.page {
                Ok(page) => {
                    if r.append {
                        let empty = page.results.is_empty();
                        self.hits.extend(page.results);
                        self.loading_more = false;
                        self.total = page.total;
                        if self.loading_all && !empty && (self.hits.len() as u64) < self.total {
                            self.load_more();
                        } else {
                            self.loading_all = false;
                        }
                    } else {
                        self.hits = page.results;
                        self.selected = None;
                    }
                    self.total = page.total;
                    self.matched = page.matched;
                    self.indexed = page.indexed;
                    self.millis = r.millis;
                    self.error.clear();
                }
                Err(e) => {
                    self.loading_more = false;
                    if !r.append {
                        self.hits.clear();
                        self.total = 0;
                    }
                    self.error = e;
                }
            }
        }
        false
    }

    fn sort_by(&mut self, sort: Sort) {
        if self.sort == sort {
            self.desc = !self.desc;
        } else {
            self.sort = sort;
            // Largest and newest first are what people look for.
            self.desc = sort != Sort::Name;
        }
        self.search_now();
    }

    /// Arrows move the selection, Enter opens, Ctrl+C copies the path, Esc clears the query.
    /// Returns the Result to open.
    fn keys(&mut self, ctx: &egui::Context) -> Option<usize> {
        let (down, up, enter, esc, copy_key) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
                i.modifiers.command && i.key_pressed(Key::C),
            )
        });
        if !self.hits.is_empty() {
            if down {
                self.selected = Some(
                    self.selected
                        .map_or(0, |i| (i + 1).min(self.hits.len() - 1)),
                );
            }
            if up {
                self.selected = Some(self.selected.map_or(0, |i| i.saturating_sub(1)));
            }
        }
        let (focus, refresh, open_folder) = ctx.input(|i| {
            (
                i.modifiers.command && i.key_pressed(Key::L),
                i.key_pressed(Key::F5),
                i.modifiers.command && i.key_pressed(Key::O),
            )
        });
        if focus {
            self.view.focus_query = true;
        }
        if refresh {
            self.search_now();
        }
        if open_folder && let Some(h) = self.selected.and_then(|i| self.hits.get(i)) {
            let folder = std::path::Path::new(&h.parent_path);
            if folder.exists() {
                let _ = opener::open(folder);
            } else {
                self.message = "That folder is on another device".into();
            }
        }
        if esc && !self.query.is_empty() {
            self.query.clear();
            self.search_now();
        }
        if copy_key && let Some(h) = self.selected.and_then(|i| self.hits.get(i)) {
            ctx.copy_text(h.path());
            self.message = "Path copied".into();
        }
        if enter { self.selected } else { None }
    }
}

/// Opens a Result: the local File when it exists on this computer, else a copy fetched from its
/// Device through the Server (into the temp folder).
fn open(api: &Api, hit: &Hit, notes: &mpsc::Sender<String>) {
    let path = hit.path();
    if std::path::Path::new(&path).exists() {
        if let Err(e) = opener::open(&path) {
            let _ = notes.send(format!("Can't open {path}: {e}"));
        }
        return;
    }
    if hit.folder {
        let _ = notes
            .send("Folders on other devices can't be opened; search inside with parent:".into());
        return;
    }
    if !hit.online() {
        let _ = notes.send(format!("{} is offline", hit.device));
        return;
    }
    let (api, hit, notes) = (api.clone(), hit.clone(), notes.clone());
    let _ = notes.send(format!("Fetching {} from {}…", hit.name, hit.device));
    std::thread::spawn(move || {
        // Names come from other Devices: keep only a plain file name, in a folder of its own.
        let dir = std::env::temp_dir().join("findex").join(format!(
            "{:x}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let dest = dir.join(safe_name(&hit.name));
        let result = std::fs::create_dir_all(&dir)
            .map_err(anyhow::Error::from)
            .and_then(|()| api.download(&hit, &dest))
            .and_then(|()| opener::open(&dest).map_err(anyhow::Error::from));
        let _ = notes.send(match result {
            Ok(()) => format!("Opened {}", hit.name),
            Err(e) => format!("Can't open {}: {e:#}", hit.name),
        });
    });
}

/// Saves a File from its Device into this computer's Downloads folder (never overwriting).
fn save_to_downloads(api: &Api, hit: &Hit, notes: &mpsc::Sender<String>) {
    if hit.folder || !hit.online() {
        let _ = notes.send(format!("{} can't be downloaded now", hit.name));
        return;
    }
    let Some(dir) = dirs::download_dir() else {
        let _ = notes.send("No Downloads folder on this computer".into());
        return;
    };
    let name = safe_name(&hit.name);
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_owned(), format!(".{e}")),
        _ => (name.clone(), String::new()),
    };
    let dest = (0..1000)
        .map(|n| {
            if n == 0 {
                dir.join(&name)
            } else {
                dir.join(format!("{stem} ({n}){ext}"))
            }
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(&name));
    let (api, hit, notes) = (api.clone(), hit.clone(), notes.clone());
    let _ = notes.send(format!("Downloading {} from {}…", hit.name, hit.device));
    std::thread::spawn(move || {
        let _ = notes.send(match api.download(&hit, &dest) {
            Ok(()) => format!("Saved {}", dest.display()),
            Err(e) => {
                let _ = std::fs::remove_file(&dest);
                format!("Can't download {}: {e:#}", hit.name)
            }
        });
    });
}

/// A remote Entry name as a harmless local file name: no folders, drive letters or `..`, and
/// nothing Windows reserves.
fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim_matches([' ', '.']);
    if clean.is_empty() {
        "file".into()
    } else {
        clean.to_owned()
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        while let Ok(n) = self.notes.1.try_recv() {
            if let Screen::Search(s) = &mut self.screen {
                s.message = n;
            }
        }
        match &mut self.screen {
            Screen::Login { .. } => self.login_screen(ui),
            Screen::Search(_) => self.search_screen(ui),
        }
    }
}

impl App {
    fn login_screen(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        if let Ok(result) = self.login.1.try_recv() {
            match result {
                Ok(token) => {
                    if let Screen::Login { server, .. } = &self.screen {
                        self.config.server = server.trim().to_owned();
                    }
                    self.config.token = token;
                    let _ = self.config.save(&self.config_path);
                    self.screen = Screen::Search(Box::new(Search::new(ctx, &self.config)));
                    return;
                }
                Err(e) => {
                    if let Screen::Login { busy, error, .. } = &mut self.screen {
                        *busy = false;
                        *error = e;
                    }
                }
            }
        }
        let Screen::Login {
            server,
            user,
            password,
            busy,
            error,
        } = &mut self.screen
        else {
            return;
        };
        let mut submit = false;
        egui::CentralPanel::default().show(ui, |ui| {
            // One fixed-width column, centred as a block: heading, fields and button line up.
            const FORM: f32 = 360.0;
            let side = ((ui.available_width() - FORM) / 2.0).max(0.0);
            ui.add_space(80.0);
            ui.horizontal(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(FORM);
                    ui.heading(RichText::new("🔎 findex").size(26.0).strong());
                    ui.label(
                        RichText::new(
                            "Log in once; findex keeps an API Token, never your password.",
                        )
                        .weak(),
                    );
                    ui.add_space(14.0);
                    ui.label("Server");
                    ui.add(
                        egui::TextEdit::singleline(server)
                            .hint_text("https://findex.example/")
                            .desired_width(FORM),
                    );
                    ui.add_space(6.0);
                    ui.label("User");
                    ui.add(egui::TextEdit::singleline(user).desired_width(FORM));
                    ui.add_space(6.0);
                    ui.label("Password");
                    let pw = ui.add(
                        egui::TextEdit::singleline(password)
                            .password(true)
                            .desired_width(FORM),
                    );
                    if pw.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        submit = true;
                    }
                    ui.add_space(12.0);
                    let button = egui::Button::new(RichText::new("Log in").strong())
                        .min_size([FORM, 30.0].into());
                    if ui.add_enabled(!*busy, button).clicked() {
                        submit = true;
                    }
                    if *busy {
                        ui.spinner();
                    }
                    if !error.is_empty() {
                        ui.colored_label(Color32::from_rgb(0xdc, 0x26, 0x26), error.as_str());
                    }
                });
            });
        });
        if submit && !*busy {
            *busy = true;
            let (s, u, p) = (
                server.trim().to_owned(),
                user.clone(),
                std::mem::take(password),
            );
            let tx = self.login.0.clone();
            let host = std::env::var("COMPUTERNAME")
                .or_else(|_| std::env::var("HOSTNAME"))
                .unwrap_or_default();
            let name = format!("Desktop {host}").trim().to_owned();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(Api::issue_token(&s, &u, &p, &name).map_err(|e| format!("{e:#}")));
                ctx.request_repaint();
            });
        }
    }

    fn search_screen(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        let Screen::Search(s) = &mut self.screen else {
            return;
        };
        if s.receive() {
            self.logged_out("Your login expired; log in again.");
            return;
        }
        // Search once typing has paused; wake exactly then (no busy repainting).
        if s.pending.is_some_and(|d| Instant::now() >= d) {
            s.search_now();
        } else if let Some(d) = s.pending {
            ctx.request_repaint_after(d.saturating_duration_since(Instant::now()));
        }
        let mut open_hit = s.keys(ctx);
        let mut columns_changed = false;
        let logout = top_bar(ui, s);
        status_bar(ui, s);
        crate::sidebar::show(ui, s);
        s.thumbs.receive(ctx);
        egui::CentralPanel::default().show(ui, |ui| {
            if s.view.grid {
                if let Some(i) = grid(ui, s) {
                    open_hit = Some(i);
                }
            } else {
                let (open, changed) = results(ui, s);
                if open.is_some() {
                    open_hit = open;
                }
                columns_changed = changed;
            }
        });
        crate::help::window(ctx, &mut s.view.show_help);
        if s.sources.open {
            s.sources.draw(ctx, &s.api);
        }
        if let Some(i) = open_hit
            && let Some(h) = s.hits.get(i)
        {
            open(&s.api, h, &self.notes.0);
        }
        if let Some(i) = s.download.take()
            && let Some(h) = s.hits.get(i)
        {
            save_to_downloads(&s.api, h, &self.notes.0);
        }
        if columns_changed {
            self.config.columns = s.cols.iter().map(|c| c.key().to_owned()).collect();
            let _ = self.config.save(&self.config_path);
        }
        if logout {
            self.logged_out("");
        }
    }
}

/// The findex banner (back to a fresh search), query box, Sources, help, log out.
/// Returns true when "Log out" was clicked.
fn top_bar(ui: &mut egui::Ui, s: &mut Search) -> bool {
    let mut logout = false;
    egui::Panel::top("bar").show(ui, |ui| {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let home = ui
                .add(egui::Button::new(RichText::new("🔎 findex").strong().size(18.0)).frame(false))
                .on_hover_text("Back to search");
            if home.clicked() {
                s.query.clear();
                s.filter.clear();
                s.locations.active.clear();
                s.view.focus_query = true;
                s.search_now();
            }
            // Right side first, so the query box can take exactly what's left.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Log out").clicked() {
                    logout = true;
                }
                let view = if s.view.grid { "Details" } else { "Thumbnails" };
                if ui
                    .button(view)
                    .on_hover_text("Switch between details and thumbnails")
                    .clicked()
                {
                    s.view.grid = !s.view.grid;
                }
                if ui.button("?").on_hover_text("Search syntax").clicked() {
                    s.view.show_help = !s.view.show_help;
                }
                if ui.button("Sources").clicked() {
                    let ctx = ui.ctx().clone();
                    s.sources.show_fresh(&s.api, &ctx);
                }
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut s.query)
                        .hint_text("Search files and folders on all your devices   (Ctrl+L)")
                        .desired_width(ui.available_width())
                        .font(egui::TextStyle::Heading),
                );
                if s.view.focus_query {
                    edit.request_focus();
                    s.view.focus_query = false;
                }
                if edit.changed() {
                    s.pending = Some(Instant::now() + TYPING);
                }
            });
        });
        ui.add_space(6.0);
    });
    logout
}

/// Counts like the Everything app's status bar, the selection, total size. Each part gets a
/// fixed share of the width and is truncated, so the layout doesn't shift between frames.
fn status_bar(ui: &mut egui::Ui, s: &mut Search) {
    egui::Panel::bottom("status").show(ui, |ui| {
        let w = ui.available_width();
        ui.horizontal(|ui| {
            let part = |ui: &mut egui::Ui, width: f32, text: RichText| {
                ui.add_sized([width, 18.0], egui::Label::new(text).truncate())
            };
            let left = if s.error.is_empty() {
                RichText::new(format::counts(s.matched, s.indexed.items, &s.full_query()))
            } else {
                RichText::new(&s.error).color(Color32::from_rgb(0xdc, 0x26, 0x26))
            };
            part(ui, w * 0.34, left).on_hover_text(format!("{} ms", s.millis));
            ui.separator();
            let middle = match s.selected.and_then(|i| s.hits.get(i)) {
                Some(h) => [
                    h.device.clone(),
                    h.path(),
                    if h.folder {
                        String::new()
                    } else {
                        format::size(h.size)
                    },
                    format::date(h.date_modified_ns),
                    h.volume_path().unwrap_or_default(),
                ]
                .into_iter()
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
                None => s.message.clone(),
            };
            part(ui, w * 0.46, RichText::new(middle).weak());
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("Size: {}", format::size_u64(s.matched.size)));
                let left = s.total.saturating_sub(s.hits.len() as u64);
                if left > 0 {
                    let label = if s.loading_all {
                        format!("Loading… {}", format::thousands(s.hits.len() as u64))
                    } else {
                        format!("Load all ({} more)", format::thousands(left))
                    };
                    if ui
                        .add_enabled(!s.loading_all, egui::Button::new(label).small())
                        .clicked()
                    {
                        s.loading_all = true;
                        s.load_more();
                    }
                }
            });
        });
    });
}

/// The results table. Returns a Result to open, and whether the visible columns changed.
fn results(ui: &mut egui::Ui, s: &mut Search) -> (Option<usize>, bool) {
    let mut sort_click: Option<Sort> = None;
    let mut open_hit = None;
    let mut toggled: Option<Col> = None;
    let row_h = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
    let mut last_visible = 0usize;
    let cols = s.cols.clone();
    let mut table = TableBuilder::new(ui)
        .striped(true)
        .resizable(true)
        .sense(egui::Sense::click())
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center));
    for (i, c) in cols.iter().enumerate() {
        let col = if i + 1 == cols.len() {
            Column::remainder().at_least(60.0)
        } else {
            Column::initial(c.width()).at_least(40.0)
        };
        table = table.column(col.clip(true));
    }
    table
        .header(row_h + 2.0, |mut h| {
            for c in &cols {
                h.col(|ui| {
                    // Plain ASCII arrows: the default font has no ⏶/⏷.
                    let arrow = match (c.sort(), s.sort, s.desc) {
                        (Some(cs), ss, true) if cs == ss => " v",
                        (Some(cs), ss, false) if cs == ss => " ^",
                        _ => "",
                    };
                    let resp = ui.add(
                        egui::Button::new(RichText::new(format!("{}{arrow}", c.label())).strong())
                            .frame(false),
                    );
                    if resp.clicked()
                        && let Some(sort) = c.sort()
                    {
                        sort_click = Some(sort);
                    }
                    resp.context_menu(|ui| {
                        ui.label(RichText::new("Columns").weak());
                        for col in columns::ALL {
                            let mut on = cols.contains(&col);
                            let enabled = col != Col::Name;
                            if ui
                                .add_enabled(enabled, egui::Checkbox::new(&mut on, col.label()))
                                .changed()
                            {
                                toggled = Some(col);
                            }
                        }
                    });
                });
            }
        })
        .body(|body| {
            body.rows(row_h, s.hits.len(), |mut row| {
                let i = row.index();
                last_visible = last_visible.max(i);
                let Some(h) = s.hits.get(i) else {
                    return;
                };
                row.set_selected(s.selected == Some(i));
                for c in &cols {
                    row.col(|ui| {
                        let mut text = if *c == Col::Name {
                            RichText::new(format!(
                                "{} {}",
                                if h.folder { "📁" } else { "📄" },
                                h.name
                            ))
                        } else {
                            RichText::new(c.text(h))
                        };
                        if !h.online() || *c != Col::Name {
                            text = text.weak();
                        }
                        if c.right_aligned() {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.add(egui::Label::new(text).truncate());
                                },
                            );
                        } else {
                            ui.add(egui::Label::new(text).truncate());
                        }
                    });
                }
                let resp = row.response();
                if resp.clicked() {
                    s.selected = Some(i);
                }
                if resp.double_clicked() {
                    open_hit = Some(i);
                }
                resp.context_menu(|ui| {
                    s.selected = Some(i);
                    if ui.button("Open").clicked() {
                        open_hit = Some(i);
                        ui.close();
                    }
                    let folder = std::path::Path::new(&h.parent_path);
                    if folder.exists() && ui.button("Open folder").clicked() {
                        let _ = opener::open(folder);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Copy path").clicked() {
                        ui.ctx().copy_text(h.path());
                        ui.close();
                    }
                    if ui.button("Copy name").clicked() {
                        ui.ctx().copy_text(h.name.clone());
                        ui.close();
                    }
                    if ui.button("Copy folder path").clicked() {
                        ui.ctx().copy_text(h.parent_path.clone());
                        ui.close();
                    }
                    if let Some(g) = h.volume_path()
                        && ui.button("Copy volume GUID path").clicked()
                    {
                        ui.ctx().copy_text(g);
                        ui.close();
                    }
                    if !h.folder
                        && ui
                            .add_enabled(h.online(), egui::Button::new("Download"))
                            .clicked()
                    {
                        s.download = Some(i);
                        ui.close();
                    }
                });
            });
        });
    if let Some(sort) = sort_click {
        s.sort_by(sort);
    }
    if let Some(col) = toggled {
        if s.cols.contains(&col) {
            s.cols.retain(|c| *c != col);
        } else {
            s.cols.push(col);
            s.cols = columns::ALL
                .iter()
                .copied()
                .filter(|c| s.cols.contains(c))
                .collect();
        }
    }
    // Load the next page a little before the end.
    if !s.hits.is_empty() && last_visible + 100 >= s.hits.len() {
        s.load_more();
    }
    (open_hit, toggled.is_some())
}

/// Width and height of one grid tile.
const TILE: [f32; 2] = [168.0, 196.0];

/// The thumbnail grid: only visible rows are laid out; thumbnails of images load as they come
/// into view. Returns a Result to open.
fn grid(ui: &mut egui::Ui, s: &mut Search) -> Option<usize> {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small, non-negative tile count"
    )]
    let per_row = ((ui.available_width() / TILE[0]).floor().max(1.0) as usize).max(1);
    let rows = s.hits.len().div_ceil(per_row);
    let mut open_hit = None;
    let mut last_row = 0;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show_rows(ui, TILE[1], rows, |ui, range| {
            for r in range {
                last_row = last_row.max(r);
                ui.horizontal(|ui| {
                    for i in r * per_row..((r + 1) * per_row).min(s.hits.len()) {
                        if let Some(open) = tile(ui, s, i) {
                            open_hit = Some(open);
                        }
                    }
                });
            }
        });
    if !s.hits.is_empty() && (last_row + 1) * per_row + 100 >= s.hits.len() {
        s.load_more();
    }
    open_hit
}

/// One tile: thumbnail (or a type icon), name, device.
fn tile(ui: &mut egui::Ui, s: &mut Search, i: usize) -> Option<usize> {
    let (rect, resp) = ui.allocate_exact_size(TILE.into(), egui::Sense::click());
    let h = s.hits.get(i)?.clone();
    let selected = s.selected == Some(i);
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    if selected {
        painter.rect_filled(rect.shrink(2.0), 6.0, visuals.selection.bg_fill);
    } else if resp.hovered() {
        painter.rect_filled(rect.shrink(2.0), 6.0, visuals.faint_bg_color);
    }
    let image_rect = egui::Rect::from_min_size(
        rect.min + egui::vec2(8.0, 8.0),
        egui::vec2(TILE[0] - 16.0, TILE[1] - 52.0),
    );
    let dim = if h.online() { 1.0 } else { 0.45 };
    if let Some(tex) = s.thumbs.get(&h) {
        // Fit inside the box, keeping the aspect ratio.
        let size = tex.resolution_vec2();
        let scale = (image_rect.width() / size.x)
            .min(image_rect.height() / size.y)
            .min(1.0);
        let shown = egui::Rect::from_center_size(image_rect.center(), size * scale);
        painter.image(
            tex.id(),
            shown,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE.gamma_multiply(dim),
        );
    } else {
        let icon = if h.folder {
            "📁"
        } else if crate::thumbs::has_thumbnail(&h) {
            "🖼"
        } else {
            "📄"
        };
        painter.text(
            image_rect.center(),
            egui::Align2::CENTER_CENTER,
            icon,
            egui::FontId::proportional(40.0),
            visuals.weak_text_color(),
        );
    }
    let text_color = if h.online() {
        visuals.text_color()
    } else {
        visuals.weak_text_color()
    };
    let name_pos = egui::pos2(rect.min.x + 8.0, rect.max.y - 40.0);
    let galley = ui.painter().layout(
        h.name.clone(),
        egui::FontId::proportional(13.0),
        text_color,
        TILE[0] - 16.0,
    );
    // At most two lines of the name.
    painter
        .with_clip_rect(egui::Rect::from_min_size(
            name_pos,
            egui::vec2(TILE[0] - 16.0, 32.0),
        ))
        .galley(name_pos, galley, text_color);
    let resp = resp.on_hover_text(format!(
        "{}\n{} · {}",
        h.path(),
        h.device,
        crate::format::size(h.size)
    ));
    if resp.clicked() {
        s.selected = Some(i);
    }
    let mut open = resp.double_clicked().then_some(i);
    resp.context_menu(|ui| {
        s.selected = Some(i);
        if ui.button("Open").clicked() {
            open = Some(i);
            ui.close();
        }
        if ui.button("Copy path").clicked() {
            ui.ctx().copy_text(h.path());
            ui.close();
        }
        if let Some(g) = h.volume_path()
            && ui.button("Copy volume GUID path").clicked()
        {
            ui.ctx().copy_text(g);
            ui.close();
        }
        if !h.folder
            && ui
                .add_enabled(h.online(), egui::Button::new("Download"))
                .clicked()
        {
            s.download = Some(i);
            ui.close();
        }
    });
    open
}

#[cfg(test)]
mod tests {
    use super::safe_name;

    #[test]
    fn remote_names_cannot_leave_the_folder() {
        assert_eq!(safe_name(r"..\..\Startup\x.bat"), "x.bat");
        assert_eq!(safe_name("../../etc/x"), "x");
        assert_eq!(safe_name(r"C:evil.txt"), "C_evil.txt");
        assert_eq!(safe_name(".."), "file");
        assert_eq!(safe_name("photo 1.jpg"), "photo 1.jpg");
    }
}
