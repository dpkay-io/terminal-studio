//! What a path written in a module names, followed through `mod` lines and
//! `use`s of our own: renames, re-exports and globs, however many in a row.

use std::collections::HashSet;

use crate::tree::{ModuleId, Tree};

/// Crates that only the `ui` and `app` layers may use.
const UI_CRATES: [&str; 2] = ["egui", "eframe"];
const CRATE: &str = "crate";
const SELF: &str = "self";
const SUPER: &str = "super";

pub enum Target<'a> {
    /// One of the UI crates, by the name written.
    UiCrate(&'a str),
    /// The files a path of ours goes through by re-export, then where it ends.
    Ours(Vec<&'a str>),
    /// Another crate, a local name, or a path already counted at its `use`.
    Other,
}

/// Where a path may lead. There is more than one only where a glob of
/// another crate leaves open what a name is.
pub struct End<'a> {
    /// The deepest module of ours on the way.
    pub at: ModuleId,
    /// The files whose `use`s passed the name on.
    pub through: Vec<&'a str>,
    pub what: What,
}

pub enum What {
    /// A module of ours, or something one of them defines.
    Ours,
    /// Something of another crate, or a local name, by a full path it may be.
    Theirs(Vec<String>),
    /// What one of our modules should have and can't be seen to: the rest of
    /// the path from there.
    Lost(Vec<String>),
}

impl<'a> End<'a> {
    fn new(at: ModuleId, what: What) -> End<'a> {
        End {
            at,
            through: Vec::new(),
            what,
        }
    }
}

/// Where `segments`, written in `from`, may lead.
pub fn ends<'a>(tree: &'a Tree, from: ModuleId, segments: &[String]) -> Vec<End<'a>> {
    let mut walk = Walk {
        tree,
        under_way: HashSet::new(),
    };
    walk.path(from, segments)
}

/// What the layer rule sees of a path: only one that starts as ours, since a
/// bare name is counted at its `use`.
pub fn resolve<'a>(tree: &'a Tree, from: ModuleId, segments: &'a [String]) -> Target<'a> {
    let Some(head) = segments.first() else {
        return Target::Other;
    };
    if let Some(name) = UI_CRATES.iter().find(|c| *c == head) {
        return Target::UiCrate(name);
    }
    let ours = [CRATE, SELF, SUPER].contains(&head.as_str())
        || tree.modules[from].children.contains_key(head);
    match ends(tree, from, segments).into_iter().next() {
        Some(end) if ours => {
            let mut files = end.through;
            files.push(tree.modules[end.at].file.as_str());
            Target::Ours(files)
        }
        _ => Target::Other,
    }
}

struct Walk<'a> {
    tree: &'a Tree,
    /// The names being looked up, so `use`s that lead to each other end.
    under_way: HashSet<(ModuleId, String)>,
}

impl<'a> Walk<'a> {
    fn path(&mut self, from: ModuleId, segments: &[String]) -> Vec<End<'a>> {
        let Some(head) = segments.first() else {
            return Vec::new();
        };
        match head.as_str() {
            CRATE => self.inside(self.tree.modules[from].root, &segments[1..]),
            SELF => self.inside(from, &segments[1..]),
            SUPER => {
                let (mut at, mut rest) = (from, segments);
                while rest.first().is_some_and(|s| s == SUPER) {
                    let Some(parent) = self.tree.modules[at].parent else {
                        return Vec::new();
                    };
                    (at, rest) = (parent, &rest[1..]);
                }
                self.inside(at, rest)
            }
            _ => {
                let (mut ends, certain) = self.name(from, head, &segments[1..]);
                // It may also be another crate, or nothing a `use` brought in.
                if !certain {
                    ends.push(End::new(from, What::Theirs(segments.to_vec())));
                }
                ends
            }
        }
    }

    /// `segments` looked up in a module of ours.
    fn inside(&mut self, module: ModuleId, segments: &[String]) -> Vec<End<'a>> {
        let Some(first) = segments.first() else {
            return vec![End::new(module, What::Ours)];
        };
        let (ends, _) = self.name(module, first, &segments[1..]);
        if ends.is_empty() {
            return vec![End::new(module, What::Lost(segments.to_vec()))];
        }
        ends
    }

    /// Where `name` of `module` leads, with `rest` after it, and whether the
    /// module has the name for sure (not only perhaps, from a glob).
    fn name(&mut self, module: ModuleId, name: &str, rest: &[String]) -> (Vec<End<'a>>, bool) {
        let at = &self.tree.modules[module];
        if let Some(child) = at.children.get(name) {
            return (self.inside(*child, rest), true);
        }
        if at.defines.contains(name) {
            return (vec![End::new(module, What::Ours)], true);
        }
        let key = (module, name.to_string());
        if !self.under_way.insert(key.clone()) {
            return (Vec::new(), false);
        }
        let named = at
            .imports
            .iter()
            .filter(|i| i.name.as_deref() == Some(name));
        let mut ends = Vec::new();
        let mut certain = false;
        for import in named {
            certain = true;
            let path = [import.path.as_slice(), rest].concat();
            // `use egui;` names itself.
            if import.path == [name] {
                ends.push(End::new(module, What::Theirs(path)));
            } else {
                ends.extend(self.passed_on(module, |walk| walk.path(module, &path)));
            }
        }
        if !certain {
            (ends, certain) = self.glob(module, name, rest);
        }
        self.under_way.remove(&key);
        (ends, certain)
    }

    /// `name` as the `*` imports of `module` may bring it in. One of ours that
    /// has it wins over any that only might.
    fn glob(&mut self, module: ModuleId, name: &str, rest: &[String]) -> (Vec<End<'a>>, bool) {
        let (mut sure, mut perhaps) = (Vec::new(), Vec::new());
        let imports = &self.tree.modules[module].imports;
        for glob in imports.iter().filter(|i| i.name.is_none()) {
            for source in self.path(module, &glob.path) {
                match source.what {
                    What::Theirs(mut path) => {
                        path.push(name.to_string());
                        path.extend_from_slice(rest);
                        perhaps.push(End::new(module, What::Theirs(path)));
                    }
                    // `at` is the module globbed only when the glob names one.
                    What::Ours => {
                        let mut certain = false;
                        let found = self.passed_on(module, |walk| {
                            let found = walk.name(source.at, name, rest);
                            certain = found.1;
                            found.0
                        });
                        if certain {
                            sure.extend(found);
                        } else {
                            perhaps.extend(found);
                        }
                    }
                    What::Lost(_) => {}
                }
            }
        }
        if sure.is_empty() {
            (perhaps, false)
        } else {
            (sure, true)
        }
    }

    /// The ends `find` gives, noting that `module`'s `use` led to them.
    fn passed_on(
        &mut self,
        module: ModuleId,
        find: impl FnOnce(&mut Self) -> Vec<End<'a>>,
    ) -> Vec<End<'a>> {
        let mut ends = find(self);
        for end in &mut ends {
            end.through.push(self.tree.modules[module].file.as_str());
        }
        ends
    }
}
