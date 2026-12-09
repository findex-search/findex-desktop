//! The search window: one query box, a virtualized results table, a status bar. Only the rows
//! on screen are laid out, so hundreds of thousands of Results scroll smoothly.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, Key, RichText};
use egui_extras::{Column, TableBuilder};

use crate::api::{Api, Counts, Hit, Sort};
use crate::config::Config;
use crate::format;
use crate::worker::{self, Request, Response};

/// Rows per request; more load while scrolling.
const PAGE: u64 = 500;
/// Pause after the last keystroke before searching.
const TYPING: Duration = Duration::from_millis(80);

/// Quick Filters, like the Everything app's (macros of findex Query Syntax).
const FILTERS: &[(&str, &str)] = &[
    ("Everything", ""),
    ("Audio", "audio:"),
    ("Compressed", "zip:"),
    ("Document", "doc:"),
    ("Executable", "exe:"),
    ("Folder", "folder:"),
    ("Image", "image:"),
    ("Video", "video:"),
];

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

struct Search {
    api: Api,
    tx: mpsc::Sender<Request>,
    rx: mpsc::Receiver<Response>,
    query: String,
    filter: usize,
    sort: Sort,
    desc: bool,
    generation: u64,
    /// Search once typing has paused (deadline).
    pending: Option<Instant>,
    loading_more: bool,
    hits: Vec<Hit>,
    total: u64,
    matched: Counts,
    indexed: Counts,
    millis: u128,
    selected: Option<usize>,
    error: String,
    message: String,
    focus_query: bool,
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
        let api = Api::new(&config.server, &config.token);
        let repaint = ctx.clone();
        let (tx, rx) = worker::start(api.clone(), move || repaint.request_repaint());
        let mut s = Self {
            api,
            tx,
            rx,
            query: String::new(),
            filter: 0,
            sort: Sort::Name,
            desc: false,
            generation: 0,
            pending: None,
            loading_more: false,
            hits: Vec::new(),
            total: 0,
            matched: Counts::default(),
            indexed: Counts::default(),
            millis: 0,
            selected: None,
            error: String::new(),
            message: String::new(),
            focus_query: true,
        };
        s.search_now();
        s
    }

    fn full_query(&self) -> String {
        format!("{} {}", FILTERS[self.filter].1, self.query.trim())
            .trim()
            .to_owned()
    }

    fn search_now(&mut self) {
        self.generation += 1;
        self.pending = None;
        self.loading_more = false;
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
            count: PAGE,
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
                        self.hits.extend(page.results);
                        self.loading_more = false;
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
        let dir = std::env::temp_dir().join("findex");
        let dest = dir.join(&hit.name);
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
            ui.vertical_centered(|ui| {
                ui.add_space(60.0);
                ui.heading("findex");
                ui.label("Log in once; findex keeps an API Token, never your password.");
                ui.add_space(12.0);
                egui::Grid::new("login")
                    .num_columns(2)
                    .spacing([8.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Server");
                        ui.add(
                            egui::TextEdit::singleline(server)
                                .hint_text("https://findex.example/")
                                .desired_width(280.0),
                        );
                        ui.end_row();
                        ui.label("User");
                        ui.add(egui::TextEdit::singleline(user).desired_width(280.0));
                        ui.end_row();
                        ui.label("Password");
                        let pw = ui.add(
                            egui::TextEdit::singleline(password)
                                .password(true)
                                .desired_width(280.0),
                        );
                        if pw.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            submit = true;
                        }
                        ui.end_row();
                    });
                ui.add_space(8.0);
                if ui
                    .add_enabled(!*busy, egui::Button::new("Log in"))
                    .clicked()
                {
                    submit = true;
                }
                if !error.is_empty() {
                    ui.colored_label(Color32::from_rgb(0xdc, 0x26, 0x26), error.as_str());
                }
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
        if s.pending.is_some_and(|d| Instant::now() >= d) {
            s.search_now();
        } else if let Some(d) = s.pending {
            ctx.request_repaint_after(d.saturating_duration_since(Instant::now()));
        }
        let mut open_hit = s.keys(ctx);
        let logout = top_bar(ui, s);
        status_bar(ui, s);
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(i) = results(ui, s) {
                open_hit = Some(i);
            }
        });
        if let Some(i) = open_hit
            && let Some(h) = s.hits.get(i)
        {
            open(&s.api, h, &self.notes.0);
        }
        if logout {
            self.logged_out("");
        }
    }
}

