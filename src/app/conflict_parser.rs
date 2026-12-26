#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    Ours,
    Theirs,
    Both,
}

/// One line of the file together with its line ending, so that a file is
/// written back byte for byte except where a choice changed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line(String);

impl Line {
    /// The line without its ending, as it is shown.
    pub fn text(&self) -> &str {
        match self.0.strip_suffix('\n') {
            Some(line) => line.strip_suffix('\r').unwrap_or(line),
            None => &self.0,
        }
    }
}

/// The lines git put around a conflict's two sides. Written back as they
/// were while the conflict is unresolved, and dropped once it is.
#[derive(Debug, Clone)]
pub struct Markers {
    open: Line,
    /// With `merge.conflictStyle = diff3` or `zdiff3`: the `|||||||` line and
    /// the text both sides started from.
    base: Vec<Line>,
    separator: Line,
    close: Line,
}

#[derive(Debug, Clone)]
pub enum ConflictBlock {
    Context {
        lines: Vec<Line>,
    },
    Conflict {
        index: usize,
        ours_lines: Vec<Line>,
        theirs_lines: Vec<Line>,
        ours_label: String,
        theirs_label: String,
        markers: Markers,
        resolved: Option<Resolution>,
    },
}

#[derive(Debug, Clone)]
pub struct ConflictFile {
    pub blocks: Vec<ConflictBlock>,
    pub total_conflicts: usize,
    /// Conflicts whose sides can't be told apart. They stand in the context.
    pub unclear: usize,
}

/// How many times git repeats a marker's character, unless the file's
/// `conflict-marker-size` attribute says more. A conflict inside a `diff3`
/// base repeats it more often: that one is text of the base.
const MARKER_LEN: usize = 7;
const OPEN: char = '<';
const BASE: char = '|';
const SEPARATOR: char = '=';
const CLOSE: char = '>';

/// Parse a file's content for git conflict markers, returning a structured
/// `ConflictFile` with alternating `Context` and `Conflict` blocks.
///
/// Marker format:
/// ```text
/// <<<<<<< ours_label
/// ... ours lines ...
/// ||||||| base_label      (only with the diff3 styles)
/// ... base lines ...
/// =======
/// ... theirs lines ...
/// >>>>>>> theirs_label
/// ```
///
/// Malformed conflicts (missing `=======` or `>>>>>>>` before the next
/// `<<<<<<<` or end-of-file) are treated as plain context lines. So are those
/// in which it is unclear which line is the `|||||||`, the `=======` or the
/// `>>>>>>>` (a heading underlined with seven `=`): a wrong guess would drop text of the
/// side that was chosen. They are counted in `unclear`.
pub fn parse_conflict_file(content: &str) -> ConflictFile {
    let lines: Vec<Line> = content
        .split_inclusive('\n')
        .map(|line| Line(line.to_string()))
        .collect();

    let marker_len = marker_len_of(&lines);

    let mut blocks: Vec<ConflictBlock> = Vec::new();
    let mut total_conflicts: usize = 0;
    let mut unclear: usize = 0;
    let mut i = 0;
    while i < lines.len() {
        match parse_conflict(&lines, i, total_conflicts, marker_len) {
            Some((Some(conflict), next)) => {
                blocks.push(conflict);
                total_conflicts += 1;
                i = next;
            }
            Some((None, next)) => {
                for line in &lines[i..next] {
                    push_context_line(&mut blocks, line);
                }
                unclear += 1;
                i = next;
            }
            None => {
                push_context_line(&mut blocks, &lines[i]);
                i += 1;
            }
        }
    }

    ConflictFile {
        blocks,
        total_conflicts,
        unclear,
    }
}

/// Whether `content` still has conflicts in it, clear or not.
pub fn has_conflicts(content: &str) -> bool {
    let file = parse_conflict_file(content);
    file.total_conflicts + file.unclear > 0
}

// ── helpers ──────────────────────────────────────────────────────────────────

/// How long this file's markers are: the usual length if a conflict has it,
/// else that of the first conflict with longer ones.
fn marker_len_of(lines: &[Line]) -> usize {
    let conflict_lens = || {
        lines.iter().enumerate().filter_map(|(i, line)| {
            let len = repeats(line, OPEN);
            (len >= MARKER_LEN && parse_conflict(lines, i, 0, len).is_some()).then_some(len)
        })
    };
    conflict_lens()
        .find(|len| *len == MARKER_LEN)
        .or_else(|| conflict_lens().next())
        .unwrap_or(MARKER_LEN)
}

