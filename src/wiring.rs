//! Connects the windows' callbacks to the [`App`]. Every handler goes through [`with_app`], so it
//! runs on the UI thread with the App borrowed once.

use slint::ComponentHandle as _;

use crate::app::{App, globals, menu_state, with_app};
use crate::session::TYPING;
use crate::sidebar::Dialog;

pub fn connect(app: &App) {
    main_window(app);
    results(app);
    sidebar(app);
    windows(app);
}

fn main_window(app: &App) {
    let ui = &app.ui;
    ui.on_login(|| with_app(App::login));
    ui.on_logout(|| with_app(|a| a.logout("")));
    ui.on_edited(|text| {
        with_app(move |a| {
            let Some(s) = &mut a.session else { return };
            s.query = text.to_string();
            // Search once typing pauses.
            s.typing.start(slint::TimerMode::SingleShot, TYPING, || {
                with_app(App::search_now);
            });
        });
    });
    ui.on_clear_query(|| {
        with_app(|a| {
            if let Some(s) = &mut a.session {
                s.query.clear();
                a.ui.set_query("".into());
            }
            a.search_now();
        });
    });
    ui.on_search_now(|| with_app(App::search_now));
    ui.on_home(|| {
        with_app(|a| {
            if let Some(s) = &mut a.session {
                s.home(&a.ui);
            }
            a.refresh_side();
        });
    });
    ui.on_toggle_grid(|| {
        with_app(|a| {
            if let Some(s) = &mut a.session {
                let grid = !s.grid;
                s.set_grid(&a.ui, grid);
            }
        });
    });
    ui.on_load_all(|| {
        with_app(|a| {
            if let Some(s) = &mut a.session {
                s.load_all(&a.ui);
            }
        });
    });
    ui.on_show_help(|| with_app(|a| a.show_help()));
    ui.on_dialog_save(|| with_app(App::dialog_save));
}

fn results(app: &App) {
    let ui = &app.ui;
    ui.on_sort_by(|key| {
        with_app(move |a| {
            if let Some(s) = &mut a.session {
                s.sort_by(&a.ui, key);
            }
        });
    });
    ui.on_toggle_column(|key| {
        with_app(move |a| {
            let changed = a
                .session
                .as_mut()
                .is_some_and(|s| s.toggle_column(&a.ui, key));
            if changed {
                a.save_columns_soon();
            }
        });
    });
    ui.on_resize_column(|index, width| {
        with_app(move |a| {
            if let Some(s) = &mut a.session {
                s.resize_column(&a.ui, index, width);
                a.save_columns_soon();
            }
        });
    });
    ui.on_rows_shown(|first, last| {
        with_app(move |a| {
            if let Some(s) = &mut a.session {
                s.on_visible(&a.ui, first, last);
            }
        });
    });
    ui.on_selection_changed(|_| {
        with_app(|a| {
            if let Some(s) = &mut a.session {
                s.showing_message = false;
                s.show_middle(&a.ui);
            }
            a.refresh_format_preview();
        });
    });
    ui.on_copy_selected(|| {
        with_app(|a| {
            let row = a.ui.get_selected();
            a.act(row, "copy-path");
        });
    });
    ui.on_open_folder_selected(|| {
        with_app(|a| {
            let row = a.ui.get_selected();
            a.act(row, "folder");
        });
    });
    let (actions, _) = globals(ui);
    actions.on_act(|row, action| with_app(move |a| a.act(row, &action)));
    actions.on_prepare_menu(menu_state);
    actions.on_copy_as(|row, format| with_app(move |a| a.copy_as(row, format)));
    actions.on_edit_formats(|| with_app(App::show_formats));
}

fn sidebar(app: &App) {
    let (_, side) = globals(&app.ui);
    side.on_pick(|kind, index| with_app(move |a| a.pick(kind, index)));
    side.on_edit(|kind, index, action| with_app(move |a| a.side_edit(kind, index, &action)));
    side.on_new_filter(|| with_app(|a| a.new_dialog(Dialog::NewFilter)));
    side.on_new_bookmark(|| with_app(|a| a.new_dialog(Dialog::NewBookmark)));
    side.on_properties(|index| with_app(move |a| a.show_properties(index)));
    side.on_copy_properties(|index, raw| with_app(move |a| a.copy_location(index, raw)));
}

fn windows(app: &App) {
    let p = &app.props_ui;
    p.on_refresh(|| with_app(App::refresh_sources));
    p.on_toggled(|d, v, on| with_app(move |a| a.toggle_volume(d, v, on)));
    p.on_forget(|d, v| with_app(move |a| a.forget_volume(d, v)));
    p.on_ok(|| with_app(|a| a.apply_properties(true)));
    p.on_apply(|| with_app(|a| a.apply_properties(false)));
    p.on_cancel(|| with_app(App::cancel_properties));
    let logic = p.global::<crate::PropsLogic>();
    logic.on_copy(|kind, table, row| with_app(move |a| a.copy_property(&kind, table, row)));
    logic.on_wrap_tabs(|items, width| {
        let items: Vec<crate::TabItem> = slint::Model::iter(&items).collect();
        slint::ModelRc::new(slint::VecModel::from(crate::sources::tab_rows(
            &items, width,
        )))
    });
    p.window().on_close_requested(|| {
        with_app(App::cancel_properties);
        slint::CloseRequestResponse::HideWindow
    });
    let f = &app.formats_ui;
    f.on_select(|i| with_app(move |a| a.select_format(i)));
    f.on_add(|| with_app(|a| a.add_format(false)));
    f.on_add_preset(|| with_app(|a| a.add_format(true)));
    f.on_remove(|| with_app(App::remove_format));
    f.on_edited(|| with_app(App::format_edited));
    f.on_close_requested(|| with_app(|a| drop(a.formats_ui.hide())));
    app.help_ui.on_close_requested(|| {
        with_app(|a| drop(a.help_ui.hide()));
    });
}
