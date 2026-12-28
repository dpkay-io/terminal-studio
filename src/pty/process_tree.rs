//! Which processes run under a shell, worked out from a snapshot of all
//! processes (Windows; pure, so it is tested on every system).
//!
//! Windows only tells a process's parent by id, and gives the id of a process
//! that ended to a new one. A system process whose parent ended long ago then
//! looks like the child of the shell that got the parent's id. A real child
//! never started before its parent, so start times tell the two apart.

use std::collections::HashMap;

/// Shells and console hosts: never the program the user runs, but it may be
/// below them.
const SKIP: &[&str] = &[
    "conhost.exe",
    "powershell.exe",
    "pwsh.exe",
    "cmd.exe",
    "wsl.exe",
    // Git's `bin\bash.exe` is a small program that starts the real one.
    "bash.exe",
    "sh.exe",
];

const MAX_TREE_DEPTH: u32 = 5;

pub(super) struct ProcessSnap {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
}

/// All processes by parent. `start_time` gives when a process started, `None`
/// if it can't be known; it is only asked about processes on the way.
pub(super) struct ProcessTree<F> {
    by_parent: HashMap<u32, Vec<ProcessSnap>>,
    start_time: F,
}

impl<F: Fn(u32) -> Option<u64>> ProcessTree<F> {
    pub fn new(processes: Vec<ProcessSnap>, start_time: F) -> Self {
        let mut by_parent: HashMap<u32, Vec<ProcessSnap>> = HashMap::new();
        for process in processes {
            by_parent
                .entry(process.parent_pid)
                .or_default()
                .push(process);
        }
        Self {
            by_parent,
            start_time,
        }
    }

    /// The processes `parent` started. One whose start time can't be read is
    /// left out: the user's own can be, a system process's often can't.
    pub fn children(&self, parent: u32) -> Vec<&ProcessSnap> {
        let Some(named) = self.by_parent.get(&parent) else {
            return Vec::new();
        };
        let Some(parent_start) = (self.start_time)(parent) else {
            return Vec::new();
        };
        named
            .iter()
            .filter(|child| (self.start_time)(child.pid).is_some_and(|start| start >= parent_start))
            .collect()
    }

    /// The program running in the shell `shell_pid`, also below another shell
    /// or console host; `None` at a prompt.
    pub fn foreground_of(&self, shell_pid: u32) -> Option<(u32, String)> {
        self.foreground_below(shell_pid, 0)
    }

    fn foreground_below(&self, parent: u32, depth: u32) -> Option<(u32, String)> {
        if depth > MAX_TREE_DEPTH {
            return None;
        }
        let mut best = None;
        for child in self.children(parent) {
            if SKIP.iter().any(|s| child.name.eq_ignore_ascii_case(s)) {
                if let Some(below) = self.foreground_below(child.pid, depth + 1) {
                    best = Some(below);
                }
            } else {
                best = Some((child.pid, child.name.clone()));
            }
        }
        best
    }

