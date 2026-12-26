use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::app_files;
use crate::util::{self, JsonFile};

const FILE: &str = "workspaces.json";
const FIRST_ID: u64 = 1;

/// Opaque identifier for an extra OS window (viewport).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WindowId(pub u64);

#[derive(Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: u64,
    pub name: String,
    pub path: PathBuf,
    pub color: [u8; 3],
    /// If `Some`, this workspace is currently hosted in an extra OS window.
    /// `None` means it lives in the main window.
    #[serde(default)]
    pub host_window_id: Option<WindowId>,
    /// Epoch-millis timestamp of last activation (for switcher sort order).
    #[serde(default)]
    pub last_activated: u64,
}

#[derive(Default, Serialize, Deserialize)]
pub struct WorkspaceStore {
    pub workspaces: Vec<Workspace>,
    /// Ids below this one were given to workspaces that are lost: notes,
    /// windows and tabs may still name them. Absent when none are.
    #[serde(default, skip_serializing_if = "is_first")]
    pub first_id: u64,
    /// The file could not be used at this start.
    #[serde(skip)]
    pub lost: bool,
}

fn is_first(id: &u64) -> bool {
    *id <= FIRST_ID
}

impl WorkspaceStore {
    pub fn load() -> Self {
        match app_files::load(FILE) {
            JsonFile::Read(store) => store,
            JsonFile::Missing => Self::default(),
            JsonFile::Damaged => Self::after_a_loss(),
            JsonFile::Unreadable => {
                // The file is moved away: the next start must not begin at 1.
                let store = Self::after_a_loss();
                store.save();
                store
            }
        }
    }

    /// Which ids were in use isn't known. They were counted up from 1, or
    /// from the time of an earlier loss: the time now is beyond them all.
    fn after_a_loss() -> Self {
        Self {
            workspaces: Vec::new(),
            first_id: util::now_millis(),
            lost: true,
        }
    }

    pub fn save(&self) {
        app_files::save(FILE, self);
    }

    /// The workspace with this id, if it still exists.
    pub fn find(&self, id: u64) -> Option<&Workspace> {
        self.workspaces.iter().find(|w| w.id == id)
    }

    pub fn find_for_path(&self, path: &Path) -> Option<&Workspace> {
        self.workspaces
            .iter()
            .find(|w| util::paths_equal(&w.path, path))
    }

    /// Finds the most specific workspace whose path is a prefix of `cwd`.
    pub fn find_for_cwd(&self, cwd: &Path) -> Option<&Workspace> {
        self.workspaces
            .iter()
            .filter(|w| util::path_starts_with(cwd, &w.path))
            .max_by_key(|w| w.path.components().count())
    }

    pub fn next_id(&self) -> u64 {
        let highest = self.workspaces.iter().map(|w| w.id).max();
        let next = highest.map_or(FIRST_ID, |id| id + 1);
        next.max(self.first_id)
    }

    pub fn is_name_taken(&self, name: &str, exclude_id: Option<u64>) -> bool {
        self.workspaces
            .iter()
            .any(|w| w.name.eq_ignore_ascii_case(name) && exclude_id != Some(w.id))
    }

    /// `base`, or `base 2`, `base 3`, … — the first that no workspace uses.
    pub fn unique_name(&self, base: &str) -> String {
        if !self.is_name_taken(base, None) {
            return base.to_string();
        }
        // Every workspace can take at most one candidate, so one more suffix
        // than there are workspaces is always enough.
        (2..=self.workspaces.len() + 1)
            .map(|n| format!("{base} {n}"))
            .find(|name| !self.is_name_taken(name, None))
            .unwrap_or_else(|| format!("{base} {}", self.workspaces.len() + 2))
    }

