//! The right panel's tab strip, and the menu of several Markdown files.

use super::actions::{RightPanelAction, TabAction};
use super::data::RightPanelData;
use super::markdown_tab::{md_files_menu, md_tab_label};
use super::view::RightPanelParts;
use crate::app::pane::RightTab;
use crate::app::shortcut_tips::shortcut_tooltip;
use crate::shortcuts::AppAction;
use crate::ui_kit::{Tab, TabStrip, TabTrailing};

/// The places of the tabs in the strip.
const DIRECTORY_TAB: usize = 0;
const GIT_TAB: usize = 1;
const MARKDOWN_TAB: usize = 2;

pub(in crate::app) fn show(
    ui: &mut egui::Ui,
    data: &RightPanelData,
    parts: &RightPanelParts<'_>,
    actions: &mut Vec<RightPanelAction>,
) {
    let files = &data.md_tabs;
    let several = files.len() > 1;
    let popup_id = parts.id("md_tabs_popup");
    let menu_open = several && egui::Popup::is_id_open(ui.ctx(), popup_id);
    let shown = match &data.tab {
        RightTab::Markdown(path) => Some(path),
        _ => None,
    };
    let md_label = md_tab_label(shown, files);
    let git_label = match data.git_changes {
        0 => std::borrow::Cow::Borrowed("Git Diff"),
        changes => format!("Git Diff ({changes})").into(),
    };
    let tip = |desc, action| shortcut_tooltip(parts.shortcuts, desc, action);
    let hover_id = parts.id("right_tab_hover");
    let tabs = [
        Some(
            Tab::new(hover_id.with(DIRECTORY_TAB), "Directory")
                .tip(tip("Directory", AppAction::RightTabDirectory)),
        ),
        data.is_git.then(|| {
            Tab::new(hover_id.with(GIT_TAB), &git_label)
                .tip(tip("Git changes", AppAction::RightTabGitDiff))
        }),
        md_label.as_deref().map(|label| {
            let trailing = if files.len() == 1 {
                TabTrailing::Close {
                    tip: tip("Close tab", AppAction::CloseCurrentPane),
                }
            } else {
                TabTrailing::Menu { open: menu_open }
            };
            Tab::new(hover_id.with(MARKDOWN_TAB), label).trailing(trailing)
        }),
    ];
    let strip = TabStrip::new(parts.id("right_tab_bar"), tabs)
        .active(Some(match data.tab {
            RightTab::Directory => DIRECTORY_TAB,
            RightTab::GitDiff => GIT_TAB,
            RightTab::Markdown(_) => MARKDOWN_TAB,
        }))
        .show(ui);

    let mut choose = |tab| actions.push(RightPanelAction::Tab(TabAction::Choose(tab)));
    match strip.selected() {
        Some(DIRECTORY_TAB) => choose(RightTab::Directory),
        Some(GIT_TAB) => choose(RightTab::GitDiff),
        Some(MARKDOWN_TAB) if files.len() == 1 => choose(RightTab::Markdown(files[0].clone())),
        _ => {}
    }
    if strip.closed() == Some(MARKDOWN_TAB) {
        let close = TabAction::CloseMarkdown(files[0].clone());
        actions.push(RightPanelAction::Tab(close));
    }

    if let Some(tab) = strip.tabs[MARKDOWN_TAB].as_ref().filter(|_| several) {
        let choice = md_files_menu(tab, popup_id, files, shown);
        let asked = [
            choice
                .show
                .map(|path| TabAction::Choose(RightTab::Markdown(path))),
            choice.close.map(TabAction::CloseMarkdown),
            choice.close_all.then_some(TabAction::CloseAllMarkdown),
        ];
        actions.extend(asked.into_iter().flatten().map(RightPanelAction::Tab));
    }
}
