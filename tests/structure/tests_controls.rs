//! Raw controls, plain threads and the crates' lints, on made-up input.

use crate::allowed::Allowed;
use crate::controls::{self, Ban, Banned};
use crate::packages;
use crate::tests_rules::{tree, ROOT};

const BANNED: &str = r#"
    { path = "egui::Color32::from_rgba_unmultiplied", reason = "r" },
    { path = "std::thread::spawn", reason = "r" },
    { path = "egui::Button::new", reason = "r" },
    { path = "egui::Color32::from_rgb", reason = "r" },
    { path = "egui::Ui::button", reason = "r" },
"#;

fn controls_in(text: &str) -> usize {
    let banned = Banned::read(BANNED).unwrap_or_else(|why| panic!("{why}"));
    let found = controls::raw_controls(&tree(&[(ROOT, text)]), &banned);
    found.values().map(|f| f.size).sum()
}

#[test]
fn raw_controls_are_counted_however_they_are_named() {
    for (text, count) in [
        (
            "fn f() { egui::Button::new(1); egui::Color32::from_rgb(0, 0, 0); }",
            2,
        ),
        ("use egui::Button; fn f() { Button::new(1) }", 1),
        ("use egui::Button as Plain; fn f() { Plain::new(1) }", 1),
        ("use eframe::egui; fn f() { egui::Button::new(1) }", 1),
        ("use egui::*; fn f() { Button::new(1) }", 1),
        (
            "fn f(ui: &mut egui::Ui) { ui.button(\"a\"); ui.button(\"b\") }",
            2,
        ),
        (
            "fn f(ui: &mut egui::Ui) { row!(ui.button(\"a\"), egui::Button::new(1)) }",
            2,
        ),
        ("use egui::Color32; fn f() { g.map(Color32::from_rgb) }", 1),
    ] {
        assert_eq!(controls_in(text), count, "{text}");
    }
}

#[test]
fn our_own_components_and_test_code_are_no_raw_controls() {
    for text in [
        "struct Button; impl Button { fn new() {} } fn f() { Button::new() }",
        "use crate::Button; pub struct Button2; fn f() { Button::new() }",
        "#[cfg(test)] fn f(ui: &mut egui::Ui) { ui.button(egui::Button::new(1)) }",
        "use egui::Button; fn f(_: Button<'_>) {}",
    ] {
        assert_eq!(controls_in(text), 0, "{text}");
    }
}

#[test]
fn every_banned_path_has_to_be_of_a_known_kind() {
    assert!(Banned::read("{ path = \"egui::Ui::label\" }").is_ok());
    assert!(Banned::read("{ path = \"std::fs::read\" }").is_err());
}

/// The complaints when `allowed` may do either. A file that does only one of
/// the two leaves the other's line unneeded, which is not counted here.
fn outright_in(text: &str, allowed: &[(&str, &str)]) -> usize {
    let lists = Allowed {
        threads: allowed,
        premultiplied: allowed,
    };
    let problems = controls::outright(&tree(&[(ROOT, text)]), &lists);
    let unneeded = |why: &&String| why.contains("tests/structure/allowed.rs");
    problems.iter().filter(|why| !unneeded(why)).count()
}

#[test]
fn plain_threads_and_egui_premultiplying_are_forbidden() {
    for text in [
        "fn f() { std::thread::spawn(g) }",
        "use std::thread; fn f() { thread::spawn(g) }",
        "use std::thread::spawn; fn f() { spawn(g) }",
        "fn f() { std::thread::Builder::new().name(n).spawn(g) }",
        "fn f() { std::thread::scope(|s| { s.spawn(g); }) }",
        "fn f(b: B) { b.spawn_scoped(s, g) }",
        "fn f() { egui::Color32::from_rgba_unmultiplied(0, 0, 0, 0) }",
        "use egui::Color32; fn f() { Color32::from_rgba_unmultiplied(0, 0, 0, 0) }",
    ] {
        assert_eq!(outright_in(text, &[]), 1, "{text}");
        assert_eq!(outright_in(text, &[(ROOT, "why")]), 0, "{text}");
    }
}

#[test]
fn processes_tracked_threads_and_tests_are_not_plain_threads() {
    let fine = "fn f(mut c: std::process::Command) {
                    c.spawn();
                    std::thread::Builder::new().spawn_tracked(t, g);
                    std::thread::sleep(d);
                }
                #[cfg(test)] fn t() { std::thread::spawn(g) }";
    assert_eq!(outright_in(fine, &[]), 0);
    // A file that stopped needing its lines.
    let lists = Allowed {
        threads: &[(ROOT, "why")],
        premultiplied: &[(ROOT, "why")],
    };
    assert_eq!(controls::outright(&tree(&[(ROOT, fine)]), &lists).len(), 2);
}

#[test]
fn a_crate_has_to_take_the_workspace_lints() {
    let root = "[workspace.lints.clippy]\ntoo_many_lines = \"warn\"\n";
    let taken = "[package]\n[lints]\nworkspace = true\n[dependencies]\n";
    let own = "[package]\n[lints.clippy]\nall = \"warn\"\n";
    let krate = |text: &str| vec![("crates/x/Cargo.toml".to_string(), text.to_string())];
    assert!(packages::lint_problems(root, &krate(taken)).is_empty());
    assert_eq!(packages::lint_problems(root, &krate(own)).len(), 1);
    assert_eq!(packages::lint_problems("[package]", &krate(own)).len(), 2);
    assert!(packages::lint_problems("[package]", &[]).is_empty());
}

