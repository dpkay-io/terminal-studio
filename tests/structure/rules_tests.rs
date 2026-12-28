//! The rules on small made-up source trees.

use std::collections::BTreeMap;

use crate::layers::{Layer, LayerTable, TABLE};
use crate::lists::{self, LAYERS, OVERSIZED};
use crate::rules::{self, Found, Violations, MAX_PRODUCTION_LINES};
use crate::tree::Tree;

const ROOT: &str = "src/lib.rs";
const CORE_FILE: &str = "src/low.rs";
const TERMINAL_FILE: &str = "src/term.rs";
const APP_FILE: &str = "src/high.rs";

const MADE_UP: LayerTable = LayerTable {
    layers: &[
        (Layer::Core, &[CORE_FILE, "src/low/"]),
        (Layer::Terminal, &[TERMINAL_FILE]),
        (Layer::Ui, &["src/look.rs"]),
        (Layer::App, &[ROOT, APP_FILE, "src/high/"]),
    ],
};

fn tree(files: &[(&str, &str)]) -> Tree {
    let files: BTreeMap<String, String> = files
        .iter()
        .map(|(path, text)| (path.to_string(), text.to_string()))
        .collect();
    Tree::build(&files, &[ROOT]).unwrap_or_else(|why| panic!("{why}"))
}

/// The layer violations of a made-up app: each as `list entry` and size.
fn crossings(low: &str, term: &str, high: &str) -> Vec<(String, usize)> {
    let tree = tree(&[
        (
            ROOT,
            "mod low; mod term; mod high; mod look; pub const NAME: u8 = 1;",
        ),
        (CORE_FILE, low),
        (TERMINAL_FILE, term),
        (APP_FILE, high),
        ("src/look.rs", ""),
    ]);
    let found = rules::layer_uses(&tree, &MADE_UP);
    // The table's folders may be empty here; every file has to be in it.
    let unplaced: Vec<_> = found
        .unplaced
        .iter()
        .filter(|why| why.contains("has no layer"))
        .collect();
    assert_eq!(unplaced, Vec::<&String>::new());
    let sizes = found.violations.into_iter();
    sizes.map(|(name, found)| (name, found.size)).collect()
}

fn crossing(name: &str, size: usize) -> Vec<(String, usize)> {
    vec![(name.to_string(), size)]
}

const HIGH: &str = "pub struct Thing; pub fn make() {}";

#[test]
fn a_use_of_a_higher_layer_is_found() {
    let low = "use crate::high::Thing;";
    assert_eq!(
        crossings(low, "", HIGH),
        crossing("src/low.rs -> src/high.rs", 1)
    );
}

#[test]
fn a_path_in_place_counts_like_a_use_and_each_time() {
    let low = "fn f() { crate::high::make(); super::high::make() }";
    assert_eq!(
        crossings(low, "", HIGH),
        crossing("src/low.rs -> src/high.rs", 2)
    );
}

#[test]
fn a_path_inside_a_macro_is_found() {
    let low = "fn f() { assert_eq!(crate::high::make(), ()); }";
    assert_eq!(
        crossings(low, "", HIGH),
        crossing("src/low.rs -> src/high.rs", 1)
    );
}

#[test]
fn an_item_of_the_root_belongs_to_the_app() {
    let low = "fn f() -> u8 { crate::NAME }";
    assert_eq!(
        crossings(low, "", ""),
        crossing("src/low.rs -> src/lib.rs", 1)
    );
}

#[test]
fn terminal_may_use_core_and_the_app_may_use_all() {
    let term = "use crate::low::Low;";
    let high = "use crate::{low::Low, term, look}; use egui::Ui;";
    assert_eq!(crossings("pub struct Low;", term, high), []);
}

#[test]
fn core_may_not_use_terminal_nor_ui() {
    let low = "use crate::{term, look};";
    let expected = [
        ("src/low.rs -> src/look.rs".to_string(), 1),
        ("src/low.rs -> src/term.rs".to_string(), 1),
    ];
    assert_eq!(crossings(low, "", ""), expected);
}

