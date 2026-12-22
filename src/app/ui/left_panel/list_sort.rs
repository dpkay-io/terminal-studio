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
use std::collections::{HashMap, HashSet};

/// The heading of rows in no workspace, sorted by workspace.
pub(in crate::app) const OTHER_WORKSPACE: &str = "Other";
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

/// One row the list shows this frame (the filters already applied).
#[derive(Debug, Clone)]
pub(in crate::app) struct SortRow {
    pub id: u32,
    /// What the row reads.
    pub name: String,
    /// Its workspace: id and name.
    pub workspace: Option<(u64, String)>,
    pub labels: Vec<u32>,
    /// Its split section; `None` = in no split on screen ("Other").
    pub split: Option<GroupId>,
}

/// What a sort reads besides the rows.
pub(in crate::app) struct SortInput<'a> {
    pub rows: &'a [SortRow],
    /// The list's own order (`NavOrder`), every row; may name hidden ones.
    pub auto_order: &'a [u32],
    /// Most recently used first, like `auto_order`.
    pub time_order: &'a [u32],
    /// Every split's tabs in their order, in layout order.
    pub splits: &'a [(GroupId, Vec<u32>)],
    /// The split sections' names (`sections::section_labels`); empty
    /// without splits.
    pub split_names: &'a [(GroupId, String)],
    /// Every label, in the label list's order.
    pub label_names: &'a [(u32, String)],
}

/// A group's heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::app) enum GroupHeader {
    Split(GroupId, String),
    /// Rows in no split on screen.
    Other,
    /// `None` = in no workspace.
    Workspace(Option<u64>, String),
    /// `None` = no label.
    Label(Option<u32>, String),
}

/// Rows drawn together, under a heading or (`None`) none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::app) struct RowGroup {
    pub header: Option<GroupHeader>,
    pub ids: Vec<u32>,
}

/// The groups `sort` draws, top first; no group is empty. Every shown row is
/// in exactly one group, except under Labels, where a row is in each of its
/// labels' groups.
pub(in crate::app) fn session_groups(sort: SessionSort, input: &SortInput) -> Vec<RowGroup> {
    let shown: HashSet<u32> = input.rows.iter().map(|r| r.id).collect();
    let in_order = |order: &[u32]| -> Vec<u32> {
        let mut seen = HashSet::with_capacity(shown.len());
        let mut ids: Vec<u32> = order
            .iter()
            .copied()
            .filter(|id| shown.contains(id) && seen.insert(*id))
            .collect();
        // A row the order doesn't name yet still shows, last.
        ids.extend(
            input
                .rows
                .iter()
                .map(|r| r.id)
                .filter(|id| seen.insert(*id)),
        );
        ids
    };
    let row_of: HashMap<u32, &SortRow> = input.rows.iter().map(|r| (r.id, r)).collect();
    let groups = match sort {
        SessionSort::Auto => split_sections(input, &row_of, in_order(input.auto_order)),
        SessionSort::Splits => {
            let tabs: Vec<u32> = input
                .splits
                .iter()
                .flat_map(|(_, tabs)| tabs.clone())
                .collect();
            split_sections(input, &row_of, in_order(&tabs))
        }
        SessionSort::Time => vec![RowGroup {
            header: None,
            ids: in_order(input.time_order),
        }],
        SessionSort::Name => {
            let mut ids = in_order(input.auto_order);
            ids.sort_by_cached_key(|id| (row_of[id].name.to_lowercase(), *id));
            vec![RowGroup { header: None, ids }]
        }
        SessionSort::Workspace => by_workspace(&row_of, in_order(input.auto_order)),
        SessionSort::Labels => by_label(input, &row_of, in_order(input.auto_order)),
    };
    groups.into_iter().filter(|g| !g.ids.is_empty()).collect()
}

