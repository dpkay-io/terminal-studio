//! The packages whose sources the rules read: the root, and each under
//! `crates/` once the layers are moved there.

use std::collections::BTreeMap;
use std::path::Path;

const CRATES_FOLDER: &str = "crates";
const SOURCE_FOLDER: &str = "src";
const MANIFEST: &str = "Cargo.toml";
const SOURCE_EXTENSION: &str = "rs";
/// Where a package's programs start, besides `src/bin/*.rs`.
const ROOT_FILES: [&str; 2] = ["lib.rs", "main.rs"];
const PROGRAMS_FOLDER: &str = "bin";

#[derive(Default)]
pub struct Sources {
    /// Every source file by its path from the root, with `/`.
    pub files: BTreeMap<String, String>,
    /// The files each program or library starts from.
    pub roots: Vec<String>,
    /// The manifests under `crates/`, by path.
    pub crate_manifests: Vec<(String, String)>,
}

fn entries(folder: &Path) -> Vec<(String, std::path::PathBuf)> {
    let read = std::fs::read_dir(folder)
        .unwrap_or_else(|why| panic!("cannot read {}: {why}", folder.display()));
    read.map(|entry| {
        let entry = entry.unwrap_or_else(|why| panic!("cannot read an entry: {why}"));
        (
            entry.file_name().to_string_lossy().into_owned(),
            entry.path(),
        )
    })
    .collect()
}

fn read_text(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|why| panic!("cannot read {}: {why}", path.display()))
}

fn read_folder(folder: &Path, name: &str, files: &mut BTreeMap<String, String>) {
    for (entry, path) in entries(folder) {
        let name = format!("{name}/{entry}");
        if path.is_dir() {
            read_folder(&path, &name, files);
        } else if path.extension().is_some_and(|e| e == SOURCE_EXTENSION) {
            files.insert(name, read_text(&path));
        }
    }
}

/// Adds the sources of the package whose folder is `root/package`.
fn add_package(root: &Path, package: &str, sources: &mut Sources) {
    let source = format!("{package}{SOURCE_FOLDER}");
    if !root.join(&source).is_dir() {
        return;
    }
    read_folder(&root.join(&source), &source, &mut sources.files);
    let programs = format!("{source}/{PROGRAMS_FOLDER}/");
    let roots = sources.files.keys().filter(|path| {
        let program = path.strip_prefix(&programs);
        program.is_some_and(|rest| !rest.contains('/'))
            || ROOT_FILES.iter().any(|f| **path == format!("{source}/{f}"))
    });
    let roots: Vec<String> = roots.cloned().collect();
    sources.roots.extend(roots);
}

pub fn read(root: &Path) -> Sources {
    let mut sources = Sources::default();
    add_package(root, "", &mut sources);
    let crates = root.join(CRATES_FOLDER);
    if crates.is_dir() {
        for (name, folder) in entries(&crates) {
            let manifest = folder.join(MANIFEST);
            if !manifest.is_file() {
                continue;
            }
            let package = format!("{CRATES_FOLDER}/{name}/");
            let text = read_text(&manifest);
            sources
                .crate_manifests
                .push((format!("{package}{MANIFEST}"), text));
            add_package(root, &package, &mut sources);
        }
    }
    sources
}

/// Whether `[section]` of a manifest has the line `key = value`.
fn says(manifest: &str, section: &str, entry: &str) -> bool {
    let squeezed = |line: &str| line.split_whitespace().collect::<String>();
    let header = format!("[{section}]");
    manifest
        .lines()
        .map(squeezed)
        .skip_while(|line| *line != header)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .any(|line| line == squeezed(entry))
}

/// A crate that doesn't take the workspace's lints has no function limit.
pub fn lint_problems(root_manifest: &str, crates: &[(String, String)]) -> Vec<String> {
    let mut problems: Vec<String> = crates
        .iter()
        .filter(|(_, text)| !says(text, "lints", "workspace = true"))
        .map(|(path, _)| format!("{path}: add\n  [lints]\n  workspace = true"))
        .collect();
    let limit = "too_many_lines = \"warn\"";
    if !crates.is_empty() && !says(root_manifest, "workspace.lints.clippy", limit) {
        problems.push(format!(
            "Cargo.toml: the crates take their lints from the workspace, so add\n  \
             [workspace.lints.clippy]\n  {limit}\nand in the root package's [lints] say \
             `workspace = true`."
        ));
    }
    problems
}