    /// Every process below `pid`, each once.
    pub fn descendants(&self, pid: u32) -> Vec<u32> {
        let mut found = Vec::new();
        let mut stack = vec![pid];
        while let Some(current) = stack.pop() {
            for child in self.children(current) {
                if child.pid != pid && !found.contains(&child.pid) {
                    found.push(child.pid);
                    stack.push(child.pid);
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHELL: u32 = 640;
    const SHELL_START: u64 = 1_000;

    /// `(pid, parent, name, start time)`
    type Process = (u32, u32, &'static str, Option<u64>);

    fn tree(processes: &[Process]) -> ProcessTree<impl Fn(u32) -> Option<u64>> {
        let starts: HashMap<u32, Option<u64>> =
            processes.iter().map(|&(pid, _, _, s)| (pid, s)).collect();
        let snaps = processes
            .iter()
            .map(|&(pid, parent_pid, name, _)| ProcessSnap {
                pid,
                parent_pid,
                name: name.into(),
            })
            .collect();
        ProcessTree::new(snaps, move |pid| starts.get(&pid).copied().flatten())
    }

    const POWERSHELL: Process = (SHELL, 10, "powershell.exe", Some(SHELL_START));

    #[test]
    fn the_program_in_a_shell_is_found() {
        let tree = tree(&[POWERSHELL, (700, SHELL, "vim.exe", Some(2_000))]);
        assert_eq!(tree.foreground_of(SHELL), Some((700, "vim.exe".into())));
    }

    #[test]
    fn a_program_started_in_the_same_instant_counts() {
        let tree = tree(&[POWERSHELL, (700, SHELL, "vim.exe", Some(SHELL_START))]);
        assert_eq!(tree.foreground_of(SHELL), Some((700, "vim.exe".into())));
    }

    /// The bug: the shell got the id of wininit's parent, which ended at boot,
    /// so `& wininit.exe` was saved and typed into the terminal after a restart.
    #[test]
    fn a_process_older_than_the_shell_is_not_its_child() {
        let tree = tree(&[
            POWERSHELL,
            (500, SHELL, "wininit.exe", Some(5)),
            (600, 500, "services.exe", Some(6)),
        ]);
        assert_eq!(tree.foreground_of(SHELL), None);
        assert!(tree.descendants(SHELL).is_empty());
    }

    #[test]
    fn an_older_process_does_not_hide_the_real_program() {
        for order in [[0, 1], [1, 0]] {
            let below = [
                (500, SHELL, "wininit.exe", Some(5)),
                (700, SHELL, "vim.exe", Some(2_000)),
            ];
            let tree = tree(&[POWERSHELL, below[order[0]], below[order[1]]]);
            assert_eq!(tree.foreground_of(SHELL), Some((700, "vim.exe".into())));
        }
    }

    #[test]
    fn an_unknown_start_time_is_not_trusted() {
        let child = tree(&[POWERSHELL, (500, SHELL, "wininit.exe", None)]);
        assert_eq!(child.foreground_of(SHELL), None);
        let shell = tree(&[
            (SHELL, 10, "powershell.exe", None),
            (700, SHELL, "vim.exe", Some(2_000)),
        ]);
        assert_eq!(shell.foreground_of(SHELL), None);
    }

    #[test]
    fn shells_and_console_hosts_are_looked_through() {
        let tree = tree(&[
            POWERSHELL,
            (650, SHELL, "conhost.exe", Some(1_100)),
            (660, SHELL, "CMD.exe", Some(1_200)),
            (700, 660, "node.exe", Some(1_300)),
            // Older than the inner shell whose id it names as its parent.
            (500, 660, "csrss.exe", Some(1_150)),
        ]);
        assert_eq!(tree.foreground_of(SHELL), Some((700, "node.exe".into())));
    }

    /// Git's `bin\bash.exe` starts the real one and waits for it.
    #[test]
    fn git_bash_is_looked_through() {
        const GIT_BASH: Process = (SHELL, 10, "bash.exe", Some(SHELL_START));
        const REAL_BASH: Process = (660, SHELL, "bash.exe", Some(1_100));
        let prompt = tree(&[GIT_BASH, REAL_BASH]);
        assert_eq!(prompt.foreground_of(SHELL), None);
        let busy = tree(&[GIT_BASH, REAL_BASH, (700, 660, "vim.exe", Some(1_200))]);
        assert_eq!(busy.foreground_of(SHELL), Some((700, "vim.exe".into())));
    }

    #[test]
    fn a_shell_at_its_prompt_runs_nothing() {
        let tree = tree(&[POWERSHELL, (650, SHELL, "conhost.exe", Some(1_100))]);
        assert_eq!(tree.foreground_of(SHELL), None);
        assert_eq!(tree.foreground_of(12_345), None, "a shell that has ended");
    }

    #[test]
    fn descendants_are_listed_once_each() {
        let tree = tree(&[
            POWERSHELL,
            (700, SHELL, "claude.exe", Some(1_100)),
            (710, 700, "node.exe", Some(1_200)),
            (500, 700, "wininit.exe", Some(5)),
        ]);
        let mut below = tree.descendants(SHELL);
        below.sort_unstable();
        assert_eq!(below, [700, 710]);
    }

    #[test]
    fn processes_naming_each_other_as_parent_end_the_walk() {
        let tree = tree(&[(1, 2, "a.exe", Some(7)), (2, 1, "b.exe", Some(7))]);
        assert_eq!(tree.descendants(1), [2]);
        assert_eq!(tree.foreground_of(1), Some((2, "b.exe".into())));
    }
}
