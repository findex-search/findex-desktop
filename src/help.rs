//! The search syntax cheat sheet (findex Query Syntax, Everything-compatible).

use slint::{ModelRc, VecModel};

use crate::HelpRow;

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
    (
        "Keys",
        "Ctrl+L  /",
        "focus the search box (/ from the results)",
    ),
    ("", "F5", "search again"),
    (
        "",
        "↑ ↓  PgUp PgDn  Enter",
        "move through the results, open",
    ),
    (
        "",
        "Ctrl+O  Ctrl+C",
        "open the containing folder, copy the path",
    ),
    ("", "Esc", "clear the search box; close a window"),
    (
        "Mouse",
        "double-click  right-click",
        "open; more actions (copy, download, …)",
    ),
    (
        "",
        "right-click a column header",
        "choose columns; drag a header edge to resize",
    ),
];

/// The cheat sheet rows for the help window.
#[must_use]
pub fn rows() -> ModelRc<HelpRow> {
    let rows: Vec<HelpRow> = ROWS
        .iter()
        .map(|(group, example, meaning)| HelpRow {
            group: (*group).into(),
            example: (*example).into(),
            meaning: (*meaning).into(),
        })
        .collect();
    ModelRc::new(VecModel::from(rows))
}
