//! The controller: owns the windows and the logged-in [`Session`], wires the UI callbacks, and
//! applies what background threads send back ([`Msg`], through [`post`]).

use std::cell::RefCell;
use std::path::PathBuf;

use slint::{ComponentHandle as _, ModelRc, VecModel};

use crate::api::{Api, Sources};
use crate::config::Config;
use crate::locations::{Tree, location_tree};
use crate::prefs::{Bookmark, UserFilter, parse_bookmarks, parse_filters};
use crate::session::{self, Session};
use crate::sidebar::{self, Dialog, Pick, Scope, Side};
use crate::thumbs::{Done, Thumbs};
use crate::worker::{self, Response};
use crate::{
    HelpWindow, MainWindow, MenuState, PathFormatsWindow, PropertiesWindow, ResultActions,
    SideActions,
};

/// What background threads send to the UI thread.
pub enum Msg {
    Search(Response),
    Login(Result<String, String>),
    Note(String),
    Thumb(Done),
    Tree(Tree),
    Prefs(Vec<Bookmark>, Vec<UserFilter>),
    PrefsError(String),
    Sources(Result<Sources, String>),
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Hands a message to the UI thread (from any thread).
pub fn post(msg: Msg) {
    let _ = slint::invoke_from_event_loop(move || with_app(move |a| a.handle(msg)));
}

/// A status bar message (from any thread).
pub fn note(text: String) {
    post(Msg::Note(text));
}

fn prefs_failed(text: String) {
    post(Msg::PrefsError(text));
}

/// Runs `f` on the App. Should a callback fire while the App is busy, it runs right after.
pub fn with_app(f: impl FnOnce(&mut App) + 'static) {
    APP.with(|cell| match cell.try_borrow_mut() {
        Ok(mut app) => {
            if let Some(app) = app.as_mut() {
                f(app);
            }
        }
        Err(_) => slint::Timer::single_shot(std::time::Duration::ZERO, move || with_app(f)),
    });
}

pub struct App {
    pub ui: MainWindow,
    pub props_ui: PropertiesWindow,
    pub help_ui: HelpWindow,
    pub formats_ui: PathFormatsWindow,
    /// The format open in the Path formats dialog.
    pub formats_current: Option<usize>,
    config_path: PathBuf,
    pub config: Config,
    pub session: Option<Session>,
    /// The Sources shown in Properties (already narrowed to `scope`).
    sources: Option<Sources>,
    scope: Scope,
    clipboard: Option<arboard::Clipboard>,
    save_timer: slint::Timer,
}

impl App {
    /// Creates the windows and installs the App for the UI thread.
    ///
    /// # Errors
    /// A window can't be created (no display).
    pub fn install(config_path: PathBuf, config: Config) -> Result<(), slint::PlatformError> {
        let app = Self {
            ui: MainWindow::new()?,
            props_ui: PropertiesWindow::new()?,
            help_ui: HelpWindow::new()?,
            formats_ui: PathFormatsWindow::new()?,
            formats_current: None,
            config_path,
            config,
            session: None,
            sources: None,
            scope: Scope::All,
            clipboard: None,
            save_timer: slint::Timer::default(),
        };
        app.help_ui.set_rows(crate::help::rows());
        crate::wiring::connect(&app);
        app.ui.set_server(app.config.server.as_str().into());
        APP.with(|cell| *cell.borrow_mut() = Some(app));
        Ok(())
    }

    /// Shows the main window: the search when a token is stored, else the login.
    pub fn start(&mut self, live: bool) {
        if !self.config.token.is_empty() && !self.config.server.is_empty() {
            self.start_session(live);
        } else {
            self.ui.set_logged_in(false);
            self.ui.invoke_focus_login();
        }
    }

    fn start_session(&mut self, live: bool) {
        let api = Api::new(&self.config.server, &self.config.token);
        let (tx, thumbs) = if live {
            spawn_loaders(&api);
            (
                Some(worker::start(api.clone(), |r| post(Msg::Search(r)))),
                Some(Thumbs::new(&api, |d| post(Msg::Thumb(d)))),
            )
        } else {
            (None, None)
        };
        let mut s = Session::new(api, &self.config, tx, thumbs);
        s.attach(&self.ui);
        s.side.show(&self.ui, "", "", "");
        self.ui.set_logged_in(true);
        self.ui.set_password("".into());
        self.ui.set_login_error("".into());
        s.search_now(&self.ui);
        self.ui.invoke_focus_search();
        self.session = Some(s);
    }

