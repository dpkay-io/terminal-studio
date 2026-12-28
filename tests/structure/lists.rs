//! The checked-in lists of what breaks a rule today, and how they are held to
//! it: they may only shrink.

use std::collections::BTreeMap;

use crate::rules::{Found, Violations};

/// What one list is about, for its failures.
pub struct List {
    pub file: &'static str,
    /// What the size of an entry counts.
    counts: &'static str,
    /// What to do instead of adding to the list.
    fix: &'static str,
}

pub const OVERSIZED: List = List {
    file: "tests/structure/oversized.txt",
    counts: "production lines",
    fix: "A file may have 600 production lines. Move code into a file of its own.",
};

pub const LAYERS: List = List {
    file: "tests/structure/layers.txt",
    counts: "uses",
    fix: "core uses nothing of ours, terminal only core, ui nothing of ours, and neither \
          core nor terminal uses egui. Pass in what is needed, or move the code to its layer.",
};

pub const RAW_CONTROLS: List = List {
    file: "tests/structure/raw_controls.txt",
    counts: "raw controls",
    fix: "Build it with a component of ui_kit or a colour of the theme. Only ui_kit and the \
          theme may add one, for a component, and the commit says so.",
};

pub const LONG_FUNCTIONS: List = List {
    file: "tests/structure/long_functions.txt",
    counts: "lines of code",
    fix: "A function may have 100 lines, and one that had more may not grow. Move a part of it \
          into a function of its own.",
};

/// When an entry may be put in or raised, after what to do instead.
const EXCEPT: &str = "Otherwise only two things may: code that moves takes its entry to the new \
                      name, while the list's total does not rise; and a merge from master, \
                      which says so in its commit.";

const COMMENT: char = '#';

/// `name size` lines, sorted, after the comment at the top.
fn parse(list: &List, text: &str) -> Result<BTreeMap<String, usize>, String> {
    let mut entries = BTreeMap::new();
    let mut last = String::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with(COMMENT) && !l.is_empty())
    {
        let entry = line
            .rsplit_once(' ')
            .and_then(|(name, size)| Some((name, size.parse::<usize>().ok()?)));
        let Some((name, size)) = entry else {
            return Err(format!("{}: not `name size`: {line}", list.file));
        };
        if name <= last.as_str() {
            return Err(format!(
                "{}: entries are sorted and named once; move or drop: {line}",
                list.file
            ));
        }
        last = name.to_string();
        entries.insert(last.clone(), size);
    }
    Ok(entries)
}

fn at(found: &Found) -> String {
    match found.lines.as_slice() {
        [] => String::new(),
        lines => format!(
            " (line {})",
            lines
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// What is wrong between a list and what was found, each with the lines to put
/// in and take out.
pub fn check(list: &List, text: &str, found: &Violations) -> Vec<String> {
    let listed = match parse(list, text) {
        Ok(listed) => listed,
        Err(why) => return vec![why],
    };
    let List { file, counts, fix } = list;
    let mut problems = Vec::new();
    for (name, now) in found {
        let size = now.size;
        let place = at(now);
        match listed.get(name) {
            None => problems.push(format!(
                "New: {name} has {size} {counts}{place}. {fix}\n  {EXCEPT} In {file}:\n  \
                 + {name} {size}"
            )),
            Some(&before) if size > before => problems.push(format!(
                "Grew: {name} from {before} to {size} {counts}{place}. {fix}\n  {EXCEPT} In \
                 {file}:\n  - {name} {before}\n  + {name} {size}"
            )),
            Some(&before) if size < before => problems.push(format!(
                "Shrank: {name}, well done. Lower it in {file}:\n  - {name} {before}\n  + {name} \
                 {size}"
            )),
            Some(_) => {}
        }
    }
    for (name, before) in listed.iter().filter(|(name, _)| !found.contains_key(*name)) {
        problems.push(format!(
            "Fixed or gone: {name}. Take it out of {file}:\n  - {name} {before}"
        ));
    }
    problems
}