/// What one file of a made-up app counts: raw controls, and lines of plain
/// threads or premultiplying.
fn counted_in(files: &[(&str, &str)], file: &str) -> (usize, usize) {
    let banned = Banned::read(BANNED).unwrap_or_else(|why| panic!("{why}"));
    let found = tree(files);
    let controls = controls::raw_controls(&found, &banned);
    let outright: usize = [Ban::PlainThread, Ban::Premultiplied]
        .map(|ban| controls::outright_lines(&found, &found.files[file], ban).len())
        .iter()
        .sum();
    (controls.get(file).map_or(0, |f| f.size), outright)
}

const CHILD_CALLS: &str = "fn f() { thread::spawn(g); Button::new(1); }";

#[test]
fn a_child_module_takes_names_from_its_parent() {
    let parent = "use std::thread; use egui::Button; mod b;";
    for child in [
        "use super::*;",
        "use super::{thread, Button};",
        "use super::{thread as thread, Button as Button};",
        "use crate::a::*;",
    ] {
        let child = format!("{child} {CHILD_CALLS}");
        let files = [
            (ROOT, "mod a;"),
            ("src/a.rs", parent),
            ("src/a/b.rs", child.as_str()),
        ];
        assert_eq!(counted_in(&files, "src/a/b.rs"), (1, 1), "{child}");
    }
    let inline =
        format!("use std::thread; use egui::Button; mod m {{ use super::*; {CHILD_CALLS} }}");
    assert_eq!(counted_in(&[(ROOT, &inline)], ROOT), (1, 1));
}

#[test]
fn names_are_followed_through_re_exports_and_more_than_one_step() {
    let child = format!("use super::*; {CHILD_CALLS}");
    let files = [
        (ROOT, "mod a; mod door;"),
        ("src/door.rs", "pub use std::thread; pub use egui::Button;"),
        ("src/a.rs", "use crate::door::*; mod b;"),
        ("src/a/b.rs", child.as_str()),
    ];
    assert_eq!(counted_in(&files, "src/a/b.rs"), (1, 1));
    let renamed = "use crate::door::Plain; fn f() { Plain::new(1) }";
    let files = [
        (ROOT, "mod a; mod door;"),
        ("src/door.rs", "pub use egui::Button as Plain;"),
        ("src/a.rs", renamed),
    ];
    assert_eq!(counted_in(&files, "src/a.rs"), (1, 0));
}

#[test]
fn modules_that_pass_names_to_each_other_end() {
    let files = [
        (ROOT, "mod a; mod b;"),
        (
            "src/a.rs",
            "pub use crate::b::*; fn f() { Button::new(1); Nothing::new() }",
        ),
        ("src/b.rs", "pub use crate::a::*;"),
    ];
    assert_eq!(counted_in(&files, "src/a.rs"), (0, 0));
}

#[test]
fn our_own_names_win_over_a_glob_of_theirs() {
    let child = "use egui::*; use super::*; fn f() { Button::new(1) }";
    let files = [
        (ROOT, "mod a;"),
        ("src/a.rs", "pub struct Button; mod b;"),
        ("src/a/b.rs", child),
    ];
    assert_eq!(counted_in(&files, "src/a/b.rs"), (0, 0));
}

#[test]
fn ui_methods_and_spawns_written_as_paths_count() {
    for (text, counts) in [
        ("fn f() { egui::Ui::button(ui, 1) }", (1, 0)),
        ("use egui::Ui; fn f() { Ui::button(ui, 1) }", (1, 0)),
        ("fn f() { x.map(egui::Ui::button) }", (1, 0)),
        ("fn f() { std::thread::Builder::spawn(b, g) }", (0, 1)),
        (
            "use std::thread::Builder; fn f() { Builder::spawn_scoped(b, s, g) }",
            (0, 1),
        ),
        ("use std::thread::*; fn f() { spawn(g) }", (0, 1)),
        ("use std::*; fn f() { thread::spawn(g) }", (0, 1)),
        ("use egui::*; fn f() { std::thread::spawn(g) }", (0, 1)),
    ] {
        assert_eq!(counted_in(&[(ROOT, text)], ROOT), counts, "{text}");
    }
}

#[test]
fn a_name_that_cannot_be_followed_is_said() {
    let banned = Banned::read(BANNED).unwrap_or_else(|why| panic!("{why}"));
    let said = |text: &str| {
        let files = [
            (ROOT, "mod a; mod made;"),
            ("src/made.rs", "make!();"),
            ("src/a.rs", text),
        ];
        controls::unfollowed(&tree(&files), &banned).len()
    };
    assert_eq!(
        said("use crate::made::Button; fn f() { Button::new(1) }"),
        1
    );
    assert_eq!(
        said("use crate::made::thread; fn f() { thread::spawn(g) }"),
        1
    );
    // Not a name that a ban is about, or one that is found.
    assert_eq!(said("use crate::made::Thing; fn f() { Thing::make() }"), 0);
    assert_eq!(said("fn f() { Button::new(1) }"), 0);
}

#[test]
fn each_ban_is_allowed_for_itself() {
    let thread = "fn f() { std::thread::spawn(g) }";
    let colour = "fn f() { egui::Color32::from_rgba_unmultiplied(0, 0, 0, 0) }";
    let allowed = [(ROOT, "why")];
    for (text, threads, colours, problems) in [
        (thread, &allowed[..], &[][..], 0),
        (colour, &[][..], &allowed[..], 0),
        // Allowed the other one only: refused, and the line is not needed.
        (colour, &allowed[..], &[][..], 2),
        (thread, &[][..], &allowed[..], 2),
    ] {
        let allowed = Allowed {
            threads,
            premultiplied: colours,
        };
        assert_eq!(
            controls::outright(&tree(&[(ROOT, text)]), &allowed).len(),
            problems,
            "{text}"
        );
    }
}
