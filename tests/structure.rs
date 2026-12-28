//! Limits on how the source is put together, so it can only get better while
//! it is taken apart: how long a file may be, which folders may use which, and
//! that unused code is allowed one item at a time.
//!
//! The two lists in `tests/structure/` hold what broke a rule when the rule
//! came in. They may only shrink, and nothing rewrites them: a failure prints
//! the lines to put in and take out.

#[path = "structure/layers.rs"]
mod layers;
#[path = "structure/lists.rs"]
mod lists;
#[path = "structure/resolve.rs"]
mod resolve;
#[path = "structure/rules.rs"]
mod rules;
#[path = "structure/rules_tests.rs"]
mod rules_tests;
#[path = "structure/source.rs"]
mod source;
#[path = "structure/tree.rs"]
mod tree;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

use tree::Tree;

/// The programs `src/` is built into: each starts a tree of modules.
const CRATE_ROOTS: [&str; 2] = ["src/lib.rs", "src/main.rs"];
const SOURCE_FOLDER: &str = "src";
const SOURCE_EXTENSION: &str = "rs";

/// `src/`, read once for all the tests.
fn tree() -> &'static Tree {
    static TREE: OnceLock<Tree> = OnceLock::new();
    TREE.get_or_init(|| {
        let mut files = BTreeMap::new();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        read_sources(root, SOURCE_FOLDER, &mut files);
        Tree::build(&files, &CRATE_ROOTS).unwrap_or_else(|why| panic!("{why}"))
    })
}

/// Every source file under `folder`, by its path from the root with `/`.
fn read_sources(root: &Path, folder: &str, files: &mut BTreeMap<String, String>) {
    let entries = std::fs::read_dir(root.join(folder))
        .unwrap_or_else(|why| panic!("cannot read the folder {folder}: {why}"));
    for entry in entries {
        let entry = entry.unwrap_or_else(|why| panic!("cannot read in {folder}: {why}"));
        let path = format!("{folder}/{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            read_sources(root, &path, files);
        } else if entry
            .path()
            .extension()
            .is_some_and(|e| e == SOURCE_EXTENSION)
        {
            let text = std::fs::read_to_string(entry.path())
                .unwrap_or_else(|why| panic!("cannot read {path}: {why}"));
            files.insert(path, text);
        }
    }
}

fn pass_or_say(problems: Vec<String>) {
    assert!(problems.is_empty(), "\n\n{}\n\n", problems.join("\n\n"));
}

#[test]
fn files_stay_under_600_production_lines() {
    pass_or_say(lists::check(
        &lists::OVERSIZED,
        include_str!("structure/oversized.txt"),
        &rules::oversized(tree()),
    ));
}

#[test]
fn folders_only_use_allowed_layers() {
    let found = rules::layer_uses(tree(), &layers::TABLE);
    pass_or_say(found.unplaced);
    pass_or_say(lists::check(
        &lists::LAYERS,
        include_str!("structure/layers.txt"),
        &found.violations,
    ));
}

#[test]
fn dead_code_is_allowed_one_item_at_a_time() {
    pass_or_say(rules::blanket_dead_code(tree()));
}
