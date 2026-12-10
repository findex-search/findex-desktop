//! The search syntax cheat sheet (findex Query Syntax, Everything-compatible).

use eframe::egui;

const ROWS: &[(&str, &str, &str)] = &[
    ("Operators", "a b", "both (AND)"),
    ("", "a|b", "either (OR)"),
    ("", "!a", "not"),
    ("", "<a|b> c", "grouping"),
    ("", "\"a b\"", "literal text with spaces or operators"),
    (
        "Wildcards",
        "*.mp3",
        "* any text except \\, ** any text, ? one character; whole name",
    ),
    (
        "Paths",
        "\\downloads\\",
        "text with \\ or / matches the full path",
    ),
    ("", "c:", "on drive C:"),
    (
        "",
        "parent:c:\\users",
        "directly in that folder; location: anywhere below",
    ),
    ("Filters", "ext:jpg;png", "extension in the list"),
    (
        "",
        "size:>1gb  size:10mb..50mb",
        "size; empty tiny small medium large huge gigantic",
    ),
    (
        "",
        "dm:today  dm:>2022  dm:lastweek",
        "date modified; yesterday, thismonth, past3days, july, ytd",
    ),
    ("", "file:  folder:", "files or folders only"),
    ("", "device:phone", "on a device"),
    (
        "",
        "depth:2  len:>40  root:  count:5",
        "parents, name length, top level, limit",
    ),
    (
        "",
        "child:*.jpg  childcount:>10  empty:  dupe:",
        "folders containing a match or by child count, empty folders, repeated names",
    ),
    (
        "Macros",
        "audio: zip: doc: exe: image: video:",
        "common file types",
    ),
    (
        "Modifiers",
        "case: path: regex: ww: whole:",
        "match case, full path, regex, whole words, whole name",
    ),
    (
        "",
        "startwith: endwith: prefix: suffix:",
        "no turns one off; ?case: applies to all",
    ),
    ("Keys", "Ctrl+L / F5", "focus the search box / search again"),
    ("", "↑ ↓  Enter  Ctrl+O", "move, open, open folder"),
    ("", "Ctrl+C  Esc", "copy path, clear"),
];

/// Draws the help window while `open`.
pub fn window(ctx: &egui::Context, open: &mut bool) {
    egui::Window::new("Search syntax")
        .open(open)
        .resizable(true)
        .default_width(620.0)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::Grid::new("help")
                    .num_columns(3)
                    .striped(true)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        for (group, example, meaning) in ROWS {
                            ui.strong(*group);
                            ui.monospace(*example);
                            ui.label(*meaning);
                            ui.end_row();
                        }
                    });
            });
        });
}
