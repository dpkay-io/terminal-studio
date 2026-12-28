//! Limits on how the source is put together, so it can only get better while
//! it is taken apart: how long a file or a function may be, which folders may
//! use which, where controls are built by hand, how threads are started, and
//! that unused code is allowed one item at a time.
//!
//! The lists in `tests/structure/` hold what broke a rule when the rule came
//! in. They may only shrink, and nothing rewrites them: a failure prints the
//! lines to put in and take out.

#[path = "structure/allowed.rs"]
mod allowed;
#[path = "structure/attrs.rs"]
mod attrs;
#[path = "structure/controls.rs"]
mod controls;
#[path = "structure/layers.rs"]
mod layers;
#[path = "structure/lists.rs"]
mod lists;
#[path = "structure/packages.rs"]
mod packages;
#[path = "structure/resolve.rs"]
mod resolve;
#[path = "structure/rules.rs"]
mod rules;
#[path = "structure/source.rs"]
mod source;
#[path = "structure/tests_attrs.rs"]
mod tests_attrs;
#[path = "structure/tests_controls.rs"]
mod tests_controls;
#[path = "structure/tests_rules.rs"]
mod tests_rules;
#[path = "structure/tree.rs"]
mod tree;

use std::path::Path;
use std::sync::OnceLock;

use controls::Banned;
use packages::Sources;
use tree::Tree;

/// The sources of every package, read once for all the tests.
fn sources() -> &'static Sources {
    static SOURCES: OnceLock<Sources> = OnceLock::new();
    SOURCES.get_or_init(|| packages::read(Path::new(env!("CARGO_MANIFEST_DIR"))))
}

fn tree() -> &'static Tree {
    static TREE: OnceLock<Tree> = OnceLock::new();
    TREE.get_or_init(|| {
        let sources = sources();
        let roots: Vec<&str> = sources.roots.iter().map(String::as_str).collect();
        Tree::build(&sources.files, &roots).unwrap_or_else(|why| panic!("{why}"))
    })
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
fn views_build_no_more_controls_by_hand() {
    let banned = Banned::read(include_str!("../clippy.toml")).unwrap_or_else(|why| panic!("{why}"));
    pass_or_say(controls::unfollowed(tree(), &banned));
    pass_or_say(lists::check(
        &lists::RAW_CONTROLS,
        include_str!("structure/raw_controls.txt"),
        &controls::raw_controls(tree(), &banned),
    ));
}

#[test]
fn threads_and_translucent_colours_go_one_way() {
    pass_or_say(controls::outright(tree(), &allowed::ALLOWED));
}

#[test]
fn long_functions_get_no_longer() {
    pass_or_say(rules::wide_long_allows(tree()));
    pass_or_say(lists::check(
        &lists::LONG_FUNCTIONS,
        include_str!("structure/long_functions.txt"),
        &rules::long_functions(tree()),
    ));
}

#[test]
fn dead_code_is_allowed_one_item_at_a_time() {
    pass_or_say(rules::blanket_dead_code(tree()));
}

#[test]
fn every_crate_takes_the_workspace_lints() {
    pass_or_say(packages::lint_problems(
        include_str!("../Cargo.toml"),
        &sources().crate_manifests,
    ));
}
