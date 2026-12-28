//! The modules of the whole source tree, from each program's root down
//! through its `mod` lines.

use std::collections::{BTreeMap, HashMap};

use crate::source::{self, FileFacts, Import};

pub type ModuleId = usize;

#[derive(Default)]
pub struct Module {
    pub parent: Option<ModuleId>,
    pub file: String,
    pub children: HashMap<String, ModuleId>,
    pub defines: std::collections::HashSet<String>,
    pub imports: Vec<Import>,
    /// The top of the program it belongs to, where `crate::` starts.
    pub root: ModuleId,
}

pub struct SourceFile {
    pub facts: FileFacts,
    /// The module of each of `facts.modules`.
    pub modules: Vec<ModuleId>,
    pub test_only: bool,
}

#[derive(Default)]
pub struct Tree {
    pub modules: Vec<Module>,
    pub files: BTreeMap<String, SourceFile>,
}

/// Files that hold only tests, whoever declares them.
fn test_only_by_name(path: &str) -> bool {
    const SCENARIOS: &str = "src/app/testkit/scenarios/";
    path.ends_with("/tests.rs") || path.ends_with("_tests.rs") || path.starts_with(SCENARIOS)
}

/// The folder the `mod` lines of a file look in.
fn folder_of_children(file: &str) -> String {
    let (folder, name) = file.rsplit_once('/').unwrap_or(("", file));
    match name {
        "lib.rs" | "main.rs" | "mod.rs" => folder.to_string(),
        _ => file.trim_end_matches(".rs").to_string(),
    }
}

impl Tree {
    pub fn build(files: &BTreeMap<String, String>, roots: &[&str]) -> Result<Tree, String> {
        let mut tree = Tree::default();
        for root in roots {
            if files.contains_key(*root) {
                let id = tree.modules.len();
                tree.load(files, root, None, id, false)?;
            }
        }
        if let Some(lost) = files.keys().find(|path| !tree.files.contains_key(*path)) {
            return Err(format!(
                "{lost}: no `mod` line leads to it, so it is not built. Declare it or delete it."
            ));
        }
        Ok(tree)
    }

    fn load(
        &mut self,
        files: &BTreeMap<String, String>,
        path: &str,
        parent: Option<ModuleId>,
        root: ModuleId,
        test_only: bool,
    ) -> Result<ModuleId, String> {
        let facts =
            source::read(&files[path]).map_err(|why| format!("{path}: cannot be read: {why}"))?;
        let first = self.modules.len();
        for (index, module) in facts.modules.iter().enumerate() {
            let parent = if index == 0 {
                parent
            } else {
                Some(first + module.parent)
            };
            self.modules.push(Module {
                parent,
                file: path.to_string(),
                children: HashMap::new(),
                defines: module.defines.clone(),
                imports: module.imports.clone(),
                root,
            });
            if index > 0 {
                let above = first + module.parent;
                self.modules[above]
                    .children
                    .insert(module.name.clone(), first + index);
            }
        }
        let modules = (first..self.modules.len()).collect();
        let test_only = test_only || test_only_by_name(path);
        for declared in &facts.declared {
            let mut folder = folder_of_children(path);
            let mut inline = Vec::new();
            let mut at = declared.module;
            while at != 0 {
                inline.push(facts.modules[at].name.as_str());
                at = facts.modules[at].parent;
            }
            for name in inline.iter().rev() {
                folder = format!("{folder}/{name}");
            }
            let child = [
                format!("{folder}/{}.rs", declared.name),
                format!("{folder}/{}/mod.rs", declared.name),
            ]
            .into_iter()
            .find(|candidate| files.contains_key(candidate))
            .ok_or_else(|| format!("{path}: no file for `mod {};`", declared.name))?;
            let above = first + declared.module;
            let only = test_only || declared.test_only;
            let id = self.load(files, &child, Some(above), root, only)?;
            self.modules[above]
                .children
                .insert(declared.name.clone(), id);
        }
        self.files.insert(
            path.to_string(),
            SourceFile {
                facts,
                modules,
                test_only,
            },
        );
        Ok(first)
    }
}
