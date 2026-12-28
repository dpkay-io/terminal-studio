//! Names that are hard to show, in every place that finds a thing by its
//! name: Chinese and Japanese text, and a name far longer than its row.
//! Picking one takes the whole of it, however little of it is drawn.

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(Area::Search, &[("names_of_every_kind", names)])
}

const CJK: &str = "\u{65e5}\u{672c}\u{8a9e}\u{306e}\u{7aef}\u{672b} \u{4e2d}\u{6587}";
/// Its first two characters.
const CJK_QUERY: &str = "\u{65e5}\u{672c}";
const LONG: &str = "a tab with a name so long that no row of any list can show all of it, \
    whichever list it is looked for in, ending in zebra";
const LONG_QUERY: &str = "zebra";
/// This many characters of a file's name fit in any row of the finder.
const NEVER_CUT: usize = 20;

/// Picks from the switcher what its search finds for `query`.
fn switch_to(h: &mut Harness, query: &str, name: &str) {
    h.press_shortcut(AppAction::OpenQuickSwitcher);
    h.type_text("/");
    h.type_text(query);
    h.record(&format!("the switcher, searched for {query}"));
    h.enter();
    assert!(!h.dialog_open("switcher"));
    assert_eq!(h.front(), name);
}

/// Restores what the closed sessions find for `query`.
fn restore(h: &mut Harness, query: &str, name: &str) {
    let tabs = h.probe().panes.len();
    h.press_shortcut(AppAction::ReopenClosedSession);
    h.type_text(query);
    h.record(&format!("the closed sessions, searched for {query}"));
    h.enter();
    h.settle("it again", |p| p.panes.len() == tabs + 1);
    assert_eq!(h.front(), name);
}

/// Opens the file the finder has for `query`.
fn find_file(h: &mut Harness, query: &str, file: &str, inside: &str) {
    h.press_shortcut(AppAction::OpenFileFinder);
    h.type_text(query);
    // A long name is cut, but not this early.
    let start: String = file.chars().take(NEVER_CUT).collect();
    h.settle("the file found", |p| {
        p.texts.iter().any(|t| t.trim().starts_with(&start))
    });
    h.record(&format!("the finder, searched for {query}"));
    h.enter();
    h.settle("it in an editor", |p| p.shows(inside));
    assert_eq!(h.front(), file);
}

fn names(h: &mut Harness) {
    let cjk_file = format!("{CJK_QUERY}\u{8a9e}.txt");
    let long_file = "a file with a name far too long for any row of the finder, \
        which goes on and ends in zebra.txt";
    h.write_file(&format!("alpha/{cjk_file}"), "in the first\n");
    h.write_file(&format!("alpha/{long_file}"), "in the second\n");
    h.start_in_alpha();
    for name in [CJK, LONG] {
        h.open_terminal();
        let session = h.probe().sessions.last().expect("one").id;
        let current = h.name_of(session);
        // Both of the first two tabs have this name: the new one is listed later.
        let row = h.last_in_list(&current);
        h.rename_row(row, name);
        assert_eq!(h.name_of(session), name, "the tab meant was renamed");
    }
    switch_to(h, CJK_QUERY, CJK);
    switch_to(h, LONG_QUERY, LONG);

    for left in [2, 1] {
        h.press_shortcut(AppAction::CloseCurrentPane);
        h.settle("it closed", |p| p.panes.len() == left);
    }
    restore(h, CJK_QUERY, CJK);
    restore(h, LONG_QUERY, LONG);

    // The palette lists commands, none of them by such a name.
    for query in [CJK, LONG] {
        h.press_shortcut(AppAction::CommandPalette);
        h.type_text(query);
        assert_eq!(h.texts("No matching commands").len(), 1);
        h.record(&format!("the palette, given {query}"));
        h.escape();
        assert!(!h.dialog_open("palette"));
    }

    find_file(h, CJK_QUERY, &cjk_file, "in the first");
    find_file(h, LONG_QUERY, long_file, "in the second");
}
