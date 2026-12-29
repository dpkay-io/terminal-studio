//! How the session list and the workspace list are sorted (pure).
//!
//! Auto is the lists' own order (`NavOrder`: the top rows stay, a row used
//! from below them moves to the top), in split sections when there are
//! splits. Splits keeps the sections with each split's tab order. Name,
//! Time, Workspace and Labels replace the split sections with one list, or
//! with groups headed by workspace or label; inside a group, rows keep
//! Auto's order. Time is most recently used first, from a `NavOrder` that
//! keeps no rows in place, so it holds still while the pointer is over the
//! list like Auto does.

use crate::editor_group::GroupId;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The heading of rows in no split on screen, or in no workspace when
/// sorted by workspace: the name the app gives "no workspace" everywhere.
pub(in crate::app) use crate::app::ui::pane_labels::OTHER_GROUP_NAME as OTHER;
/// The heading of rows with no label, sorted by labels.
pub(in crate::app) const NO_LABEL: &str = "No label";

/// How the session list is sorted. Saved by name (`key`); one this version
/// doesn't know loads as Auto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) enum SessionSort {
    #[default]
    Auto,
    Time,
    Name,
    Workspace,
    Labels,
    Splits,
}

impl SessionSort {
    /// Menu order.
    pub(in crate::app) const ALL: [Self; 6] = [
        Self::Auto,
        Self::Time,
        Self::Name,
        Self::Workspace,
        Self::Labels,
        Self::Splits,
    ];

    pub(in crate::app) fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Time => "Time",
            Self::Name => "Name",
            Self::Workspace => "Workspace",
            Self::Labels => "Labels",
            Self::Splits => "Splits",
        }
    }

    /// Whether a row dragged within its section reorders it (Auto: the list
    /// only; Splits: the split's tabs). A sorted list would put it back.
    pub(in crate::app) fn reorders_by_drag(self) -> bool {
        self.shows_splits()
    }

    /// Whether ⌘1–9 count the list's rows (Auto: its own order). Every
    /// other sort counts the focused split's tabs in their order, so a
    /// number keeps opening the same tab while the list is resorted.
    pub(in crate::app) fn numbers_follow_the_list(self) -> bool {
        self == Self::Auto
    }

    /// Whether the list is in split sections.
    pub(in crate::app) fn shows_splits(self) -> bool {
        matches!(self, Self::Auto | Self::Splits)
    }
}

/// How the workspace list is sorted, saved like `SessionSort`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) enum WorkspaceSort {
    #[default]
    Auto,
    Time,
    Name,
}

impl WorkspaceSort {
    /// Menu order.
    pub(in crate::app) const ALL: [Self; 3] = [Self::Auto, Self::Time, Self::Name];

    pub(in crate::app) fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Time => "Time",
            Self::Name => "Name",
        }
    }
}

/// A sort as it is saved: its name, in lower case.
trait SavedByName: Copy + Default + 'static {
    const ALL_SORTS: &'static [Self];
    fn name(self) -> &'static str;
}

impl SavedByName for SessionSort {
    const ALL_SORTS: &'static [Self] = &Self::ALL;
    fn name(self) -> &'static str {
        self.label()
    }
}

impl SavedByName for WorkspaceSort {
    const ALL_SORTS: &'static [Self] = &Self::ALL;
    fn name(self) -> &'static str {
        self.label()
    }
}

fn save_by_name<T: SavedByName, S: serde::Serializer>(sort: T, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&sort.name().to_lowercase())
}

fn load_by_name<'de, T: SavedByName, D: serde::Deserializer<'de>>(d: D) -> Result<T, D::Error> {
    let saved = String::deserialize(d)?;
    Ok(T::ALL_SORTS
        .iter()
        .copied()
        .find(|sort| sort.name().eq_ignore_ascii_case(&saved))
        .unwrap_or_default())
}

impl Serialize for SessionSort {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        save_by_name(*self, s)
    }
}

impl<'de> Deserialize<'de> for SessionSort {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        load_by_name(d)
    }
}

impl Serialize for WorkspaceSort {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        save_by_name(*self, s)
    }
}

impl<'de> Deserialize<'de> for WorkspaceSort {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        load_by_name(d)
    }
}