/// How many times `line` repeats `mark` at its start.
fn repeats(line: &Line, mark: char) -> usize {
    let text = line.text();
    (text.len() - text.trim_start_matches(mark).len()) / mark.len_utf8()
}

/// The conflict whose opening marker is line `open` (no block when its sides
/// can't be told apart), and the line after it. `None` when no well-formed
/// conflict starts there.
fn parse_conflict(
    lines: &[Line],
    open: usize,
    index: usize,
    len: usize,
) -> Option<(Option<ConflictBlock>, usize)> {
    let ours_label = marker_label(&lines[open], OPEN, len)?;
    let separator = find_marker(lines, open + 1, SEPARATOR, len)?;
    let close = find_marker(lines, separator + 1, CLOSE, len)?;
    let second_separator = find_marker(&lines[..close], separator + 1, SEPARATOR, len);
    let last_close =
        std::iter::successors(Some(close), |at| find_marker(lines, at + 1, CLOSE, len))
            .last()
            .unwrap_or(close);
    let base = find_marker(&lines[..separator], open + 1, BASE, len);
    // Git names what the base is; a second or a bare one is text.
    let unclear_base = base.is_some_and(|at| {
        marker_label(&lines[at], BASE, len) == Some("")
            || find_marker(&lines[..separator], at + 1, BASE, len).is_some()
    });
    if second_separator.is_some() || unclear_base || last_close != close {
        return Some((None, last_close + 1));
    }
    let base = base.unwrap_or(separator);
    let conflict = ConflictBlock::Conflict {
        index,
        ours_lines: lines[open + 1..base].to_vec(),
        theirs_lines: lines[separator + 1..close].to_vec(),
        ours_label: ours_label.to_string(),
        theirs_label: marker_label(&lines[close], CLOSE, len)?.to_string(),
        markers: Markers {
            open: lines[open].clone(),
            base: lines[base..separator].to_vec(),
            separator: lines[separator].clone(),
            close: lines[close].clone(),
        },
        resolved: None,
    };
    Some((Some(conflict), close + 1))
}

/// What follows the marker of `mark` on this line; `None` when the line is
/// not that marker.
fn marker_label(line: &Line, mark: char, len: usize) -> Option<&str> {
    let label = line.text().trim_start_matches(mark);
    let ends_there = label.is_empty() || label.starts_with(char::is_whitespace);
    (repeats(line, mark) == len && ends_there).then(|| label.trim())
}

/// The first marker of `mark` from line `start` on. `None` when another
/// conflict opens first: then the one being read is malformed.
fn find_marker(lines: &[Line], start: usize, mark: char, len: usize) -> Option<usize> {
    for (i, line) in lines.iter().enumerate().skip(start) {
        if marker_label(line, OPEN, len).is_some() {
            return None;
        }
        // Git writes nothing after a separator: with words it is text.
        let found = marker_label(line, mark, len);
        if found.is_some_and(|label| mark != SEPARATOR || label.is_empty()) {
            return Some(i);
        }
    }
    None
}

/// Append `line` to the last `Context` block, or create a new one.
fn push_context_line(blocks: &mut Vec<ConflictBlock>, line: &Line) {
    match blocks.last_mut() {
        Some(ConflictBlock::Context { lines }) => lines.push(line.clone()),
        _ => blocks.push(ConflictBlock::Context {
            lines: vec![line.clone()],
        }),
    }
}

// ── reconstruction & resolution ───────────────────────────────────────────────

/// Reconstruct file content from a list of `ConflictBlock`s.
///
/// Resolved conflicts emit only the chosen side(s); unresolved conflicts
/// their markers and everything between them. With nothing resolved this is
/// exactly the text that was parsed.
pub fn reconstruct_content(blocks: &[ConflictBlock]) -> String {
    let mut output = String::new();
    let mut push = |lines: &[Line]| output.extend(lines.iter().map(|line| line.0.as_str()));
    for block in blocks {
        match block {
            ConflictBlock::Context { lines } => push(lines),
            ConflictBlock::Conflict {
                ours_lines,
                theirs_lines,
                markers,
                resolved,
                ..
            } => match resolved {
                Some(Resolution::Ours) => push(ours_lines),
                Some(Resolution::Theirs) => push(theirs_lines),
                Some(Resolution::Both) => {
                    push(ours_lines);
                    push(theirs_lines);
                }
                None => {
                    push(std::slice::from_ref(&markers.open));
                    push(ours_lines);
                    push(&markers.base);
                    push(std::slice::from_ref(&markers.separator));
                    push(theirs_lines);
                    push(std::slice::from_ref(&markers.close));
                }
            },
        }
    }
    output
}

