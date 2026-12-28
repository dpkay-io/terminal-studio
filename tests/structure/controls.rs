//! Calls that `clippy.toml` forbids, found in the source: an `#[expect]` on a
//! function switches Clippy off for every one of them in it, these don't.

use crate::rules::Violations;
use crate::tree::{ModuleId, SourceFile, Tree};

/// Aliases followed for one path, so two that name each other end.
const MAX_ALIASES: usize = 8;
const UI_CRATES: [&str; 2] = ["egui", "eframe"];
/// Forbidden outright, not counted: a thread the scenarios don't notice, and a
/// colour premultiplied the other way.
const PREMULTIPLIED: &str = "from_rgba_unmultiplied";
const THREADS: &str = "std::thread::";
const SPAWN: &str = "spawn";
const SPAWN_SCOPED: &str = "spawn_scoped";

/// The controls views don't build by hand, read from `clippy.toml`.
#[derive(Default)]
pub struct Banned {
    /// `Type::function`, called as a path.
    functions: Vec<(String, String)>,
    /// Methods of `egui::Ui`.
    methods: Vec<String>,
}

impl Banned {
    /// Every `path = "…"` of `disallowed-methods` has to be of a known kind,
    /// so that a new one is not silently left to Clippy alone.
    pub fn read(clippy_toml: &str) -> Result<Banned, String> {
        let mut banned = Banned::default();
        let paths = clippy_toml
            .lines()
            .filter_map(|line| line.split_once("path = \"")?.1.split_once('"'))
            .map(|(path, _)| path);
        for path in paths {
            let segments: Vec<&str> = path.split("::").collect();
            match segments.as_slice() {
                _ if path.starts_with(THREADS) || path.ends_with(PREMULTIPLIED) => {}
                ["egui", "Ui", method] => banned.methods.push(method.to_string()),
                ["egui", of, function] => {
                    banned
                        .functions
                        .push((of.to_string(), function.to_string()));
                }
                _ => {
                    return Err(format!(
                        "clippy.toml: tests/structure/controls.rs does not know how to find {path}"
                    ))
                }
            }
        }
        Ok(banned)
    }

    fn is_control(&self, path: &[String]) -> bool {
        let [first, .., of, function] = path else {
            return false;
        };
        UI_CRATES.contains(&first.as_str())
            && self.functions.iter().any(|(t, f)| t == of && f == function)
    }
}

/// `segments` as written in `module`, with the `use` that brought in its first
/// name put in place of that name.
fn full_path(tree: &Tree, module: ModuleId, segments: &[String]) -> Vec<String> {
    let mut path = segments.to_vec();
    let at = &tree.modules[module];
    for _ in 0..MAX_ALIASES {
        let Some(head) = path.first() else { break };
        if at.defines.contains(head) || at.children.contains_key(head) {
            break;
        }
        let import = at.imports.iter().find(|i| i.name.as_ref() == Some(head));
        match import {
            // `use egui;` names itself.
            Some(import) if import.path.as_slice() != std::slice::from_ref(head) => {
                path.splice(..1, import.path.iter().cloned());
            }
            Some(_) => break,
            None => {
                // A name a `use egui::*` may have brought in.
                let mut globs = at.imports.iter().filter(|i| i.name.is_none());
                let ui = globs.find(|g| {
                    g.path
                        .first()
                        .is_some_and(|c| UI_CRATES.contains(&c.as_str()))
                });
                if let Some(glob) = ui.filter(|_| !UI_CRATES.contains(&head.as_str())) {
                    path.splice(..0, glob.path.iter().cloned());
                }
                break;
            }
        }
    }
    path
}

/// The full path of everything a file names, with its line.
fn full_paths<'a>(
    tree: &'a Tree,
    file: &'a SourceFile,
) -> impl Iterator<Item = (Vec<String>, usize)> + 'a {
    file.facts.paths.iter().map(move |used| {
        let path = full_path(tree, file.modules[used.module], &used.segments);
        (path, used.line)
    })
}

/// How many raw controls each file builds outside its tests.
pub fn raw_controls(tree: &Tree, banned: &Banned) -> Violations {
    let mut found = Violations::new();
    for (path, file) in tree.files.iter().filter(|(_, file)| !file.test_only) {
        let calls = file.facts.calls.iter();
        let methods = calls
            .filter(|c| banned.methods.contains(&c.name))
            .map(|c| c.line);
        let lines: Vec<usize> = full_paths(tree, file)
            .filter(|(full, _)| banned.is_control(full))
            .map(|(_, line)| line)
            .chain(methods)
            .collect();
        if !lines.is_empty() {
            let entry = found.entry(path.clone()).or_default();
            entry.size = lines.len();
            entry.lines = lines;
        }
    }
    found
}

/// The lines of a file that start a thread the plain way, or premultiply a
/// colour egui's way.
fn outright_lines(tree: &Tree, file: &SourceFile) -> Vec<usize> {
    let forbidden = |full: &[String]| {
        let names: Vec<&str> = full.iter().map(String::as_str).collect();
        match names.as_slice() {
            ["std", "thread", SPAWN] => true,
            [first, .., "Color32", PREMULTIPLIED] => UI_CRATES.contains(first),
            _ => false,
        }
    };
    // `Command::spawn` takes nothing; `Builder` and `Scope` are given the work.
    let started = file
        .facts
        .calls
        .iter()
        .filter(|c| (c.name == SPAWN && c.arguments == 1) || c.name == SPAWN_SCOPED);
    full_paths(tree, file)
        .filter(|(full, _)| forbidden(full))
        .map(|(_, line)| line)
        .chain(started.map(|c| c.line))
        .collect()
}

/// `allowed` names the files that may, each with why.
pub fn outright(tree: &Tree, allowed: &[(&str, &str)]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut used = Vec::new();
    for (path, file) in tree.files.iter().filter(|(_, file)| !file.test_only) {
        let lines = outright_lines(tree, file);
        if lines.is_empty() {
            continue;
        }
        if allowed.iter().any(|(name, _)| name == path) {
            used.push(path.as_str());
        } else {
            problems.push(format!(
                "{path} (line {lines:?}): start threads with util::StartThread (spawn_tracked or \\
                 spawn_worker), and make translucent colours with theme::rgba_unmultiplied."
            ));
        }
    }
    for (name, _) in allowed.iter().filter(|(name, _)| !used.contains(name)) {
        problems.push(format!(
            "tests/structure/allowed.rs allows {name}, which no longer needs it. Take the line out."
        ));
    }
    problems
}