/// `ids` (in the order they are drawn) in split sections, in the sections'
/// order, then "Other"; one list without a heading when there are no splits.
fn split_sections(
    input: &SortInput,
    row_of: &HashMap<u32, &SortRow>,
    ids: Vec<u32>,
) -> Vec<RowGroup> {
    if input.split_names.is_empty() {
        return vec![RowGroup { header: None, ids }];
    }
    let slot: HashMap<GroupId, usize> = input
        .split_names
        .iter()
        .enumerate()
        .map(|(i, (gid, _))| (*gid, i))
        .collect();
    let mut groups: Vec<RowGroup> = input
        .split_names
        .iter()
        .map(|(gid, name)| RowGroup {
            header: Some(GroupHeader::Split(*gid, name.clone())),
            ids: Vec::new(),
        })
        .collect();
    let mut other = Vec::new();
    for id in ids {
        match row_of[&id].split.and_then(|gid| slot.get(&gid)) {
            Some(&i) => groups[i].ids.push(id),
            None => other.push(id),
        }
    }
    groups.push(RowGroup {
        header: Some(GroupHeader::Other),
        ids: other,
    });
    groups
}

/// One group per workspace, by name (ignoring case), then rows in none.
fn by_workspace(row_of: &HashMap<u32, &SortRow>, ids: Vec<u32>) -> Vec<RowGroup> {
    let mut groups: Vec<RowGroup> = Vec::new();
    let mut slot: HashMap<Option<u64>, usize> = HashMap::new();
    for id in ids {
        let (key, name) = match &row_of[&id].workspace {
            Some((ws, name)) => (Some(*ws), name.as_str()),
            None => (None, OTHER_WORKSPACE),
        };
        let i = *slot.entry(key).or_insert_with(|| {
            groups.push(RowGroup {
                header: Some(GroupHeader::Workspace(key, name.to_owned())),
                ids: Vec::new(),
            });
            groups.len() - 1
        });
        groups[i].ids.push(id);
    }
    groups.sort_by_cached_key(|g| match &g.header {
        Some(GroupHeader::Workspace(Some(ws), name)) => (false, name.to_lowercase(), *ws),
        _ => (true, String::new(), 0),
    });
    groups
}