/// The rows the list shows this frame (the filters already applied), as the
/// sorts read them: row `0..len()`, in the order the caller lists them. Read
/// in place, so sorting copies no names or labels.
pub(in crate::app) trait SortSource {
    fn len(&self) -> usize;
    fn id(&self, row: usize) -> u32;
    /// What the row reads.
    fn name(&self, row: usize) -> &str;
    /// Its workspace; `None` = in none.
    fn workspace(&self, row: usize) -> Option<u64>;
    fn workspace_name(&self, workspace: u64) -> &str;
    fn labels(&self, row: usize) -> &[u32];
    fn label_name(&self, label: u32) -> &str;
    /// Its split section; `None` = in no split on screen ("Other").
    fn split(&self, row: usize) -> Option<GroupId>;
    /// Every split's tabs in their order, splits in layout order.
    fn for_each_split(&self, visit: &mut dyn FnMut(&[u32]));
    /// Every label, in the label list's order.
    fn for_each_label(&self, visit: &mut dyn FnMut(u32));
}

/// What a sort reads besides the rows.
pub(in crate::app) struct SortInput<'a, S: ?Sized> {
    pub rows: &'a S,
    /// The list's own order (`NavOrder`), every row; may name hidden ones.
    pub auto_order: &'a [u32],
    /// Most recently used first, like `auto_order`.
    pub time_order: &'a [u32],
    /// The split sections and their names (`sections::section_labels`);
    /// empty without splits. Read only by the sorts in split sections.
    pub split_names: &'a [(GroupId, SectionName)],
}

/// A split section's name: fixed ("Left", "Top") or numbered ("Split 3").
pub(in crate::app) type SectionName = std::borrow::Cow<'static, str>;

/// A group's heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::app) enum GroupHeader {
    Split(GroupId),
    /// Rows in no split on screen.
    Other,
    /// `None` = in no workspace.
    Workspace(Option<u64>),
    /// `None` = no label.
    Label(Option<u32>),
}

impl<S: SortSource + ?Sized> SortInput<'_, S> {
    /// The text a group's heading reads.
    pub(in crate::app) fn header_name(&self, header: GroupHeader) -> &str {
        match header {
            GroupHeader::Split(gid) => self
                .split_names
                .iter()
                .find(|(id, _)| *id == gid)
                .map_or(OTHER, |(_, name)| name),
            GroupHeader::Other | GroupHeader::Workspace(None) => OTHER,
            GroupHeader::Workspace(Some(ws)) => self.rows.workspace_name(ws),
            GroupHeader::Label(Some(label)) => self.rows.label_name(label),
            GroupHeader::Label(None) => NO_LABEL,
        }
    }
}

/// A row as drawn: a row under two labels is drawn twice, `copy` 0 and 1,
/// each copy with its own widget ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) struct Listed {
    pub row: usize,
    pub copy: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RowGroup {
    header: Option<GroupHeader>,
    start: usize,
    end: usize,
}

/// The groups and rows a sort draws, top first; no group is empty. Every
/// shown row is in exactly one group, except under Labels, where a row is
/// in each of its labels' groups. Kept from frame to frame: sorting again
/// reuses its buffers, so a sort builds no lists or maps once they have
/// grown.
#[derive(Debug, Default)]
pub(in crate::app) struct SortedRows {
    listed: Vec<Listed>,
    groups: Vec<RowGroup>,
    /// Scratch: row number by id, rows placed so far, rows waiting to be
    /// grouped, and workspace / label keys.
    by_id: HashMap<u32, usize>,
    placed: Vec<bool>,
    waiting: Vec<usize>,
    workspaces: Vec<u64>,
    labels: Vec<u32>,
}

impl SortedRows {
    /// Sorts `input`'s rows by `sort`, replacing what was here.
    pub(in crate::app) fn sort<S: SortSource + ?Sized>(
        &mut self,
        sort: SessionSort,
        input: &SortInput<S>,
    ) {
        let rows = input.rows;
        self.listed.clear();
        self.groups.clear();
        self.by_id.clear();
        self.by_id.extend((0..rows.len()).map(|r| (rows.id(r), r)));
        self.placed.clear();
        self.placed.resize(rows.len(), false);
        self.waiting.clear();
        match sort {
            SessionSort::Auto => {
                self.place_in(input.auto_order, rows.len());
                self.by_section(input);
            }
            SessionSort::Splits => {
                let (waiting, by_id, placed) = (&mut self.waiting, &self.by_id, &mut self.placed);
                rows.for_each_split(&mut |tabs| {
                    for id in tabs {
                        place(waiting, by_id, placed, *id);
                    }
                });
                self.place_the_rest(rows.len());
                self.by_section(input);
            }
            SessionSort::Time => {
                self.place_in(input.time_order, rows.len());
                self.group_all_waiting(None);
            }
            SessionSort::Name => {
                self.place_in(input.auto_order, rows.len());
                self.waiting.sort_unstable_by(|&a, &b| {
                    cmp_ignoring_case(rows.name(a), rows.name(b)).then(rows.id(a).cmp(&rows.id(b)))
                });
                self.group_all_waiting(None);
            }
            SessionSort::Workspace => {
                self.place_in(input.auto_order, rows.len());
                self.by_workspace(rows);
            }
            SessionSort::Labels => {
                self.place_in(input.auto_order, rows.len());
                self.by_label(rows);
            }
        }
        self.number_copies(rows.len());
    }