#[test]
fn egui_and_eframe_are_not_for_core_or_terminal() {
    let low = "use egui::Context; fn f(_: &::egui::Ui) {}";
    let term = "fn f() { log!(\"{}\", eframe::APP_KEY) }";
    let expected = [
        ("src/low.rs -> egui".to_string(), 2),
        ("src/term.rs -> eframe".to_string(), 1),
    ];
    assert_eq!(crossings(low, term, ""), expected);
}

#[test]
fn a_re_export_does_not_hide_where_a_path_leads() {
    // `low` reaches the app's type through a name the root passes on.
    let tree = tree(&[
        (
            ROOT,
            "mod low; mod high; pub use high::Thing; pub use high::*;",
        ),
        (CORE_FILE, "use crate::Thing; fn f() { crate::make() }"),
        (APP_FILE, HIGH),
    ]);
    let found = rules::layer_uses(&tree, &MADE_UP).violations;
    assert_eq!(
        found.keys().collect::<Vec<_>>(),
        ["src/low.rs -> src/lib.rs"]
    );
    assert_eq!(found.values().map(|f| f.size).sum::<usize>(), 2);
}

#[test]
fn a_re_export_in_an_allowed_file_leads_on_to_the_one_it_passes_on() {
    let tree = tree(&[
        (ROOT, "mod low; mod high;"),
        (CORE_FILE, "pub mod door; fn f() { door::open::make() }"),
        ("src/low/door.rs", "pub use crate::high::deep as open;"),
        (APP_FILE, "pub mod deep;"),
        ("src/high/deep.rs", "pub fn make() {}"),
    ]);
    let found = rules::layer_uses(&tree, &MADE_UP).violations;
    let names: Vec<_> = found.keys().map(String::as_str).collect();
    let door = "src/low/door.rs -> src/high/deep.rs";
    assert_eq!(names, ["src/low.rs -> src/high/deep.rs", door]);
}

#[test]
fn test_code_uses_and_counts_nothing() {
    let low = "
        #[cfg(test)]
        use crate::high::Thing;
        fn f() {
            #[cfg(all(test, unix))]
            crate::high::make();
        }
        #[cfg(test)]
        mod tests {
            use egui::Ui;
        }
    ";
    assert_eq!(crossings(low, "", HIGH), []);
}

#[test]
fn code_for_tests_or_a_feature_is_production_code() {
    let low = "#[cfg(any(test, feature = \"testkit\"))] use crate::high::Thing;";
    assert_eq!(crossings(low, "", HIGH).len(), 1);
}

#[test]
fn a_folder_named_in_pub_is_not_a_use() {
    assert_eq!(crossings("pub(in crate::high) fn f() {}", "", ""), []);
}

#[test]
fn a_file_without_a_layer_and_a_row_without_a_file_are_said() {
    let tree = tree(&[(ROOT, "mod newcomer;"), ("src/newcomer.rs", "")]);
    let said = rules::layer_uses(&tree, &MADE_UP).unplaced.join("\n");
    assert!(
        said.contains("src/newcomer.rs has no layer. Add it to"),
        "{said}"
    );
    assert!(said.contains("names src/low.rs, which is gone"), "{said}");
}

#[test]
fn the_real_table_gives_no_file_two_layers() {
    let rows: Vec<&str> = TABLE.rows().collect();
    for (index, row) in rows.iter().enumerate() {
        let twice = rows
            .iter()
            .enumerate()
            .find(|(other, earlier)| *other != index && LayerTable::covers(earlier, row));
        assert_eq!(twice, None, "{row} is covered twice");
    }
}

#[test]
fn a_file_no_mod_line_leads_to_is_refused() {
    let files = BTreeMap::from([
        (ROOT.to_string(), String::new()),
        ("src/lost.rs".to_string(), String::new()),
    ]);
    let why = Tree::build(&files, &[ROOT]).err().unwrap_or_default();
    assert!(why.starts_with("src/lost.rs: no `mod` line"), "{why}");
}

fn lines(count: usize) -> String {
    "// .\n".repeat(count)
}

