//! Which file a path written in a module leads to, through `mod` lines and
//! `use` re-exports.

use crate::tree::{ModuleId, Tree};

/// Crates that only the `ui` and `app` layers may use.
const UI_CRATES: [&str; 2] = ["egui", "eframe"];
/// Re-exports followed for one path, so two that name each other end.
const MAX_HOPS: usize = 16;

pub enum Target<'a> {
    /// One of the UI crates, by the name written.
    UiCrate(&'a str),
    /// The files a path of ours goes through by re-export, then where it ends.
    Ours(Vec<&'a str>),
    /// Another crate, a local name, or a path already counted at its `use`.
    Other,
}

pub fn resolve<'a>(tree: &'a Tree, from: ModuleId, segments: &'a [String]) -> Target<'a> {
    let Some(head) = segments.first() else {
        return Target::Other;
    };
    if let Some(name) = UI_CRATES.iter().find(|c| *c == head) {
        return Target::UiCrate(name);
    }
    let mut files = Vec::new();
    match walk(tree, from, segments, &mut files, 0) {
        Some(end) => {
            files.push(tree.modules[end].file.as_str());
            Target::Ours(files)
        }
        None => Target::Other,
    }
}

/// The deepest module `segments` reaches from `from`; `None` for a path that
/// is not one of ours.
fn walk<'a>(
    tree: &'a Tree,
    from: ModuleId,
    segments: &[String],
    through: &mut Vec<&'a str>,
    hops: usize,
) -> Option<ModuleId> {
    let head = segments.first()?.as_str();
    let (mut at, mut rest) = match head {
        "crate" => (tree.modules[from].root, &segments[1..]),
        "self" => (from, &segments[1..]),
        "super" => (from, segments),
        // A path down to a module declared here.
        _ if tree.modules[from].children.contains_key(head) => (from, segments),
        _ => return None,
    };
    while rest.first().is_some_and(|s| s == "super") {
        at = tree.modules[at].parent?;
        rest = &rest[1..];
    }
    for name in rest {
        let module = &tree.modules[at];
        if let Some(child) = module.children.get(name) {
            at = *child;
        } else if module.defines.contains(name) || hops >= MAX_HOPS {
            break;
        } else {
            match follow(tree, at, name, through, hops + 1) {
                Some(next) => at = next,
                None => break,
            }
        }
    }
    Some(at)
}

/// Where the `use` that brings `name` into `module` leads: the module that
/// defines it, or the module it is.
fn follow<'a>(
    tree: &'a Tree,
    module: ModuleId,
    name: &str,
    through: &mut Vec<&'a str>,
    hops: usize,
) -> Option<ModuleId> {
    let imports = &tree.modules[module].imports;
    let named = imports.iter().find(|i| i.name.as_deref() == Some(name));
    if let Some(import) = named {
        through.push(tree.modules[module].file.as_str());
        return walk(tree, module, &import.path, through, hops);
    }
    imports
        .iter()
        .filter(|i| i.name.is_none())
        .find_map(|glob| {
            let source = walk(tree, module, &glob.path, &mut Vec::new(), hops)?;
            let found = &tree.modules[source];
            let child = found.children.get(name).copied();
            let next = if let Some(child) = child {
                child
            } else if found.defines.contains(name) {
                source
            } else {
                follow(tree, source, name, through, hops + 1)?
            };
            through.push(tree.modules[module].file.as_str());
            Some(next)
        })
}