    /// Each group's heading and rows, top first.
    pub(in crate::app) fn groups(&self) -> impl Iterator<Item = (Option<GroupHeader>, &[Listed])> {
        self.groups
            .iter()
            .map(|g| (g.header, &self.listed[g.start..g.end]))
    }

    /// How many times `row` is drawn (more than once only under Labels).
    pub(in crate::app) fn copies_of(&self, row: usize) -> usize {
        self.listed.iter().filter(|l| l.row == row).count()
    }

    /// `order`'s rows that are shown, each once, into `waiting`; then every
    /// row it doesn't name yet, last.
    fn place_in(&mut self, order: &[u32], len: usize) {
        for id in order {
            place(&mut self.waiting, &self.by_id, &mut self.placed, *id);
        }
        self.place_the_rest(len);
    }

    fn place_the_rest(&mut self, len: usize) {
        for row in 0..len {
            if !self.placed[row] {
                self.placed[row] = true;
                self.waiting.push(row);
            }
        }
    }

    fn group_all_waiting(&mut self, header: Option<GroupHeader>) {
        let start = self.listed.len();
        self.listed
            .extend(self.waiting.iter().map(|&row| Listed { row, copy: 0 }));
        self.close_group(header, start);
    }

    /// Ends the group begun at `start`, unless it is empty.
    fn close_group(&mut self, header: Option<GroupHeader>, start: usize) {
        let end = self.listed.len();
        if end > start {
            self.groups.push(RowGroup { header, start, end });
        }
    }

    /// The waiting rows (in the order they are drawn) in split sections, in
    /// the sections' order, then "Other"; one list without a heading when
    /// there are no splits.
    fn by_section<S: SortSource + ?Sized>(&mut self, input: &SortInput<S>) {
        if input.split_names.is_empty() {
            self.group_all_waiting(None);
            return;
        }
        let rows = input.rows;
        for (gid, _) in input.split_names {
            let start = self.listed.len();
            self.listed.extend(
                self.waiting
                    .iter()
                    .filter(|&&row| rows.split(row) == Some(*gid))
                    .map(|&row| Listed { row, copy: 0 }),
            );
            self.close_group(Some(GroupHeader::Split(*gid)), start);
        }
        let in_a_section = |row: usize| {
            rows.split(row)
                .is_some_and(|gid| input.split_names.iter().any(|(id, _)| *id == gid))
        };
        let start = self.listed.len();
        self.listed.extend(
            self.waiting
                .iter()
                .filter(|&&row| !in_a_section(row))
                .map(|&row| Listed { row, copy: 0 }),
        );
        self.close_group(Some(GroupHeader::Other), start);
    }

    /// One group per workspace, by name (ignoring case), then rows in none.
    fn by_workspace<S: SortSource + ?Sized>(&mut self, rows: &S) {
        self.workspaces.clear();
        for &row in &self.waiting {
            if let Some(ws) = rows.workspace(row) {
                if !self.workspaces.contains(&ws) {
                    self.workspaces.push(ws);
                }
            }
        }
        self.workspaces.sort_unstable_by(|&a, &b| {
            cmp_ignoring_case(rows.workspace_name(a), rows.workspace_name(b)).then(a.cmp(&b))
        });
        for i in 0..self.workspaces.len() {
            let ws = self.workspaces[i];
            self.group_waiting_where(Some(GroupHeader::Workspace(Some(ws))), |row| {
                rows.workspace(row) == Some(ws)
            });
        }
        self.group_waiting_where(Some(GroupHeader::Workspace(None)), |row| {
            rows.workspace(row).is_none()
        });
    }

    /// One group per label, in the label list's order, then rows with none.
    /// A row with several labels is in each of their groups.
    fn by_label<S: SortSource + ?Sized>(&mut self, rows: &S) {
        self.labels.clear();
        let labels = &mut self.labels;
        rows.for_each_label(&mut |label| labels.push(label));
        for i in 0..self.labels.len() {
            let label = self.labels[i];
            self.group_waiting_where(Some(GroupHeader::Label(Some(label))), |row| {
                rows.labels(row).contains(&label)
            });
        }
        let known = std::mem::take(&mut self.labels);
        self.group_waiting_where(Some(GroupHeader::Label(None)), |row| {
            !rows.labels(row).iter().any(|l| known.contains(l))
        });
        self.labels = known;
    }