#[test]
fn only_production_lines_count_towards_the_limit() {
    let at_limit = format!(
        "{}#[cfg(test)]\nmod tests {{\n{}}}\n",
        lines(MAX_PRODUCTION_LINES),
        lines(MAX_PRODUCTION_LINES)
    );
    let over = lines(MAX_PRODUCTION_LINES + 1);
    let tree = tree(&[
        (ROOT, "mod low; mod high; #[cfg(test)] mod term;"),
        (CORE_FILE, &at_limit),
        (APP_FILE, &over),
        // Declared for tests only, so none of it counts.
        (TERMINAL_FILE, &over),
    ]);
    let found = rules::oversized(&tree);
    assert_eq!(found.keys().collect::<Vec<_>>(), [APP_FILE]);
    assert_eq!(found[APP_FILE].size, MAX_PRODUCTION_LINES + 1);
}

fn sizes(entries: &[(&str, usize)]) -> Violations {
    let found = |size| Found {
        size,
        lines: Vec::new(),
    };
    entries
        .iter()
        .map(|(name, size)| (name.to_string(), found(*size)))
        .collect()
}

/// The failures of a list that names `a` with 700 lines, against `found`.
fn against_list(found: &[(&str, usize)]) -> String {
    lists::check(&OVERSIZED, "# rule\na 700\n", &sizes(found)).join("\n")
}

#[test]
fn a_list_that_matches_says_nothing() {
    assert_eq!(against_list(&[("a", 700)]), "");
}

#[test]
fn a_grown_entry_fails_and_says_what_to_do() {
    let said = against_list(&[("a", 701)]);
    assert!(
        said.contains("Grew: a from 700 to 701 production lines"),
        "{said}"
    );
    assert!(said.contains("Move code into a file of its own"), "{said}");
    assert!(said.contains("- a 700\n  + a 701"), "{said}");
}

#[test]
fn a_shrunk_entry_prints_the_lines_to_change() {
    let said = against_list(&[("a", 650)]);
    assert!(said.contains("Shrank: a"), "{said}");
    assert!(said.ends_with("- a 700\n  + a 650"), "{said}");
}

#[test]
fn an_entry_for_what_is_gone_or_fixed_is_to_be_taken_out() {
    let said = against_list(&[]);
    assert!(said.contains("Fixed or gone: a. Take it out of"), "{said}");
    assert!(said.ends_with("- a 700"), "{said}");
}

#[test]
fn a_new_violation_fails_with_where_it_is() {
    let mut found = sizes(&[("a -> b", 1)]);
    found.values_mut().for_each(|f| f.lines = vec![7]);
    let said = lists::check(&LAYERS, "", &found).join("\n");
    assert!(said.contains("New: a -> b has 1 uses (line 7)."), "{said}");
    assert!(said.contains("core uses nothing of ours"), "{said}");
    assert!(said.contains("+ a -> b 1"), "{said}");
}

#[test]
fn a_list_out_of_order_or_malformed_is_refused() {
    for text in ["b 1\na 1\n", "a 1\na 1\n", "a\n", "a many\n"] {
        let said = lists::check(&OVERSIZED, text, &Violations::new());
        assert_eq!(said.len(), 1, "{text:?}");
        assert!(said[0].contains(OVERSIZED.file), "{said:?}");
    }
}

/// How many `allow(dead_code)` complaints the text of one file gets.
fn dead_code_complaints(text: &str) -> usize {
    rules::blanket_dead_code(&tree(&[(ROOT, text)])).len()
}

#[test]
fn dead_code_may_be_allowed_on_one_item_with_a_reason() {
    let fine = "
        #[expect(dead_code, reason = \"r\")]
        fn f() {}
        enum E {
            #[cfg_attr(unix, allow(dead_code, reason = \"r\"))]
            V,
        }
    ";
    assert_eq!(dead_code_complaints(fine), 0);
    let system = "#![cfg_attr(unix, allow(dead_code, reason = \"r\"))]";
    assert_eq!(dead_code_complaints(system), 0);
}

#[test]
fn dead_code_allowed_widely_or_without_a_reason_is_refused() {
    for text in [
        "#![allow(dead_code, reason = \"r\")]",
        "#[allow(dead_code, reason = \"r\")] mod m {}",
        "#[expect(dead_code, reason = \"r\")] impl u8 {}",
        "#[allow(dead_code)] fn f() {}",
        "struct S { #[allow(dead_code)] a: u8 }",
        "impl S { #[allow(dead_code)] fn f() {} }",
    ] {
        assert_eq!(dead_code_complaints(text), 1, "{text}");
    }
}