    pub fn logout(&mut self, why: &str) {
        self.session = None;
        self.config.token.clear();
        let _ = self.config.save(&self.config_path);
        let _ = self.props_ui.hide();
        self.ui.set_rows(ModelRc::default());
        self.ui.set_login_busy(false);
        self.ui.set_login_error(why.into());
        self.ui.set_logged_in(false);
        self.ui.invoke_focus_login();
    }

    pub fn login(&mut self) {
        if self.ui.get_login_busy() {
            return;
        }
        let server = self.ui.get_server().trim().to_owned();
        let user = self.ui.get_user().to_string();
        let password = self.ui.get_password().to_string();
        if server.is_empty() || user.is_empty() {
            return;
        }
        self.ui.set_login_busy(true);
        self.ui.set_login_error("".into());
        let host = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_default();
        let name = format!("Desktop {host}").trim().to_owned();
        std::thread::spawn(move || {
            let r =
                Api::issue_token(&server, &user, &password, &name).map_err(|e| format!("{e:#}"));
            post(Msg::Login(r));
        });
    }

    pub fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Login(r) => self.logged_in(r),
            Msg::Search(r) => {
                let refused = self
                    .session
                    .as_mut()
                    .is_some_and(|s| s.receive(&self.ui, r));
                if refused {
                    self.logout("Your login expired; log in again.");
                }
            }
            Msg::Note(text) => self.message(text),
            Msg::Thumb(done) => {
                if let Some(s) = &mut self.session {
                    s.thumb(done);
                }
            }
            Msg::Tree(tree) => {
                if let Some(s) = &mut self.session {
                    s.side.tree = tree;
                    self.refresh_side();
                }
            }
            Msg::Prefs(bookmarks, filters) => {
                if let Some(s) = &mut self.session {
                    s.side.bookmarks = bookmarks;
                    s.side.filters = filters;
                    self.refresh_side();
                }
            }
            Msg::PrefsError(e) => {
                if let Some(s) = &mut self.session {
                    s.side.error = e;
                    self.refresh_side();
                }
            }
            Msg::Sources(r) => self.sources_loaded(r),
        }
    }

    fn logged_in(&mut self, r: Result<String, String>) {
        self.ui.set_login_busy(false);
        match r {
            Ok(token) => {
                self.ui
                    .get_server()
                    .trim()
                    .clone_into(&mut self.config.server);
                self.config.token = token;
                let _ = self.config.save(&self.config_path);
                self.start_session(true);
            }
            Err(e) => {
                self.ui.set_password("".into());
                self.ui.set_login_error(e.into());
            }
        }
    }

    /// Shows a status message for a while (it replaces the selection info).
    pub fn message(&mut self, text: String) {
        let Some(s) = &mut self.session else { return };
        s.message = text;
        s.showing_message = true;
        s.show_middle(&self.ui);
        s.message_timer
            .start(slint::TimerMode::SingleShot, session::MESSAGE, || {
                with_app(|a| {
                    if let Some(s) = &mut a.session {
                        s.showing_message = false;
                        s.show_middle(&a.ui);
                    }
                });
            });
    }

    pub fn refresh_side(&mut self) {
        if let Some(s) = &mut self.session {
            let query = s.query.trim().to_owned();
            s.side.show(&self.ui, &s.filter, &s.location, &query);
        }
    }

    pub fn search_now(&mut self) {
        if let Some(s) = &mut self.session {
            s.search_now(&self.ui);
        }
        self.refresh_side();
    }

    pub fn pick(&mut self, kind: i32, index: i32) {
        let Some(s) = &mut self.session else { return };
        match s.side.pick(kind, index) {
            Some(Pick::Filter(f)) => s.filter = f,
            Some(Pick::Location(l)) => s.location = l,
            Some(Pick::Bookmark(b)) => {
                s.query = b.query;
                s.filter = b.filter;
                s.location = b.location;
                self.ui.set_query(s.query.as_str().into());
            }
            None => return,
        }
        self.search_now();
    }

    pub fn side_edit(&mut self, kind: i32, index: i32, action: &str) {
        let Some(s) = &mut self.session else { return };
        if action == "delete" {
            if let Some((key, search)) = s.side.delete(kind, index) {
                sidebar::save(&s.api, key, s.side.value(key), prefs_failed);
                if !search.is_empty() && s.filter == search {
                    s.filter.clear();
                    self.search_now();
                    return;
                }
            }
            self.refresh_side();
        } else if let Some(d) = Side::edit_dialog(kind, index) {
            let q = s.query.clone();
            s.side.open_dialog(&self.ui, d, &q);
        }
    }

    pub fn new_dialog(&mut self, dialog: Dialog) {
        if let Some(s) = &mut self.session {
            let q = s.query.trim().to_owned();
            s.side.open_dialog(&self.ui, dialog, &q);
        }
    }

    pub fn dialog_save(&mut self) {
        let Some(s) = &mut self.session else { return };
        let now = Bookmark {
            name: String::new(),
            query: s.query.trim().to_owned(),
            filter: s.filter.clone(),
            location: s.location.clone(),
        };
        if let Some(key) = s.side.save_dialog(&self.ui, &now) {
            sidebar::save(&s.api, key, s.side.value(key), prefs_failed);
        }
        self.refresh_side();
    }

    /// Puts `text` on the clipboard.
    pub fn copy(&mut self, text: String, what: &str) {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        let ok = self
            .clipboard
            .as_mut()
            .is_some_and(|c| c.set_text(text).is_ok());
        self.message(if ok {
            format!("{what} copied")
        } else {
            "Can't reach the clipboard".into()
        });
    }

    /// Runs a Result action from the menu, a double-click or a key.
    pub fn act(&mut self, row: i32, action: &str) {
        let Some(s) = &self.session else { return };
        let Some(h) = usize::try_from(row).ok().and_then(|i| s.hits.get(i)) else {
            return;
        };
        let api = s.api.clone();
        // A Path format may map it onto this computer (a mounted share).
        let local = matches!(action, "open" | "folder")
            .then(|| self.mapped_local(&h))
            .flatten();
        match action {
            "open" => crate::actions::open(&api, &h, local.as_deref(), note),
            "folder" => crate::actions::open_folder(&h, local.as_deref(), note),
            "download" => crate::actions::save_to_downloads(&api, &h, note),
            "copy-path" => self.copy(h.path(), "Path"),
            "copy-name" => self.copy(h.name.clone(), "Name"),
            "copy-folder" => self.copy(h.parent_path.clone(), "Folder path"),
            "copy-guid" => {
                if let Some(g) = h.volume_path() {
                    self.copy(g, "Volume GUID path");
                }
            }
            _ => {}
        }
    }

    /// What the Result menu can offer for `row`.
    #[must_use]
    pub fn menu_state(&self, row: i32) -> MenuState {
        let hit = self
            .session
            .as_ref()
            .and_then(|s| usize::try_from(row).ok().and_then(|i| s.hits.get(i)));
        hit.map(|h| MenuState {
            local_folder: crate::actions::local_folder(&h, self.mapped_local(&h).as_deref())
                .is_some(),
            guid: h.volume_parent_path.is_some(),
            download: crate::actions::can_download(&h),
            formats: ModelRc::new(VecModel::from(self.path_choices(&h))),
        })
        .unwrap_or_default()
    }

    /// Saves the column set and widths a moment after the last change.
    pub fn save_columns_soon(&mut self) {
        if let Some(s) = &self.session {
            self.config.columns = s.cols.iter().map(|c| c.key().to_owned()).collect();
            self.config.widths.clone_from(&s.widths);
        }
        self.save_config_soon();
    }

    /// Writes search.json a moment after the last change.
    pub fn save_config_soon(&mut self) {
        self.save_timer.start(
            slint::TimerMode::SingleShot,
            std::time::Duration::from_millis(600),
            || with_app(|a| drop(a.config.save(&a.config_path))),
        );
    }

    /// "Properties" on a Location item: the Sources behind it.
    pub fn show_properties(&mut self, index: i32) {
        let Some(scope) = self.session.as_ref().and_then(|s| s.side.scope(index)) else {
            return;
        };
        self.scope = scope;
        self.props_ui
            .set_heading(crate::sources::heading(&self.scope).into());
        self.props_ui.set_devices(ModelRc::default());
        self.sources = None;
        self.refresh_sources();
    }

    /// Loads the Sources again for the open Properties.
    pub fn refresh_sources(&mut self) {
        let Some(s) = &self.session else { return };
        self.props_ui.set_loading(true);
        self.props_ui.set_error("".into());
        let _ = self.props_ui.show();
        let api = s.api.clone();
        std::thread::spawn(move || post(Msg::Sources(api.sources().map_err(|e| format!("{e:#}")))));
    }

    /// The "In search" switch of a Volume was flipped.
    pub fn toggle_volume(&mut self, device: i32, volume: i32, on: bool) {
        let (Some(s), Some(data)) = (&self.session, &self.sources) else {
            return;
        };
        let ids = usize::try_from(device)
            .ok()
            .and_then(|d| data.devices.get(d))
            .and_then(|d| {
                usize::try_from(volume)
                    .ok()
                    .and_then(|v| d.volumes.get(v))
                    .map(|v| (d.id, v.volume_id))
            });
        let Some((device_id, volume_id)) = ids else {
            return;
        };
        self.props_ui.set_loading(true);
        let api = s.api.clone();
        // Change it, then reload so the switch shows what the Server now says.
        std::thread::spawn(move || {
            let r = api
                .set_volume_hidden(device_id, volume_id, !on)
                .and_then(|()| api.sources())
                .map_err(|e| format!("{e:#}"));
            post(Msg::Sources(r));
        });
    }

    pub fn sources_loaded(&mut self, r: Result<Sources, String>) {
        self.props_ui.set_loading(false);
        match r {
            Ok(data) => {
                self.props_ui.set_admin(data.admin);
                let shown = crate::sources::filter(&data, &self.scope);
                self.props_ui
                    .set_devices(ModelRc::new(VecModel::from(crate::sources::cards(&shown))));
                self.props_ui.set_error("".into());
                if let Some(s) = &mut self.session {
                    s.side.tree = location_tree(&data.devices);
                }
                self.sources = Some(shown);
                self.refresh_side();
            }
            Err(e) => self.props_ui.set_error(e.into()),
        }
    }

    pub fn show_help(&self) {
        let _ = self.help_ui.show();
    }
}

