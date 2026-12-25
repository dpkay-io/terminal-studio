//! Shows where two recordings differ: the changed lines, a few around them,
//! and the step and section they are in.

/// Unchanged lines shown before and after a change.
const AROUND: usize = 2;
/// The most lines shown; the files themselves have the rest.
const SHOWN: usize = 160;
/// Above this many pairs of lines to compare, a change is shown as one
/// block: comparing them all would take longer than reading it.
const PAIRS: usize = 25_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Line<'a> {
    Same(&'a str),
    Old(&'a str),
    New(&'a str),
}

/// `old` and `new` side by side, as text; empty when they are the same.
pub(super) fn explain(old: &str, new: &str) -> String {
    if old == new {
        return String::new();
    }
    let lines = compare(
        &old.lines().collect::<Vec<_>>(),
        &new.lines().collect::<Vec<_>>(),
    );
    let changed: Vec<bool> = lines.iter().map(|l| !matches!(l, Line::Same(_))).collect();
    let shown = |at: usize| {
        let from = at.saturating_sub(AROUND);
        let to = (at + AROUND + 1).min(changed.len());
        changed[from..to].contains(&true)
    };
    let (mut step, mut section) = ("", "");
    let mut said = None;
    let mut out = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let (mark, text) = match *line {
            Line::Same(text) => (' ', text),
            Line::Old(text) => ('-', text),
            Line::New(text) => ('+', text),
        };
        if text.starts_with("== ") {
            (step, section) = (text, "");
        } else if text.starts_with("-- ") {
            section = text;
        }
        if !shown(at) {
            continue;
        }
        if at == 0 || !shown(at - 1) || said != Some((step, section)) {
            out.push(format!("@@ {step} {section}"));
            said = Some((step, section));
        }
        out.push(format!("{mark} {text}"));
    }
    if out.is_empty() {
        return "only the line breaks differ".into();
    }
    let more = out.len().saturating_sub(SHOWN);
    out.truncate(SHOWN);
    if more > 0 {
        out.push(format!("… and {more} more lines"));
    }
    out.join("\n")
}

/// The lines of `old` and `new`, in order, with what each is in.
pub(super) fn compare<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<Line<'a>> {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let (old_rest, new_rest) = (&old[start..], &new[start..]);
    let ends = old_rest.iter().rev().zip(new_rest.iter().rev());
    let end = ends.take_while(|(a, b)| a == b).count();
    let old_middle = &old_rest[..old_rest.len() - end];
    let new_middle = &new_rest[..new_rest.len() - end];

    let mut lines: Vec<Line> = old[..start].iter().map(|l| Line::Same(l)).collect();
    if old_middle.len() * new_middle.len() > PAIRS {
        lines.extend(old_middle.iter().map(|l| Line::Old(l)));
        lines.extend(new_middle.iter().map(|l| Line::New(l)));
    } else {
        lines.extend(longest_common(old_middle, new_middle));
    }
    lines.extend(old[old.len() - end..].iter().map(|l| Line::Same(l)));
    lines
}

/// The fewest changes that make `new` out of `old`.
fn longest_common<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<Line<'a>> {
    let width = new.len() + 1;
    // common[i * width + j]: how many lines old[i..] and new[j..] share.
    let mut common = vec![0u32; (old.len() + 1) * width];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            common[i * width + j] = if old[i] == new[j] {
                common[(i + 1) * width + j + 1] + 1
            } else {
                common[(i + 1) * width + j].max(common[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut lines = Vec::new();
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            lines.push(Line::Same(old[i]));
            (i, j) = (i + 1, j + 1);
        } else if j == new.len()
            || (i < old.len() && common[(i + 1) * width + j] >= common[i * width + j + 1])
        {
            lines.push(Line::Old(old[i]));
            i += 1;
        } else {
            lines.push(Line::New(new[j]));
            j += 1;
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_shown_with_where_it_is() {
        let old = "== 1. start\n-- drawn\na\nb\nc\nd\ne\nf\n-- shell\nls\n";
        let new = "== 1. start\n-- drawn\na\nb\nc\nD\ne\nf\n-- shell\nls\npwd\n";
        assert_eq!(
            explain(old, new),
            "@@ == 1. start -- drawn\n  b\n  c\n- d\n+ D\n  e\n  f\n\
             @@ == 1. start -- shell\n  -- shell\n  ls\n+ pwd"
        );
    }

    #[test]
    fn the_same_text_has_nothing_to_explain() {
        assert_eq!(explain("a\nb\n", "a\nb\n"), "");
        assert_eq!(explain("a\n", "a"), "only the line breaks differ");
    }

    #[test]
    fn a_long_difference_is_cut() {
        let new: String = (0..1000).map(|n| format!("{n}\n")).collect();
        let shown = explain("", &new);
        assert_eq!(shown.lines().count(), SHOWN + 1);
        assert!(shown.ends_with("more lines"));
    }
}