    /// The waiting rows `keep` takes, in their order, as one group.
    fn group_waiting_where(&mut self, header: Option<GroupHeader>, keep: impl Fn(usize) -> bool) {
        let start = self.listed.len();
        self.listed.extend(
            self.waiting
                .iter()
                .filter(|&&row| keep(row))
                .map(|&row| Listed { row, copy: 0 }),
        );
        self.close_group(header, start);
    }

    /// Numbers each row's copies in the order they are drawn.
    fn number_copies(&mut self, len: usize) {
        // `waiting` is done with: it holds each row's count of copies so far.
        self.waiting.clear();
        self.waiting.resize(len, 0);
        for listed in &mut self.listed {
            listed.copy = self.waiting[listed.row];
            self.waiting[listed.row] += 1;
        }
    }
}

/// Puts the row with `id` in `waiting` unless it is hidden or there already.
fn place(waiting: &mut Vec<usize>, by_id: &HashMap<u32, usize>, placed: &mut [bool], id: u32) {
    if let Some(&row) = by_id.get(&id) {
        if !placed[row] {
            placed[row] = true;
            waiting.push(row);
        }
    }
}

/// `a` against `b` ignoring case, without building lower-case copies.
fn cmp_ignoring_case(a: &str, b: &str) -> std::cmp::Ordering {
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}

/// Which copy of a row drawn more than once is renamed: the one whose menu
/// asked (`copy`), or the first when that copy is no longer drawn.
pub(in crate::app) fn rename_copy(copy: usize, copies: usize) -> usize {
    if copy < copies {
        copy
    } else {
        0
    }
}

/// What dropping a dragged row on another row of the session list does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum RowDrop {
    /// It moves in the list only (Auto, within its section).
    ListOnly,
    /// Its tab moves to that place in the anchor row's split: reordered
    /// there, or moved in from another split (as a drop on that split's tab
    /// bar).
    Tabs,
    Nothing,
}

/// What a row drop does under `sort`, by whether the two rows share a
/// section and whether the anchor row is in a split. Sorted lists (Name,
/// Time, Workspace, Labels) would put a moved row straight back.
pub(in crate::app) fn row_drop(
    sort: SessionSort,
    same_section: bool,
    anchor_in_split: bool,
) -> RowDrop {
    match (sort, same_section) {
        (SessionSort::Auto, true) => RowDrop::ListOnly,
        _ if sort.reorders_by_drag() && anchor_in_split => RowDrop::Tabs,
        _ => RowDrop::Nothing,
    }
}