    #[allow(dead_code)]
    pub fn is_color_taken(&self, color: [u8; 3], exclude_id: Option<u64>) -> bool {
        self.workspaces
            .iter()
            .any(|w| w.color == color && (exclude_id != Some(w.id)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn make_store(workspaces: Vec<(&str, &str)>) -> WorkspaceStore {
        let workspaces = workspaces
            .into_iter()
            .enumerate()
            .map(|(i, (name, path))| Workspace {
                id: i as u64 + 1,
                name: name.to_string(),
                path: PathBuf::from(path),
                color: [0, 0, 0],
                host_window_id: None,
                last_activated: 0,
            })
            .collect();
        WorkspaceStore {
            workspaces,
            ..Default::default()
        }
    }

    #[test]
    fn test_find_for_path_exact_match() {
        let store = make_store(vec![("A", "/home/user/proj")]);
        let result = store.find_for_path(&PathBuf::from("/home/user/proj"));
        assert!(result.is_some());
        assert_eq!(result.unwrap().name, "A");
    }

    #[test]
    fn test_find_for_path_no_match() {
        let store = make_store(vec![("A", "/home/user/proj")]);
        let result = store.find_for_path(&PathBuf::from("/home/user/other"));
        assert!(result.is_none());
    }

    #[test]
    fn test_find_for_cwd_most_specific_prefix() {
        let store = make_store(vec![
            ("Root", "/home/user"),
            ("Proj", "/home/user/projects/myapp"),
        ]);
        let cwd = PathBuf::from("/home/user/projects/myapp/src");
        let result = store.find_for_cwd(&cwd);
        assert!(result.is_some());
        assert_eq!(result.unwrap().name, "Proj");
    }

    #[test]
    fn find_by_id_only_finds_workspaces_that_exist() {
        let store = make_store(vec![("A", "/a"), ("B", "/b")]);
        assert_eq!(store.find(2).map(|w| w.name.as_str()), Some("B"));
        assert!(store.find(3).is_none());
        assert!(WorkspaceStore::default().find(1).is_none());
    }

    #[test]
    fn test_find_for_cwd_no_match() {
        let store = make_store(vec![("A", "/home/user")]);
        let result = store.find_for_cwd(&PathBuf::from("/tmp/other"));
        assert!(result.is_none());
    }

    #[test]
    fn test_next_id_empty() {
        let store = WorkspaceStore::default();
        assert_eq!(store.next_id(), 1);
    }

    #[test]
    fn test_next_id_with_items() {
        let store = make_store(vec![("A", "/a"), ("B", "/b")]);
        assert_eq!(store.next_id(), 3);
    }

    #[test]
    fn test_next_id_after_deletion() {
        // Simulate: created workspaces 1,2,3 then deleted workspace 2.
        // next_id must return max(1,3)+1 = 4, not len()+1 = 3 (which would collide).
        let mut store = make_store(vec![("A", "/a"), ("B", "/b"), ("C", "/c")]);
        store.workspaces.retain(|w| w.id != 2);
        assert_eq!(store.workspaces.len(), 2);
        assert_eq!(store.next_id(), 4);
    }

    #[test]
    fn test_next_id_after_deletion_keeps_only_highest() {
        // Only the highest-id workspace remains after deleting everything else.
        let mut store = make_store(vec![("A", "/a"), ("B", "/b"), ("C", "/c")]);
        store.workspaces.retain(|w| w.id == 3);
        assert_eq!(store.workspaces.len(), 1);
        assert_eq!(store.next_id(), 4);
    }

    #[test]
    fn test_is_name_taken_exact() {
        let store = make_store(vec![("MyProject", "/a")]);
        assert!(store.is_name_taken("MyProject", None));
        assert!(!store.is_name_taken("Other", None));
    }

    #[test]
    fn test_is_name_taken_case_insensitive() {
        let store = make_store(vec![("MyProject", "/a")]);
        assert!(store.is_name_taken("myproject", None));
        assert!(store.is_name_taken("MYPROJECT", None));
    }

    #[test]
    fn test_is_name_taken_excludes_self() {
        let store = make_store(vec![("MyProject", "/a")]);
        assert!(!store.is_name_taken("MyProject", Some(1)));
        assert!(store.is_name_taken("MyProject", Some(99)));
    }

    #[test]
    fn unique_name_skips_every_taken_suffix() {
        let store = make_store(vec![("app", "/a"), ("App 2", "/b"), ("other", "/c")]);
        assert_eq!(store.unique_name("fresh"), "fresh");
        assert_eq!(store.unique_name("app"), "app 3");
    }

    #[test]
    fn test_is_color_taken() {
        let mut store = WorkspaceStore::default();
        store.workspaces.push(Workspace {
            id: 1,
            name: "A".to_string(),
            path: PathBuf::from("/a"),
            color: [100, 140, 230],
            host_window_id: None,
            last_activated: 0,
        });
        assert!(store.is_color_taken([100, 140, 230], None));
        assert!(!store.is_color_taken([0, 0, 0], None));
        assert!(!store.is_color_taken([100, 140, 230], Some(1)));
    }

    #[test]
    fn after_a_loss_no_id_is_given_twice() {
        let mut store = WorkspaceStore::after_a_loss();
        assert!(store.lost && store.workspaces.is_empty());
        let next = store.next_id();
        assert!(next > 1_000_000_000_000, "beyond any counted up from 1");
        let text = serde_json::to_string(&store).unwrap();
        let again: WorkspaceStore = serde_json::from_str(&text).unwrap();
        assert!(!again.lost, "only at that start");
        assert_eq!(again.next_id(), next, "also when none was made before");
        store.workspaces = make_store(vec![("a", "/a")]).workspaces;
        store.workspaces[0].id = next;
        assert_eq!(store.next_id(), next + 1);
    }

    #[test]
    fn without_a_loss_the_file_is_as_it_was() {
        let text = serde_json::to_string(&WorkspaceStore::default()).unwrap();
        assert_eq!(text, r#"{"workspaces":[]}"#);
    }
}
