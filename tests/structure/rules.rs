//! The rules, over a tree of modules: what breaks each one today.

use std::collections::BTreeMap;

use crate::layers::{Layer, LayerTable};
use crate::resolve::{resolve, Target};
use crate::tree::{SourceFile, Tree};

pub const MAX_PRODUCTION_LINES: usize = 600;

/// One thing over a limit: how big it is, and where to look.
#[derive(Default, Debug)]
pub struct Found {
    pub size: usize,
    pub lines: Vec<usize>,
}

/// By what the list calls it: a file, or `file -> what it uses`.
pub type Violations = BTreeMap<String, Found>;

/// A violation that is only a size.
pub fn sized(size: usize) -> Found {
    Found {
        size,
        lines: Vec::new(),
    }
}

/// The length of every function allowed to be long, by `file function`.
pub fn long_functions(tree: &Tree) -> Violations {
    let mut found = Violations::new();
    for (path, file) in &tree.files {
        for function in &file.facts.long_functions {
            let entry = found.entry(format!("{path} {}", function.name));
            // Two of a name, as under two `cfg`s, count together.
            entry.or_default().size += function.lines;
        }
    }
    found
}

pub fn wide_long_allows(tree: &Tree) -> Vec<String> {
    tree.files
        .iter()
        .filter(|(_, file)| !file.test_only)
        .flat_map(|(path, file)| {
            file.facts.wide_long_allows.iter().map(move |line| {
                format!(
                    "{path}:{line}: allowing long functions here covers more than one. Put the \
                     `#[expect(…)]` on the function."
                )
            })
        })
        .collect()
}

pub fn oversized(tree: &Tree) -> Violations {
    tree.files
        .iter()
        .filter(|(_, file)| !file.test_only)
        .map(|(path, file)| (path, file.facts.production_lines()))
        .filter(|(_, size)| *size > MAX_PRODUCTION_LINES)
        .map(|(path, size)| (path.clone(), sized(size)))
        .collect()
}

pub struct LayerUses {
    /// Files and table rows that don't match each other.
    pub unplaced: Vec<String>,
    pub violations: Violations,
}

pub fn layer_uses(tree: &Tree, table: &LayerTable) -> LayerUses {
    let mut found = LayerUses {
        unplaced: Vec::new(),
        violations: Violations::new(),
    };
    // The layers are folders of the root package until they are crates,
    // which the compiler then keeps apart.
    let root_package = tree
        .files
        .iter()
        .filter(|(path, _)| path.starts_with("src/"));
    for (path, file) in root_package {
        if file.test_only {
            continue;
        }
        match table.of(path) {
            Some(layer) => uses_of_file(tree, table, path, layer, file, &mut found.violations),
            None => found.unplaced.push(format!(
                "{path} has no layer. Add it to tests/structure/layers.rs, \
                 by the table under \"Target structure\" in the design."
            )),
        }
    }
    for row in table.rows() {
        if !tree.files.keys().any(|path| LayerTable::covers(row, path)) {
            found.unplaced.push(format!(
                "tests/structure/layers.rs names {row}, which is gone. Take the line out."
            ));
        }
    }
    found
}

fn uses_of_file(
    tree: &Tree,
    table: &LayerTable,
    path: &str,
    layer: Layer,
    file: &SourceFile,
    violations: &mut Violations,
) {
    for used in &file.facts.paths {
        let target = match resolve(tree, file.modules[used.module], &used.segments) {
            Target::UiCrate(name) if !layer.may_use_ui_crates() => name,
            Target::Ours(files) => match files
                .into_iter()
                .find(|file| table.of(file).is_some_and(|to| !layer.may_use(to)))
            {
                Some(file) => file,
                None => continue,
            },
            _ => continue,
        };
        let entry = violations.entry(format!("{path} -> {target}")).or_default();
        entry.size += 1;
        entry.lines.push(used.line);
    }
}

pub fn blanket_dead_code(tree: &Tree) -> Vec<String> {
    tree.files
        .iter()
        .flat_map(|(path, file)| {
            file.facts.blanket_dead_code.iter().map(move |(line, why)| {
                format!(
                    "{path}:{line}: allowing dead code here {why}. Delete the unused code, \
                     or put `#[expect(dead_code, reason = \"…\")]` on the one item that stays."
                )
            })
        })
        .collect()
}