/// Query box, quick Filter, log out. Returns true when "Log out" was clicked.
fn top_bar(ui: &mut egui::Ui, s: &mut Search) -> bool {
    let mut logout = false;
    egui::Panel::top("bar").show(ui, |ui| {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let edit = ui.add(
                egui::TextEdit::singleline(&mut s.query)
                    .hint_text("Search files and folders on all your devices")
                    .desired_width(ui.available_width() - 220.0)
                    .font(egui::TextStyle::Heading),
            );
            if s.focus_query {
                edit.request_focus();
                s.focus_query = false;
            }
            if edit.changed() {
                s.pending = Some(Instant::now() + TYPING);
            }
            egui::ComboBox::from_id_salt("filter")
                .selected_text(FILTERS[s.filter].0)
                .show_ui(ui, |ui| {
                    for (i, (label, _)) in FILTERS.iter().enumerate() {
                        if ui.selectable_value(&mut s.filter, i, *label).changed() {
                            s.search_now();
                        }
                    }
                });
            if ui.button("Log out").clicked() {
                logout = true;
            }
        });
        ui.add_space(6.0);
    });
    logout
}

/// Counts like the Everything app's status bar, the selection, total size.
fn status_bar(ui: &mut egui::Ui, s: &Search) {
    egui::Panel::bottom("status").show(ui, |ui| {
        ui.horizontal(|ui| {
            if s.error.is_empty() {
                ui.label(format::counts(s.matched, s.indexed.items, &s.full_query()))
                    .on_hover_text(format!("{} ms", s.millis));
            } else {
                ui.colored_label(Color32::from_rgb(0xdc, 0x26, 0x26), &s.error);
            }
            ui.separator();
            if let Some(h) = s.selected.and_then(|i| s.hits.get(i)) {
                ui.label(format!("{} · {}", h.device, h.path()));
            } else if !s.message.is_empty() {
                ui.label(&s.message);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("Size: {}", format::size_u64(s.matched.size)));
            });
        });
    });
}

/// The results table; returns a Result to open (double-click or the context menu).
fn results(ui: &mut egui::Ui, s: &mut Search) -> Option<usize> {
    let arrow = |sort: Sort| match (s.sort == sort, s.desc) {
        (false, _) => "",
        (true, true) => " ⏷",
        (true, false) => " ⏶",
    };
    let heads = (
        format!("Name{}", arrow(Sort::Name)),
        format!("Size{}", arrow(Sort::Size)),
        format!("Date modified{}", arrow(Sort::DateModified)),
    );
    let mut sort_click: Option<Sort> = None;
    let mut open_hit = None;
    let row_h = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
    let mut last_visible = 0usize;
    TableBuilder::new(ui)
        .striped(true)
        .resizable(true)
        .sense(egui::Sense::click())
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::initial(320.0).at_least(120.0).clip(true))
        .column(Column::remainder().at_least(150.0).clip(true))
        .column(Column::initial(110.0).clip(true))
        .column(Column::initial(80.0))
        .column(Column::initial(130.0))
        .header(row_h + 2.0, |mut h| {
            h.col(|ui| {
                if ui.button(RichText::new(&heads.0).strong()).clicked() {
                    sort_click = Some(Sort::Name);
                }
            });
            h.col(|ui| {
                ui.strong("Path");
            });
            h.col(|ui| {
                ui.strong("Device");
            });
            h.col(|ui| {
                if ui.button(RichText::new(&heads.1).strong()).clicked() {
                    sort_click = Some(Sort::Size);
                }
            });
            h.col(|ui| {
                if ui.button(RichText::new(&heads.2).strong()).clicked() {
                    sort_click = Some(Sort::DateModified);
                }
            });
        })
        .body(|body| {
            body.rows(row_h, s.hits.len(), |mut row| {
                let i = row.index();
                last_visible = last_visible.max(i);
                let Some(h) = s.hits.get(i) else {
                    return;
                };
                row.set_selected(s.selected == Some(i));
                let dim = |t: String| {
                    if h.online() {
                        RichText::new(t)
                    } else {
                        RichText::new(t).weak()
                    }
                };
                row.col(|ui| {
                    ui.label(dim(format!(
                        "{} {}",
                        if h.folder { "📁" } else { "📄" },
                        h.name
                    )));
                });
                row.col(|ui| {
                    ui.label(dim(h.parent_path.clone()).weak());
                });
                row.col(|ui| {
                    ui.label(dim(h.device.clone()).weak());
                });
                row.col(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(dim(if h.folder {
                            String::new()
                        } else {
                            format::size(h.size)
                        }));
                    });
                });
                row.col(|ui| {
                    ui.label(dim(format::date(h.date_modified_ns)).weak());
                });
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
                    if ui.button("Copy path").clicked() {
                        ui.ctx().copy_text(h.path());
                        ui.close();
                    }
                    if ui.button("Copy name").clicked() {
                        ui.ctx().copy_text(h.name.clone());
                        ui.close();
                    }
                    let folder = std::path::Path::new(&h.parent_path);
                    if folder.exists() && ui.button("Open folder").clicked() {
                        let _ = opener::open(folder);
                        ui.close();
                    }
                });
            });
        });
    if let Some(sort) = sort_click {
        s.sort_by(sort);
    }
    // Load the next page a little before the end.
    if !s.hits.is_empty() && last_visible + 100 >= s.hits.len() {
        s.load_more();
    }
    open_hit
}
