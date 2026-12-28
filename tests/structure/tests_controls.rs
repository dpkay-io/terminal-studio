//! Raw controls, plain threads and the crates' lints, on made-up input.

use crate::controls::{self, Banned};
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

fn outright_in(text: &str, allowed: &[(&str, &str)]) -> usize {
    controls::outright(&tree(&[(ROOT, text)]), allowed).len()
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
    // A file that stopped needing its line.
    assert_eq!(outright_in(fine, &[(ROOT, "why")]), 1);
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
