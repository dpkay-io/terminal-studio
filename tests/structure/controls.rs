//! Calls that `clippy.toml` forbids, found in the source: an `#[expect]` on a
//! function switches Clippy off for every one of them in it, these don't.

use crate::allowed::Allowed;
use crate::resolve::{self, What};
use crate::rules::Violations;
use crate::tree::{SourceFile, Tree};

const UI_CRATES: [&str; 2] = ["egui", "eframe"];
/// Forbidden outright, not counted: a thread the scenarios don't notice, and a
/// colour premultiplied the other way.
const PREMULTIPLIED: &str = "from_rgba_unmultiplied";
const THREADS: &str = "std::thread::";
const SPAWN: &str = "spawn";
const SPAWN_SCOPED: &str = "spawn_scoped";
/// The types of `std::thread` that start one from a path.
const STARTERS: [&str; 2] = ["Builder", "Scope"];
const UI: &str = "Ui";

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
        UI_CRATES.contains(&first.as_str()) && self.names(of, function)
    }

    /// Whether `of::function` is a ban's `Type::function`.
    fn names(&self, of: &str, function: &str) -> bool {
        (of == UI && self.methods.iter().any(|m| m == function))
            || self.functions.iter().any(|(t, f)| t == of && f == function)
    }

    /// Whether a path that ends like this could be one of the banned.
    fn could_be(&self, path: &[String]) -> bool {
        let [.., of, function] = path else {
            return false;
        };
        let starter = of == "thread" || STARTERS.contains(&of.as_str());
        (starter && [SPAWN, SPAWN_SCOPED].contains(&function.as_str()))
            || function == PREMULTIPLIED
            || self.names(of, function)
    }
}

/// Every path a file names, as each thing it may be, with its line.
fn named<'a>(
    tree: &'a Tree,
    file: &'a SourceFile,
) -> impl Iterator<Item = (Vec<What>, usize)> + 'a {
    file.facts.paths.iter().map(move |used| {
        let ends = resolve::ends(tree, file.modules[used.module], &used.segments);
        (ends.into_iter().map(|end| end.what).collect(), used.line)
    })
}

/// The lines naming something of another crate that `banned` is true of.
fn lines_naming<'a>(
    tree: &'a Tree,
    file: &'a SourceFile,
    banned: impl Fn(&[String]) -> bool + 'a,
) -> impl Iterator<Item = usize> + 'a {
    named(tree, file)
        .filter(move |(whats, _)| {
            whats
                .iter()
                .any(|what| matches!(what, What::Theirs(path) if banned(path)))
        })
        .map(|(_, line)| line)
}

/// The files that are built into the app.
fn built(tree: &Tree) -> impl Iterator<Item = (&String, &SourceFile)> {
    tree.files.iter().filter(|(_, file)| !file.test_only)
}

/// How many raw controls each file builds outside its tests.
pub fn raw_controls(tree: &Tree, banned: &Banned) -> Violations {
    let mut found = Violations::new();
    for (path, file) in built(tree) {
        let calls = file.facts.calls.iter();
        let methods = calls
            .filter(|c| banned.methods.contains(&c.name))
            .map(|c| c.line);
        let lines: Vec<usize> = lines_naming(tree, file, |path| banned.is_control(path))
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

/// A name that a ban is about and that can't be followed would be counted as
/// nothing, so it is said instead.
pub fn unfollowed(tree: &Tree, banned: &Banned) -> Vec<String> {
    let mut problems = Vec::new();
    for (path, file) in built(tree) {
        for (whats, line) in named(tree, file) {
            let lost = whats.iter().find_map(|what| match what {
                What::Lost(rest) if banned.could_be(rest) => Some(rest.join("::")),
                _ => None,
            });
            if let Some(lost) = lost {
                problems.push(format!(
                    "{path}:{line}: cannot follow where `{lost}` comes from, so the bans can't \
                     be checked. Name it by a `use` of the crate it is from."
                ));
            }
        }
    }
    problems
}

/// What is forbidden outright.
#[derive(Clone, Copy)]
pub enum Ban {
    PlainThread,
    Premultiplied,
}

impl Ban {
    fn instead(self) -> &'static str {
        match self {
            Ban::PlainThread => {
                "start threads with util::StartThread (spawn_tracked or spawn_worker)"
            }
            Ban::Premultiplied => "make translucent colours with theme::rgba_unmultiplied",
        }
    }

    fn is_path(self, path: &[String]) -> bool {
        let names: Vec<&str> = path.iter().map(String::as_str).collect();
        match (self, names.as_slice()) {
            (Ban::PlainThread, ["std", "thread", SPAWN]) => true,
            (Ban::PlainThread, ["std", "thread", of, SPAWN | SPAWN_SCOPED]) => {
                STARTERS.contains(of)
            }
            (Ban::Premultiplied, [first, .., "Color32", PREMULTIPLIED]) => {
                UI_CRATES.contains(first)
            }
            _ => false,
        }
    }
}

/// The lines of a file that do what `ban` forbids.
pub fn outright_lines(tree: &Tree, file: &SourceFile, ban: Ban) -> Vec<usize> {
    let mut lines: Vec<usize> = lines_naming(tree, file, move |path| ban.is_path(path)).collect();
    if let Ban::PlainThread = ban {
        // `Command::spawn` takes nothing; `Builder` and `Scope` are given the
        // work.
        let started = file.facts.calls.iter();
        let started =
            started.filter(|c| (c.name == SPAWN && c.arguments == 1) || c.name == SPAWN_SCOPED);
        lines.extend(started.map(|c| c.line));
    }
    lines
}

/// `allowed` names, for each ban, the files that may, each with why.
pub fn outright(tree: &Tree, allowed: &Allowed) -> Vec<String> {
    let bans = [
        (Ban::PlainThread, allowed.threads),
        (Ban::Premultiplied, allowed.premultiplied),
    ];
    let mut problems = Vec::new();
    for (ban, allowed) in bans {
        let mut used = Vec::new();
        for (path, file) in built(tree) {
            let lines = outright_lines(tree, file, ban);
            if lines.is_empty() {
                continue;
            }
            if allowed.iter().any(|(name, _)| name == path) {
                used.push(path.as_str());
            } else {
                problems.push(format!("{path} (line {lines:?}): {}.", ban.instead()));
            }
        }
        for (name, _) in allowed.iter().filter(|(name, _)| !used.contains(name)) {
            problems.push(format!(
                "tests/structure/allowed.rs allows {name} to do what it no longer does (\"{}\" \
                 is the rule). Take the line out.",
                ban.instead()
            ));
        }
    }
    problems
}