/// Loads the Locations tree and the user's Filters and Bookmarks in the background.
fn spawn_loaders(api: &Api) {
    let a = api.clone();
    std::thread::spawn(move || {
        if let Ok(s) = a.sources() {
            post(Msg::Tree(location_tree(&s.devices)));
        }
    });
    let a = api.clone();
    std::thread::spawn(move || {
        let b = a.pref("bookmarks").map(parse_bookmarks).unwrap_or_default();
        let f = a.pref("filters").map(parse_filters).unwrap_or_default();
        post(Msg::Prefs(b, f));
    });
}

/// `ResultActions.prepare-menu` needs an answer right away.
#[must_use]
pub fn menu_state(row: i32) -> MenuState {
    APP.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|a| a.as_ref().map(|a| a.menu_state(row)))
            .unwrap_or_default()
    })
}

/// Runs the event loop until the main window closes.
///
/// # Errors
/// The windowing system fails.
pub fn run() -> Result<(), slint::PlatformError> {
    let ui = APP.with(|cell| cell.borrow().as_ref().map(|a| a.ui.clone_strong()));
    let Some(ui) = ui else { return Ok(()) };
    ui.show()?;
    ui.window().on_close_requested(|| {
        let _ = slint::quit_event_loop();
        slint::CloseRequestResponse::HideWindow
    });
    slint::run_event_loop()?;
    APP.with(|cell| cell.borrow_mut().take());
    Ok(())
}

/// The App's globals, for the wiring module.
pub fn globals(ui: &MainWindow) -> (ResultActions<'_>, SideActions<'_>) {
    (ui.global::<ResultActions>(), ui.global::<SideActions>())
}