/// One group per label, in the label list's order, then rows with none. A
/// row with several labels is in each of their groups.
fn by_label(input: &SortInput, row_of: &HashMap<u32, &SortRow>, ids: Vec<u32>) -> Vec<RowGroup> {
    let mut groups: Vec<RowGroup> = input
        .label_names
        .iter()
        .map(|(label, name)| RowGroup {
            header: Some(GroupHeader::Label(Some(*label), name.clone())),
            ids: ids
                .iter()
                .copied()
                .filter(|id| row_of[id].labels.contains(label))
                .collect(),
        })
        .collect();
    let known: HashSet<u32> = input.label_names.iter().map(|(l, _)| *l).collect();
    groups.push(RowGroup {
        header: Some(GroupHeader::Label(None, NO_LABEL.to_owned())),
        ids: ids
            .into_iter()
            .filter(|id| !row_of[id].labels.iter().any(|l| known.contains(l)))
            .collect(),
    });
    groups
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

/// The workspace list's order under `sort`: `auto_order` (the list's own),
/// `time_order` (most recent first), or by name ignoring case.
pub(in crate::app) fn workspace_order(
    sort: WorkspaceSort,
    auto_order: &[u64],
    time_order: &[u64],
    names: &[(u64, String)],
) -> Vec<u64> {
    match sort {
        WorkspaceSort::Auto => auto_order.to_vec(),
        WorkspaceSort::Time => time_order.to_vec(),
        WorkspaceSort::Name => {
            let mut sorted: Vec<&(u64, String)> = names.iter().collect();
            sorted.sort_by_cached_key(|(id, name)| (name.to_lowercase(), *id));
            sorted.into_iter().map(|(id, _)| *id).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// Two splits: 1 holds tabs [3, 1], 2 holds [2]; 4 is in no split.
    fn split_rows() -> Vec<SortRow> {
        vec![
            in_split(row(1, "b"), 1),
            in_split(row(2, "a"), 2),
            in_split(row(3, "c"), 1),
            row(4, "d"),
        ]
    }

    fn splits() -> Vec<(GroupId, Vec<u32>)> {
        vec![(1, vec![3, 1]), (2, vec![2])]
    }

    fn split_names() -> Vec<(GroupId, String)> {
        vec![(1, "Left".to_owned()), (2, "Right".to_owned())]
    }

    fn input<'a>(
        rows: &'a [SortRow],
        auto: &'a [u32],
        time: &'a [u32],
        splits: &'a [(GroupId, Vec<u32>)],
        names: &'a [(GroupId, String)],
    ) -> SortInput<'a> {
        SortInput {
            rows,
            auto_order: auto,
            time_order: time,
            splits,
            split_names: names,
            label_names: &[],
        }
    }

    fn ids(groups: &[RowGroup]) -> Vec<Vec<u32>> {
        groups.iter().map(|g| g.ids.clone()).collect()
    }

    fn headers(groups: &[RowGroup]) -> Vec<Option<GroupHeader>> {
        groups.iter().map(|g| g.header.clone()).collect()
    }

    #[test]
    fn auto_is_the_nav_order_in_split_sections() {
        let rows = split_rows();
        let (sp, names) = (splits(), split_names());
        let groups = session_groups(
            SessionSort::Auto,
            &input(&rows, &[1, 4, 3, 2], &[], &sp, &names),
        );
        assert_eq!(ids(&groups), vec![vec![1, 3], vec![2], vec![4]]);
        assert_eq!(
            headers(&groups),
            vec![
                Some(GroupHeader::Split(1, "Left".to_owned())),
                Some(GroupHeader::Split(2, "Right".to_owned())),
                Some(GroupHeader::Other),
            ]
        );
    }

    #[test]
    fn auto_without_splits_is_one_list_without_a_header() {
        let rows = vec![row(1, "b"), row(2, "a")];
        let sp = vec![(1, vec![1, 2])];
        let groups = session_groups(SessionSort::Auto, &input(&rows, &[2, 1], &[], &sp, &[]));
        assert_eq!(ids(&groups), vec![vec![2, 1]]);
        assert_eq!(headers(&groups), vec![None]);
    }

    #[test]
    fn splits_follow_each_splits_tab_order() {
        let rows = split_rows();
        let (sp, names) = (splits(), split_names());
        let groups = session_groups(
            SessionSort::Splits,
            &input(&rows, &[1, 4, 2, 3], &[], &sp, &names),
        );
        assert_eq!(ids(&groups), vec![vec![3, 1], vec![2], vec![4]]);
        assert_eq!(headers(&groups)[2], Some(GroupHeader::Other));
    }

    #[test]
    fn splits_without_splits_is_the_tab_order() {
        let rows = vec![row(1, "b"), row(2, "a"), row(3, "c")];
        let sp = vec![(1, vec![3, 1, 2])];
        let groups = session_groups(
            SessionSort::Splits,
            &input(&rows, &[1, 2, 3], &[], &sp, &[]),
        );
        assert_eq!(ids(&groups), vec![vec![3, 1, 2]]);
        assert_eq!(headers(&groups), vec![None]);
    }

    #[test]
    fn name_is_a_to_z_ignoring_case_ties_by_id() {
        let rows = vec![
            row(1, "beta"),
            row(2, "Alpha"),
            row(3, "alpha"),
            row(4, "Gamma"),
        ];
        let (sp, names) = (splits(), split_names());
        let groups = session_groups(
            SessionSort::Name,
            &input(&rows, &[1, 2, 3, 4], &[], &sp, &names),
        );
        assert_eq!(ids(&groups), vec![vec![2, 3, 1, 4]]);
        assert_eq!(headers(&groups), vec![None], "the split sections give way");
    }

    #[test]
    fn time_is_most_recent_first() {
        let rows = split_rows();
        let (sp, names) = (splits(), split_names());
        let groups = session_groups(
            SessionSort::Time,
            &input(&rows, &[1, 2, 3, 4], &[3, 4, 1, 2], &sp, &names),
        );
        assert_eq!(ids(&groups), vec![vec![3, 4, 1, 2]]);
        assert_eq!(headers(&groups), vec![None]);
    }

    #[test]
    fn workspace_groups_by_name_other_last_rows_in_auto_order() {
        let rows = vec![
            in_workspace(row(1, "a"), 10, "zeta"),
            row(2, "b"),
            in_workspace(row(3, "c"), 20, "Alpha"),
            in_workspace(row(4, "d"), 10, "zeta"),
        ];
        let groups = session_groups(
            SessionSort::Workspace,
            &input(&rows, &[4, 3, 2, 1], &[], &[], &[]),
        );
        assert_eq!(ids(&groups), vec![vec![3], vec![4, 1], vec![2]]);
        assert_eq!(
            headers(&groups),
            vec![
                Some(GroupHeader::Workspace(Some(20), "Alpha".to_owned())),
                Some(GroupHeader::Workspace(Some(10), "zeta".to_owned())),
                Some(GroupHeader::Workspace(None, OTHER_WORKSPACE.to_owned())),
            ]
        );
    }

    #[test]
    fn labels_list_a_two_label_row_under_both_no_label_last() {
        let rows = vec![
            labelled(row(1, "a"), &[7, 5]),
            row(2, "b"),
            labelled(row(3, "c"), &[5]),
        ];
        let label_names = vec![
            (5, "Bug".to_owned()),
            (6, "Unused".to_owned()),
            (7, "Review".to_owned()),
        ];
        let groups = session_groups(
            SessionSort::Labels,
            &SortInput {
                label_names: &label_names,
                ..input(&rows, &[3, 2, 1], &[], &[], &[])
            },
        );
        assert_eq!(ids(&groups), vec![vec![3, 1], vec![1], vec![2]]);
        assert_eq!(
            headers(&groups),
            vec![
                Some(GroupHeader::Label(Some(5), "Bug".to_owned())),
                Some(GroupHeader::Label(Some(7), "Review".to_owned())),
                Some(GroupHeader::Label(None, NO_LABEL.to_owned())),
            ],
            "a label no row has draws no group"
        );
    }

    #[test]
    fn every_sort_lists_every_shown_row_once() {
        let rows = vec![
            in_workspace(labelled(in_split(row(1, "b"), 1), &[5]), 10, "w"),
            in_split(row(2, "a"), 2),
            in_split(row(3, "c"), 1),
            row(4, "d"),
        ];
        let (sp, names) = (splits(), split_names());
        let label_names = vec![(5, "Bug".to_owned())];
        // Orders also name a row the filters hide (9) and miss none shown.
        let auto = [9, 1, 4, 3, 2];
        let time = [2, 9, 3, 1, 4];
        for sort in SessionSort::ALL {
            let groups = session_groups(
                sort,
                &SortInput {
                    label_names: &label_names,
                    ..input(&rows, &auto, &time, &sp, &names)
                },
            );
            let mut listed: Vec<u32> = groups.iter().flat_map(|g| g.ids.clone()).collect();
            listed.sort_unstable();
            assert_eq!(listed, vec![1, 2, 3, 4], "{sort:?}");
            assert!(
                groups.iter().all(|g| !g.ids.is_empty()),
                "{sort:?}: an empty group"
            );
        }
    }

    #[test]
    fn auto_is_unchanged_after_every_other_sort() {
        let rows = split_rows();
        let (sp, names) = (splits(), split_names());
        let (auto, time) = ([1, 4, 3, 2], [2, 3, 4, 1]);
        let groups = |sort| session_groups(sort, &input(&rows, &auto, &time, &sp, &names));
        let before = groups(SessionSort::Auto);
        for sort in SessionSort::ALL {
            let _ = groups(sort);
            assert_eq!(groups(SessionSort::Auto), before, "after {sort:?}");
        }
        let ws_names = [(1, "b".to_owned()), (2, "a".to_owned())];
        let ws_auto = workspace_order(WorkspaceSort::Auto, &[2, 1], &[1, 2], &ws_names);
        for sort in WorkspaceSort::ALL {
            let _ = workspace_order(sort, &[2, 1], &[1, 2], &ws_names);
            assert_eq!(
                workspace_order(WorkspaceSort::Auto, &[2, 1], &[1, 2], &ws_names),
                ws_auto
            );
        }
    }

    #[test]
    fn a_closed_row_disappears_in_every_sort() {
        // Row 3 closed: the orders still name it until their next refresh.
        let rows: Vec<SortRow> = split_rows().into_iter().filter(|r| r.id != 3).collect();
        let (sp, names) = (splits(), split_names());
        for sort in SessionSort::ALL {
            let groups = session_groups(
                sort,
                &input(&rows, &[1, 4, 3, 2], &[3, 2, 1, 4], &sp, &names),
            );
            let listed: Vec<u32> = groups.iter().flat_map(|g| g.ids.clone()).collect();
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
        let names = [
            (1, "beta".to_owned()),
            (2, "Alpha".to_owned()),
            (3, "gamma".to_owned()),
        ];
        let auto = [3, 1, 2];
        let time = [2, 3, 1];
        let order = |sort| workspace_order(sort, &auto, &time, &names);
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