/// Mark a single conflict block (by its `index`) as resolved with `resolution`.
/// Returns the total number of resolved conflicts in the file.
pub fn resolve_block(
    file: &mut ConflictFile,
    conflict_index: usize,
    resolution: Resolution,
) -> usize {
    for block in &mut file.blocks {
        if let ConflictBlock::Conflict {
            index, resolved, ..
        } = block
        {
            if *index == conflict_index {
                *resolved = Some(resolution);
                break;
            }
        }
    }
    resolved_count(file)
}

/// Mark every unresolved conflict with `resolution`.
/// Returns the total number of resolved conflicts in the file.
pub fn resolve_all(file: &mut ConflictFile, resolution: Resolution) -> usize {
    for block in &mut file.blocks {
        if let ConflictBlock::Conflict { resolved, .. } = block {
            if resolved.is_none() {
                *resolved = Some(resolution.clone());
            }
        }
    }
    resolved_count(file)
}

/// Count how many conflicts currently have a resolution set.
pub fn resolved_count(file: &ConflictFile) -> usize {
    file.blocks
        .iter()
        .filter(|b| {
            matches!(
                b,
                ConflictBlock::Conflict {
                    resolved: Some(_),
                    ..
                }
            )
        })
        .count()
}

// ── tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // ── helpers ───────────────────────────────────────────────────────────────

    fn texts(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(Line::text).collect()
    }

    fn context_lines(block: &ConflictBlock) -> Vec<&str> {
        match block {
            ConflictBlock::Context { lines } => texts(lines),
            _ => panic!("expected Context block"),
        }
    }

    fn conflict_fields(
        block: &ConflictBlock,
    ) -> (usize, Vec<&str>, Vec<&str>, &str, &str, &Option<Resolution>) {
        match block {
            ConflictBlock::Conflict {
                index,
                ours_lines,
                theirs_lines,
                ours_label,
                theirs_label,
                resolved,
                ..
            } => (
                *index,
                texts(ours_lines),
                texts(theirs_lines),
                ours_label,
                theirs_label,
                resolved,
            ),
            _ => panic!("expected Conflict block"),
        }
    }

    // ── tests ─────────────────────────────────────────────────────────────────

    #[test]
    fn no_conflicts_returns_single_context_block() {
        let content = "line one\nline two\nline three";
        let cf = parse_conflict_file(content);

        assert_eq!(cf.total_conflicts, 0);
        assert_eq!(cf.blocks.len(), 1);
        assert_eq!(
            context_lines(&cf.blocks[0]),
            ["line one", "line two", "line three"]
        );
    }

    #[test]
    fn single_conflict_parsed_correctly() {
        let content = "\
before
<<<<<<< HEAD
ours line
=======
theirs line
>>>>>>> branch
after";
        let cf = parse_conflict_file(content);

        assert_eq!(cf.total_conflicts, 1);
        // blocks: context, conflict, context
        assert_eq!(cf.blocks.len(), 3);

        assert_eq!(context_lines(&cf.blocks[0]), ["before"]);

        let (idx, ours, theirs, ol, tl, resolved) = conflict_fields(&cf.blocks[1]);
        assert_eq!(idx, 0);
        assert_eq!(ours, ["ours line"]);
        assert_eq!(theirs, ["theirs line"]);
        assert_eq!(ol, "HEAD");
        assert_eq!(tl, "branch");
        assert_eq!(resolved, &None);

        assert_eq!(context_lines(&cf.blocks[2]), ["after"]);
    }

    #[test]
    fn multiple_conflicts_parsed() {
        let content = "\
ctx1
<<<<<<< HEAD
a1
=======
b1
>>>>>>> br1
ctx2
<<<<<<< HEAD
a2
=======
b2
>>>>>>> br2
ctx3";
        let cf = parse_conflict_file(content);

        assert_eq!(cf.total_conflicts, 2);
        // context, conflict0, context, conflict1, context
        assert_eq!(cf.blocks.len(), 5);

        let (idx0, _, _, _, _, _) = conflict_fields(&cf.blocks[1]);
        assert_eq!(idx0, 0);

        let (idx1, _, _, _, _, _) = conflict_fields(&cf.blocks[3]);
        assert_eq!(idx1, 1);

        assert_eq!(context_lines(&cf.blocks[0]), ["ctx1"]);
        assert_eq!(context_lines(&cf.blocks[2]), ["ctx2"]);
        assert_eq!(context_lines(&cf.blocks[4]), ["ctx3"]);
    }

    #[test]
    fn empty_ours_section() {
        let content = "\
<<<<<<< HEAD
=======
theirs
>>>>>>> br";
        let cf = parse_conflict_file(content);

        assert_eq!(cf.total_conflicts, 1);
        let (_, ours, theirs, _, _, _) = conflict_fields(&cf.blocks[0]);
        assert!(ours.is_empty());
        assert_eq!(theirs, ["theirs"]);
    }

    #[test]
    fn empty_theirs_section() {
        let content = "\
<<<<<<< HEAD
ours
=======
>>>>>>> br";
        let cf = parse_conflict_file(content);

        assert_eq!(cf.total_conflicts, 1);
        let (_, ours, theirs, _, _, _) = conflict_fields(&cf.blocks[0]);
        assert_eq!(ours, ["ours"]);
        assert!(theirs.is_empty());
    }

    #[test]
    fn labels_extracted_from_markers() {
        let content = "<<<<<<< my-branch\nours\n=======\ntheirs\n>>>>>>> their-branch";
        let cf = parse_conflict_file(content);

        let (_, _, _, ol, tl, _) = conflict_fields(&cf.blocks[0]);
        assert_eq!(ol, "my-branch");
        assert_eq!(tl, "their-branch");
    }

    #[test]
    fn malformed_missing_separator_treated_as_context() {
        // <<<<<<< with no ======= at all → treat the <<<<<<< line as context
        let content = "<<<<<<< HEAD\nsome line\nno separator here";
        let cf = parse_conflict_file(content);

        assert_eq!(cf.total_conflicts, 0);
        // All lines end up in context
        let lines = context_lines(&cf.blocks[0]);
        assert!(lines.contains(&"<<<<<<< HEAD"));
        assert!(lines.contains(&"some line"));
    }

    #[test]
    fn malformed_missing_end_marker_treated_as_context() {
        // <<<<<<< and ======= but no >>>>>>>
        let content = "<<<<<<< HEAD\nours\n=======\ntheirs";
        let cf = parse_conflict_file(content);

        assert_eq!(cf.total_conflicts, 0);
        let lines = context_lines(&cf.blocks[0]);
        assert!(lines.contains(&"<<<<<<< HEAD"));
    }

    #[test]
    fn empty_file() {
        let cf = parse_conflict_file("");
        assert_eq!(cf.total_conflicts, 0);
        assert!(cf.blocks.is_empty());
    }

    #[test]
    fn conflict_at_start_of_file() {
        let content = "<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> br\nafter";
        let cf = parse_conflict_file(content);

        assert_eq!(cf.total_conflicts, 1);
        assert_eq!(cf.blocks.len(), 2);
        let (_, ours, theirs, _, _, _) = conflict_fields(&cf.blocks[0]);
        assert_eq!(ours, ["ours"]);
        assert_eq!(theirs, ["theirs"]);
        assert_eq!(context_lines(&cf.blocks[1]), ["after"]);
    }

    #[test]
    fn conflict_at_end_of_file() {
        let content = "before\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> br";
        let cf = parse_conflict_file(content);

        assert_eq!(cf.total_conflicts, 1);
        assert_eq!(cf.blocks.len(), 2);
        assert_eq!(context_lines(&cf.blocks[0]), ["before"]);
        let (_, ours, theirs, _, _, _) = conflict_fields(&cf.blocks[1]);
        assert_eq!(ours, ["ours"]);
        assert_eq!(theirs, ["theirs"]);
    }

    // ── reconstruction & resolution tests ────────────────────────────────────

    /// `content` with its conflicts resolved as said, the rest left open.
    fn resolved(content: &str, choices: &[(usize, Resolution)]) -> String {
        let mut file = parse_conflict_file(content);
        for (index, resolution) in choices {
            resolve_block(&mut file, *index, resolution.clone());
        }
        reconstruct_content(&file.blocks)
    }

    const ONE: &str = "before\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> br\nafter\n";

    #[test]
    fn a_resolved_conflict_keeps_the_chosen_side() {
        for (choice, kept) in [
            (Resolution::Ours, "ours\n"),
            (Resolution::Theirs, "theirs\n"),
            (Resolution::Both, "ours\ntheirs\n"),
        ] {
            assert_eq!(
                resolved(ONE, &[(0, choice)]),
                format!("before\n{kept}after\n")
            );
        }
    }

    #[test]
    fn a_side_that_is_empty_leaves_nothing() {
        let content = "<<<<<<< HEAD\n=======\ntheirs\n>>>>>>> br\n";
        assert_eq!(resolved(content, &[(0, Resolution::Ours)]), "");
    }

    #[test]
    fn an_unresolved_conflict_stays_as_it_was() {
        let two = format!("{ONE}{ONE}");
        let one_left = resolved(&two, &[(0, Resolution::Ours)]);
        assert_eq!(one_left, format!("before\nours\nafter\n{ONE}"));
    }

    #[test]
    fn a_file_nobody_resolved_is_the_same_byte_for_byte() {
        for content in [
            "",
            "\n",
            "no conflict",
            "no conflict\r\nat all\r\n",
            ONE,
            "mixed\r\n<<<<<<< HEAD\r\na\n=======\r\nb\r\n>>>>>>> br\r\nend",
            "<<<<<<< HEAD\nours\n||||||| 1234567\nbase\n=======\ntheirs\n>>>>>>> br",
            "<<<<<<<\nno labels\n=======\n>>>>>>>\n",
            "<<<<<<<   spaced label  \nours\n=======\ntheirs\n>>>>>>> br\n",
            "<<<<<<< HEAD\nnever closed\n",
        ] {
            assert_eq!(resolved(content, &[]), content);
        }
    }

    #[test]
    fn line_endings_and_a_missing_last_newline_are_kept() {
        let crlf = ONE.replace('\n', "\r\n");
        assert_eq!(
            resolved(&crlf, &[(0, Resolution::Ours)]),
            "before\r\nours\r\nafter\r\n"
        );
        let unended = ONE.trim_end();
        assert_eq!(
            resolved(unended, &[(0, Resolution::Theirs)]),
            "before\ntheirs\nafter"
        );
        let file = parse_conflict_file(&crlf);
        assert_eq!(context_lines(&file.blocks[0]), ["before"], "none is shown");
        assert_eq!(conflict_fields(&file.blocks[1]).4, "br");
    }

    #[test]
    fn the_common_text_of_a_diff3_conflict_is_on_neither_side() {
        let content = "<<<<<<< HEAD\nours\n||||||| 1234567\nbase\n=======\ntheirs\n>>>>>>> br\n";
        let file = parse_conflict_file(content);
        let (_, ours, theirs, ..) = conflict_fields(&file.blocks[0]);
        assert_eq!((ours, theirs), (vec!["ours"], vec!["theirs"]));
        assert_eq!(resolved(content, &[(0, Resolution::Ours)]), "ours\n");
        assert_eq!(
            resolved(content, &[(0, Resolution::Both)]),
            "ours\ntheirs\n"
        );
    }

    #[test]
    fn a_conflict_inside_the_common_text_is_part_of_it() {
        let content = "\
<<<<<<< HEAD
ours
||||||| merged common ancestors
<<<<<<<<< Temporary merge branch 1
one
||||||||| 1234567
base
=========
two
>>>>>>>>> Temporary merge branch 2
=======
theirs
>>>>>>> br
";
        let file = parse_conflict_file(content);
        assert_eq!(file.total_conflicts, 1);
        assert_eq!(resolved(content, &[]), content);
        assert_eq!(resolved(content, &[(0, Resolution::Ours)]), "ours\n");
        assert_eq!(resolved(content, &[(0, Resolution::Theirs)]), "theirs\n");
    }

    #[test]
    fn text_that_only_looks_like_a_marker_is_text() {
        let content =
            "<<<<<<< HEAD\n<<<<<<<<\n|||||||x\n======= x\n=======\n>>>>>>>>\n>>>>>>> br\n";
        let file = parse_conflict_file(content);
        let (_, ours, theirs, ..) = conflict_fields(&file.blocks[0]);
        assert_eq!(ours, ["<<<<<<<<", "|||||||x", "======= x"]);
        assert_eq!(theirs, [">>>>>>>>"]);
    }

    #[test]
    fn a_conflict_with_two_possible_separators_is_not_offered() {
        let heading =
            "<<<<<<< HEAD\nInstall\n=======\nrun brew\n=======\nuse the dmg\n>>>>>>> br\n";
        let in_the_base = "<<<<<<< HEAD\na\n||||||| 123\nold\n=======\nb\n=======\nc\n>>>>>>> br\n";
        for unclear in [heading, in_the_base] {
            let content = format!("{unclear}{ONE}");
            let mut file = parse_conflict_file(&content);
            assert_eq!((file.unclear, file.total_conflicts), (1, 1), "{unclear}");
            resolve_all(&mut file, Resolution::Theirs);
            let expected = format!("{unclear}before\ntheirs\nafter\n");
            assert_eq!(reconstruct_content(&file.blocks), expected);
        }
    }

    #[test]
    fn a_line_that_may_not_be_the_base_is_not_dropped() {
        for ours in ["a\n|||||||\nkeep", "a\n||||||| x\nkeep\n||||||| 123\nold"] {
            let content = format!("<<<<<<< HEAD\n{ours}\n=======\nb\n>>>>>>> br\n");
            let file = parse_conflict_file(&content);
            assert_eq!((file.unclear, file.total_conflicts), (1, 0), "{ours}");
            assert_eq!(reconstruct_content(&file.blocks), content);
        }
    }

    #[test]
    fn a_conflict_with_two_possible_ends_is_not_offered() {
        let content = "<<<<<<< HEAD\na\n=======\n>>>>>>> quoted\nb\n>>>>>>> br\nafter\n";
        let file = parse_conflict_file(content);
        assert_eq!((file.unclear, file.total_conflicts), (1, 0));
        assert_eq!(reconstruct_content(&file.blocks), content);
    }

    #[test]
    fn resolve_block_updates_state() {
        let content = "<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> br";
        let mut file = parse_conflict_file(content);
        let count = resolve_block(&mut file, 0, Resolution::Theirs);
        assert_eq!(count, 1);
        if let ConflictBlock::Conflict { resolved, .. } = &file.blocks[0] {
            assert_eq!(resolved, &Some(Resolution::Theirs));
        } else {
            panic!("expected Conflict block at index 0");
        }
    }

    #[test]
    fn resolve_all_blocks() {
        let content = "\
<<<<<<< HEAD
a1
=======
b1
>>>>>>> br1
<<<<<<< HEAD
a2
=======
b2
>>>>>>> br2";
        let mut file = parse_conflict_file(content);
        let count = resolve_all(&mut file, Resolution::Ours);
        assert_eq!(count, 2);
    }

    /// The bug: with the `conflict-marker-size` attribute a conflicted file
    /// was said to have no conflicts.
    #[test]
    fn longer_markers_are_found_too() {
        let (open, middle, close) = ("<".repeat(12), "=".repeat(12), ">".repeat(12));
        let heading = "Title\n=======\n";
        let text = format!("{heading}{open} HEAD\nours\n{middle}\n{heading}{close} topic\n");
        let mut file = parse_conflict_file(&text);
        assert_eq!((file.total_conflicts, file.unclear), (1, 0));
        assert_eq!(reconstruct_content(&file.blocks), text);
        resolve_all(&mut file, Resolution::Theirs);
        let resolved = reconstruct_content(&file.blocks);
        assert_eq!(resolved, format!("{heading}{heading}"));
        assert!(has_conflicts(&text) && !has_conflicts(&resolved));
    }

    /// Longer ones are text beside a conflict with the usual markers.
    #[test]
    fn the_usual_length_goes_first() {
        let (open, middle, close) = ("<".repeat(9), "=".repeat(9), ">".repeat(9));
        let example = format!("{open} a\n{middle}\n{close} b\n");
        let text = format!("{example}<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> topic\n");
        let mut file = parse_conflict_file(&text);
        assert_eq!(file.total_conflicts, 1);
        resolve_all(&mut file, Resolution::Ours);
        assert_eq!(
            reconstruct_content(&file.blocks),
            format!("{example}ours\n")
        );
    }
}
