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

pub fn oversized(tree: &Tree) -> Violations {
    tree.files
        .iter()
        .filter(|(_, file)| !file.test_only)
        .map(|(path, file)| (path, file.facts.production_lines()))
        .filter(|(_, size)| *size > MAX_PRODUCTION_LINES)
        .map(|(path, size)| {
            let found = Found {
                size,
                lines: Vec::new(),
            };
            (path.clone(), found)
        })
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
    for (path, file) in &tree.files {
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