/// The workspace list's order under `sort`: `auto_order` (the list's own,
/// every workspace), `time_order` (most recent first), or by name ignoring
/// case. Only Name builds an order, in `buf`; the others are borrowed.
pub(in crate::app) fn workspace_order<'a, 'n>(
    sort: WorkspaceSort,
    auto_order: &'a [u64],
    time_order: &'a [u64],
    name_of: impl Fn(u64) -> &'n str,
    buf: &'a mut Vec<u64>,
) -> &'a [u64] {
    match sort {
        WorkspaceSort::Auto => auto_order,
        WorkspaceSort::Time => time_order,
        WorkspaceSort::Name => {
            buf.clear();
            buf.extend_from_slice(auto_order);
            buf.sort_unstable_by(|&a, &b| {
                cmp_ignoring_case(name_of(a), name_of(b)).then(a.cmp(&b))
            });
            buf
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row as a test lists it.
    #[derive(Debug, Clone)]
    struct SortRow {
        id: u32,
        name: String,
        workspace: Option<(u64, String)>,
        labels: Vec<u32>,
        split: Option<GroupId>,
    }

    /// What the session list reads for the sorts, as plain data.
    #[derive(Default)]
    struct Rows {
        rows: Vec<SortRow>,
        splits: Vec<(GroupId, Vec<u32>)>,
        label_names: Vec<(u32, String)>,
    }

    impl SortSource for Rows {
        fn len(&self) -> usize {
            self.rows.len()
        }
        fn id(&self, row: usize) -> u32 {
            self.rows[row].id
        }
        fn name(&self, row: usize) -> &str {
            &self.rows[row].name
        }
        fn workspace(&self, row: usize) -> Option<u64> {
            self.rows[row].workspace.as_ref().map(|(ws, _)| *ws)
        }
        fn workspace_name(&self, workspace: u64) -> &str {
            self.rows
                .iter()
                .find_map(|r| r.workspace.as_ref().filter(|(ws, _)| *ws == workspace))
                .map_or("", |(_, name)| name)
        }
        fn labels(&self, row: usize) -> &[u32] {
            &self.rows[row].labels
        }
        fn label_name(&self, label: u32) -> &str {
            self.label_names
                .iter()
                .find(|(id, _)| *id == label)
                .map_or("", |(_, name)| name)
        }
        fn split(&self, row: usize) -> Option<GroupId> {
            self.rows[row].split
        }
        fn for_each_split(&self, visit: &mut dyn FnMut(&[u32])) {
            for (_, tabs) in &self.splits {
                visit(tabs);
            }
        }
        fn for_each_label(&self, visit: &mut dyn FnMut(u32)) {
            for (label, _) in &self.label_names {
                visit(*label);
            }
        }
    }

    fn row(id: u32, name: &str) -> SortRow {
        SortRow {
            id,
            name: name.to_owned(),
            workspace: None,
            labels: Vec::new(),
            split: None,
        }
    }

    fn in_split(mut r: SortRow, split: GroupId) -> SortRow {
        r.split = Some(split);
        r
    }

    fn in_workspace(mut r: SortRow, id: u64, name: &str) -> SortRow {
        r.workspace = Some((id, name.to_owned()));
        r
    }

    fn labelled(mut r: SortRow, labels: &[u32]) -> SortRow {
        r.labels = labels.to_vec();
        r
    }

    fn rows(rows: Vec<SortRow>) -> Rows {
        Rows {
            rows,
            ..Rows::default()
        }
    }

    /// Two splits: 1 holds tabs [3, 1], 2 holds [2]; 4 is in no split.
    fn split_rows() -> Rows {
        Rows {
            rows: vec![
                in_split(row(1, "b"), 1),
                in_split(row(2, "a"), 2),
                in_split(row(3, "c"), 1),
                row(4, "d"),
            ],
            splits: vec![(1, vec![3, 1]), (2, vec![2])],
            label_names: Vec::new(),
        }
    }

    fn split_names() -> Vec<(GroupId, SectionName)> {
        vec![(1, "Left".into()), (2, "Right".into())]
    }

    /// A group as drawn: its heading (and the text it reads), and its rows'
    /// ids.
    type Drawn = (Option<(GroupHeader, String)>, Vec<u32>);

    /// What `sort` draws, through a `SortedRows` that already sorted other
    /// rows (as the list's does from one frame to the next).
    fn drawn(
        sort: SessionSort,
        rows: &Rows,
        auto: &[u32],
        time: &[u32],
        names: &[(GroupId, SectionName)],
    ) -> Vec<Drawn> {
        let mut sorted = SortedRows::default();
        let stale = split_rows();
        let stale_input = SortInput {
            rows: &stale,
            auto_order: &[4, 3, 2, 1],
            time_order: &[1, 2, 3, 4],
            split_names: &[],
        };
        sorted.sort(SessionSort::Labels, &stale_input);
        let input = SortInput {
            rows,
            auto_order: auto,
            time_order: time,
            split_names: names,
        };
        sorted.sort(sort, &input);
        sorted
            .groups()
            .map(|(header, listed)| {
                (
                    header.map(|h| (h, input.header_name(h).to_owned())),
                    listed.iter().map(|l| rows.id(l.row)).collect(),
                )
            })
            .collect()
    }

    fn ids(groups: &[Drawn]) -> Vec<Vec<u32>> {
        groups.iter().map(|(_, ids)| ids.clone()).collect()
    }

    fn headers(groups: &[Drawn]) -> Vec<Option<(GroupHeader, String)>> {
        groups.iter().map(|(header, _)| header.clone()).collect()
    }

    fn named(header: GroupHeader, name: &str) -> Option<(GroupHeader, String)> {
        Some((header, name.to_owned()))
    }

    #[test]
    fn auto_is_the_nav_order_in_split_sections() {
        let groups = drawn(
            SessionSort::Auto,
            &split_rows(),
            &[1, 4, 3, 2],
            &[],
            &split_names(),
        );
        assert_eq!(ids(&groups), vec![vec![1, 3], vec![2], vec![4]]);
        assert_eq!(
            headers(&groups),
            vec![
                named(GroupHeader::Split(1), "Left"),
                named(GroupHeader::Split(2), "Right"),
                named(GroupHeader::Other, OTHER),
            ]
        );
    }

    #[test]
    fn auto_without_splits_is_one_list_without_a_header() {
        let rows = Rows {
            splits: vec![(1, vec![1, 2])],
            ..rows(vec![row(1, "b"), row(2, "a")])
        };
        let groups = drawn(SessionSort::Auto, &rows, &[2, 1], &[], &[]);
        assert_eq!(ids(&groups), vec![vec![2, 1]]);
        assert_eq!(headers(&groups), vec![None]);
    }

    #[test]
    fn splits_follow_each_splits_tab_order() {
        let groups = drawn(
            SessionSort::Splits,
            &split_rows(),
            &[1, 4, 2, 3],
            &[],
            &split_names(),
        );
        assert_eq!(ids(&groups), vec![vec![3, 1], vec![2], vec![4]]);
        assert_eq!(headers(&groups)[2], named(GroupHeader::Other, OTHER));
    }

    #[test]
    fn splits_without_splits_is_the_tab_order() {
        let rows = Rows {
            splits: vec![(1, vec![3, 1, 2])],
            ..rows(vec![row(1, "b"), row(2, "a"), row(3, "c")])
        };
        let groups = drawn(SessionSort::Splits, &rows, &[1, 2, 3], &[], &[]);
        assert_eq!(ids(&groups), vec![vec![3, 1, 2]]);
        assert_eq!(headers(&groups), vec![None]);
    }

    #[test]
    fn name_is_a_to_z_ignoring_case_ties_by_id() {
        let rows = rows(vec![
            row(1, "beta"),
            row(2, "Alpha"),
            row(3, "alpha"),
            row(4, "Gamma"),
        ]);
        let groups = drawn(SessionSort::Name, &rows, &[1, 2, 3, 4], &[], &split_names());
        assert_eq!(ids(&groups), vec![vec![2, 3, 1, 4]]);
        assert_eq!(headers(&groups), vec![None], "the split sections give way");
    }

    #[test]
    fn names_compare_ignoring_case_beyond_ascii() {
        use std::cmp::Ordering;
        assert_eq!(cmp_ignoring_case("Éclair", "éclair"), Ordering::Equal);
        assert_eq!(cmp_ignoring_case("alpha", "Beta"), Ordering::Less);
        assert_eq!(cmp_ignoring_case("ab", "a"), Ordering::Greater);
        assert_eq!(cmp_ignoring_case("", ""), Ordering::Equal);
    }

    #[test]
    fn time_is_most_recent_first() {
        let groups = drawn(
            SessionSort::Time,
            &split_rows(),
            &[1, 2, 3, 4],
            &[3, 4, 1, 2],
            &split_names(),
        );
        assert_eq!(ids(&groups), vec![vec![3, 4, 1, 2]]);
        assert_eq!(headers(&groups), vec![None]);
    }

    #[test]
    fn workspace_groups_by_name_other_last_rows_in_auto_order() {
        let rows = rows(vec![
            in_workspace(row(1, "a"), 10, "zeta"),
            row(2, "b"),
            in_workspace(row(3, "c"), 20, "Alpha"),
            in_workspace(row(4, "d"), 10, "zeta"),
        ]);
        let groups = drawn(SessionSort::Workspace, &rows, &[4, 3, 2, 1], &[], &[]);
        assert_eq!(ids(&groups), vec![vec![3], vec![4, 1], vec![2]]);
        assert_eq!(
            headers(&groups),
            vec![
                named(GroupHeader::Workspace(Some(20)), "Alpha"),
                named(GroupHeader::Workspace(Some(10)), "zeta"),
                named(GroupHeader::Workspace(None), OTHER),
            ]
        );
    }

    #[test]
    fn labels_list_a_two_label_row_under_both_no_label_last() {
        let rows = Rows {
            label_names: vec![
                (5, "Bug".to_owned()),
                (6, "Unused".to_owned()),
                (7, "Review".to_owned()),
            ],
            ..rows(vec![
                labelled(row(1, "a"), &[7, 5]),
                row(2, "b"),
                labelled(row(3, "c"), &[5]),
            ])
        };
        let groups = drawn(SessionSort::Labels, &rows, &[3, 2, 1], &[], &[]);
        assert_eq!(ids(&groups), vec![vec![3, 1], vec![1], vec![2]]);
        assert_eq!(
            headers(&groups),
            vec![
                named(GroupHeader::Label(Some(5)), "Bug"),
                named(GroupHeader::Label(Some(7)), "Review"),
                named(GroupHeader::Label(None), NO_LABEL),
            ],
            "a label no row has draws no group"
        );
    }

    /// Each copy of a row drawn twice gets its own number (its widget ids),
    /// in the order they are drawn.
    #[test]
    fn a_row_drawn_twice_numbers_its_copies() {
        let rows = Rows {
            label_names: vec![(5, "Bug".to_owned()), (7, "Review".to_owned())],
            ..rows(vec![
                labelled(row(1, "a"), &[7, 5]),
                labelled(row(2, "b"), &[5]),
            ])
        };
        let mut sorted = SortedRows::default();
        sorted.sort(
            SessionSort::Labels,
            &SortInput {
                rows: &rows,
                auto_order: &[1, 2],
                time_order: &[],
                split_names: &[],
            },
        );
        let copies: Vec<(u32, usize)> = sorted
            .groups()
            .flat_map(|(_, listed)| listed.iter().map(|l| (rows.id(l.row), l.copy)))
            .collect();
        assert_eq!(copies, vec![(1, 0), (2, 0), (1, 1)]);
        assert_eq!(sorted.copies_of(0), 2);
        assert_eq!(sorted.copies_of(1), 1);
    }

    /// A rename asked from a row's second copy opens there; one asked from
    /// a copy no longer drawn (its label was removed) opens in the first.
    #[test]
    fn a_rename_opens_in_the_copy_that_asked() {
        assert_eq!(rename_copy(1, 2), 1);
        assert_eq!(rename_copy(0, 2), 0);
        assert_eq!(rename_copy(1, 1), 0);
        assert_eq!(rename_copy(3, 0), 0);
    }

    #[test]
    fn every_sort_lists_every_shown_row_once() {
        let rows = Rows {
            splits: vec![(1, vec![3, 1]), (2, vec![2])],
            label_names: vec![(5, "Bug".to_owned())],
            rows: vec![
                in_workspace(labelled(in_split(row(1, "b"), 1), &[5]), 10, "w"),
                in_split(row(2, "a"), 2),
                in_split(row(3, "c"), 1),
                row(4, "d"),
            ],
        };
        // Orders also name a row the filters hide (9) and miss none shown.
        let auto = [9, 1, 4, 3, 2];
        let time = [2, 9, 3, 1, 4];
        for sort in SessionSort::ALL {
            let groups = drawn(sort, &rows, &auto, &time, &split_names());
            let mut listed: Vec<u32> = groups.iter().flat_map(|(_, ids)| ids.clone()).collect();
            listed.sort_unstable();
            assert_eq!(listed, vec![1, 2, 3, 4], "{sort:?}");
            assert!(
                groups.iter().all(|(_, ids)| !ids.is_empty()),
                "{sort:?}: an empty group"
            );
        }
    }

    #[test]
    fn auto_is_unchanged_after_every_other_sort() {
        let rows = split_rows();
        let (auto, time) = ([1, 4, 3, 2], [2, 3, 4, 1]);
        let names = split_names();
        let input = SortInput {
            rows: &rows,
            auto_order: &auto,
            time_order: &time,
            split_names: &names,
        };
        let groups = |sorted: &SortedRows| -> Vec<(Option<GroupHeader>, Vec<Listed>)> {
            sorted.groups().map(|(h, l)| (h, l.to_vec())).collect()
        };
        let mut sorted = SortedRows::default();
        sorted.sort(SessionSort::Auto, &input);
        let before = groups(&sorted);
        for sort in SessionSort::ALL {
            sorted.sort(sort, &input);
            sorted.sort(SessionSort::Auto, &input);
            assert_eq!(groups(&sorted), before, "after {sort:?}");
        }
        let ws_names = |id: u64| if id == 1 { "b" } else { "a" };
        let mut buf = Vec::new();
        let ws_auto =
            workspace_order(WorkspaceSort::Auto, &[2, 1], &[1, 2], ws_names, &mut buf).to_vec();
        for sort in WorkspaceSort::ALL {
            let _ = workspace_order(sort, &[2, 1], &[1, 2], ws_names, &mut buf);
            assert_eq!(
                workspace_order(WorkspaceSort::Auto, &[2, 1], &[1, 2], ws_names, &mut buf),
                ws_auto
            );
        }
    }

    #[test]
    fn a_closed_row_disappears_in_every_sort() {
        // Row 3 closed: the orders still name it until their next refresh.
        let mut rows = split_rows();
        rows.rows.retain(|r| r.id != 3);
        for sort in SessionSort::ALL {
            let groups = drawn(sort, &rows, &[1, 4, 3, 2], &[3, 2, 1, 4], &split_names());
            let listed: Vec<u32> = groups.iter().flat_map(|(_, ids)| ids.clone()).collect();
            assert!(!listed.contains(&3), "{sort:?} still lists the closed row");
            assert_eq!(listed.len(), 3, "{sort:?}");
        }
    }

    #[test]
    fn only_auto_and_splits_reorder_by_drag() {
        let dragged: Vec<SessionSort> = SessionSort::ALL
            .into_iter()
            .filter(|s| s.reorders_by_drag())
            .collect();
        assert_eq!(dragged, vec![SessionSort::Auto, SessionSort::Splits]);
    }

    #[test]
    fn only_auto_and_splits_show_split_sections() {
        let shown: Vec<SessionSort> = SessionSort::ALL
            .into_iter()
            .filter(|s| s.shows_splits())
            .collect();
        assert_eq!(shown, vec![SessionSort::Auto, SessionSort::Splits]);
    }

    #[test]
    fn a_row_dropped_in_its_own_section_reorders_the_list_in_auto() {
        assert_eq!(row_drop(SessionSort::Auto, true, true), RowDrop::ListOnly);
        assert_eq!(
            row_drop(SessionSort::Auto, true, false),
            RowDrop::ListOnly,
            "Other too"
        );
    }

    #[test]
    fn a_row_dropped_in_splits_sort_moves_its_tab() {
        assert_eq!(row_drop(SessionSort::Splits, true, true), RowDrop::Tabs);
    }

    #[test]
    fn a_row_dropped_in_another_split_moves_it_there() {
        assert_eq!(row_drop(SessionSort::Auto, false, true), RowDrop::Tabs);
        assert_eq!(row_drop(SessionSort::Splits, false, true), RowDrop::Tabs);
    }

    #[test]
    fn rows_in_no_split_take_no_tab() {
        assert_eq!(row_drop(SessionSort::Splits, true, false), RowDrop::Nothing);
        assert_eq!(row_drop(SessionSort::Auto, false, false), RowDrop::Nothing);
    }

    #[test]
    fn sorted_lists_take_no_row_drop() {
        for sort in SessionSort::ALL
            .into_iter()
            .filter(|s| !s.reorders_by_drag())
        {
            for (same, in_split) in [(true, true), (true, false), (false, true), (false, false)] {
                assert_eq!(row_drop(sort, same, in_split), RowDrop::Nothing, "{sort:?}");
            }
        }
    }

    #[test]
    fn numbered_tabs_follow_the_list_only_in_auto() {
        let from_list: Vec<SessionSort> = SessionSort::ALL
            .into_iter()
            .filter(|s| s.numbers_follow_the_list())
            .collect();
        assert_eq!(from_list, vec![SessionSort::Auto]);
    }

    #[test]
    fn workspace_sorts() {
        let names = |id: u64| match id {
            1 => "beta",
            2 => "Alpha",
            _ => "gamma",
        };
        let auto = [3, 1, 2];
        let time = [2, 3, 1];
        let mut buf = Vec::new();
        let mut order = |sort| workspace_order(sort, &auto, &time, names, &mut buf).to_vec();
        assert_eq!(order(WorkspaceSort::Auto), vec![3, 1, 2]);
        assert_eq!(order(WorkspaceSort::Time), vec![2, 3, 1]);
        assert_eq!(order(WorkspaceSort::Name), vec![2, 1, 3]);
    }

    #[test]
    fn every_sort_has_its_own_label() {
        let labels: std::collections::HashSet<&str> =
            SessionSort::ALL.iter().map(|s| s.label()).collect();
        assert_eq!(labels.len(), SessionSort::ALL.len());
        let labels: std::collections::HashSet<&str> =
            WorkspaceSort::ALL.iter().map(|s| s.label()).collect();
        assert_eq!(labels.len(), WorkspaceSort::ALL.len());
        assert_eq!(SessionSort::default(), SessionSort::Auto);
        assert_eq!(WorkspaceSort::default(), WorkspaceSort::Auto);
    }

    #[test]
    fn sorts_are_saved_by_name_and_unknown_ones_load_as_auto() {
        for sort in SessionSort::ALL {
            let json = serde_json::to_string(&sort).unwrap();
            assert_eq!(serde_json::from_str::<SessionSort>(&json).unwrap(), sort);
        }
        assert_eq!(
            serde_json::to_string(&SessionSort::Labels).unwrap(),
            "\"labels\""
        );
        assert_eq!(
            serde_json::from_str::<SessionSort>("\"later\"").unwrap(),
            SessionSort::Auto
        );
        assert_eq!(
            serde_json::from_str::<WorkspaceSort>("\"later\"").unwrap(),
            WorkspaceSort::Auto
        );
    }
}
