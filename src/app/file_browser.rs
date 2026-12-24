use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub(super) struct FileEntry {
    pub(super) name: String,
    pub(super) path: PathBuf,
    pub(super) is_dir: bool,
}

/// Global counter for in-flight subdir load threads to prevent unbounded spawning.
static SUBDIR_IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

pub(super) struct SubdirCache<'a> {
    pub(super) map: &'a mut HashMap<PathBuf, (Arc<Vec<FileEntry>>, Instant)>,
    pub(super) ttl: Duration,
    pub(super) loading: &'a mut HashSet<PathBuf>,
    pub(super) load_tx: &'a std::sync::mpsc::Sender<(PathBuf, Vec<FileEntry>)>,
    pub(super) ctx: egui::Context,
}

const SUBDIR_CACHE_MAX: usize = 256;
const MAX_CONCURRENT_LOADS: usize = 8;

impl<'a> SubdirCache<'a> {
    pub(super) fn get_or_read(&mut self, path: &Path) -> Arc<Vec<FileEntry>> {
        if let Some((entries, t)) = self.map.get_mut(path) {
            if crate::clock::elapsed(*t) < self.ttl {
                return Arc::clone(entries);
            }
            // Stale: return old data, dispatch background refresh
            let stale = Arc::clone(entries);
            *t = crate::clock::now();
            self.dispatch_load(path);
            return stale;
        }
        // Cache miss: dispatch background load, return empty
        self.dispatch_load(path);
        if self.map.len() >= SUBDIR_CACHE_MAX {
            let oldest = self
                .map
                .iter()
                .min_by_key(|(_, (_, t))| *t)
                .map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                self.map.remove(&k);
            }
        }
        Arc::new(Vec::new())
    }

    fn dispatch_load(&mut self, path: &Path) {
        if self.loading.contains(path) {
            return;
        }
        if SUBDIR_IN_FLIGHT.load(Ordering::Relaxed) >= MAX_CONCURRENT_LOADS {
            return; // will retry next frame
        }
        self.loading.insert(path.to_path_buf());
        SUBDIR_IN_FLIGHT.fetch_add(1, Ordering::Relaxed);
        let p = path.to_path_buf();
        let tx = self.load_tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(crate::util::tracked(move || {
            let entries = list_dir_entries(&p);
            let _ = tx.send((p, entries));
            SUBDIR_IN_FLIGHT.fetch_sub(1, Ordering::Relaxed);
            ctx.request_repaint();
        }));
    }
}

pub(super) struct DirData {
    /// The repository this folder is in (its top folder), if any: the git
    /// panel's status paths are relative to it (`git_paths`).
    pub(super) git_root: Option<PathBuf>,
    pub(super) git_diff: String,
    pub(super) git_status: String,
    pub(super) git_unpushed: Vec<(String, String)>,
    pub(super) git_refresh_at: Option<Instant>,
    pub(super) merge_operation: super::git_worker::MergeOperation,
    pub(super) md_files: HashMap<PathBuf, Arc<String>>,
    pub(super) dir_entries: Arc<Vec<FileEntry>>,
}

impl DirData {
    pub(super) fn new(path: &Path) -> Self {
        let git_root = crate::util::find_git_root(path);
        let is_git = git_root.is_some();
        DirData {
            git_root,
            git_diff: String::new(),
            git_status: String::new(),
            git_unpushed: Vec::new(),
            // Made on the watcher thread, and compared with `crate::clock`
            // (`WatchState::take_pending_git_refreshes`).
            git_refresh_at: is_git.then(crate::clock::now),
            merge_operation: super::git_worker::MergeOperation::None,
            md_files: HashMap::new(),
            dir_entries: Arc::new(list_dir_entries(path)),
        }
    }

    /// Whether this folder is in a git repository.
    pub(super) fn is_git(&self) -> bool {
        self.git_root.is_some()
    }
}

pub(super) fn list_dir_entries(path: &Path) -> Vec<FileEntry> {
    let mut entries = Vec::new();
    if let Ok(rd) = std::fs::read_dir(path) {
        for e in rd.flatten() {
            let p = e.path();
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if name.starts_with('.') {
                const ALLOWED_DOTFILES: &[&str] = &[
                    ".github",
                    ".vscode",
                    ".gitignore",
                    ".gitmodules",
                    ".editorconfig",
                    ".env.example",
                    ".dockerignore",
                    ".prettierrc",
                    ".eslintrc",
                ];
                if !ALLOWED_DOTFILES.iter().any(|&a| name == a) {
                    continue;
                }
            }
            // Follow symlinks so symlinked directories show as dirs (L4)
            let is_dir = std::fs::metadata(&p).map(|m| m.is_dir()).unwrap_or(false);
            entries.push(FileEntry {
                is_dir,
                name,
                path: p,
            });
        }
    }
    entries.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.cmp(&b.name),
    });
    entries
}

pub(super) fn run_git_info(dir: &Path) -> (String, String) {
    let git =
        |args: &[&str]| -> String { super::git_cmd::git_output(args, dir).unwrap_or_default() };
    let staged = git(&["diff", "--cached", "--no-color"]);
    let unstaged = git(&["diff", "--no-color"]);
    let status = git(&["status", "--porcelain", "-u"]);
    let diff = match (staged.is_empty(), unstaged.is_empty()) {
        (true, true) => String::new(),
        (false, true) => format!("=== Staged ===\n{staged}"),
        (true, false) => format!("=== Unstaged ===\n{unstaged}"),
        (false, false) => format!("=== Staged ===\n{staged}\n=== Unstaged ===\n{unstaged}"),
    };
    (diff, status)
}

const REVEAL_HIGHLIGHT_DURATION: std::time::Duration = std::time::Duration::from_millis(1500);

pub(super) struct RevealState {
    pub(super) path: Option<PathBuf>,
    pub(super) highlight: Option<(PathBuf, std::time::Instant)>,
}

pub(super) fn render_dir_tree(
    ui: &mut egui::Ui,
    entries: &[FileEntry],
    open_editor: &mut Option<PathBuf>,
    open_terminal_at: &mut Option<PathBuf>,
    cache: &mut SubdirCache<'_>,
    drag_state: &mut super::drag::DragState,
    reveal: &mut RevealState,
) {
    use crate::theme;
    if entries.is_empty() {
        ui.label(
            egui::RichText::new("(empty directory)")
                .italics()
                .color(theme::active().overlay0)
                .size(theme::FONT_UI_MD),
        );
        return;
    }

    // Expire stale highlight
    if let Some((_, t)) = reveal.highlight.as_ref() {
        if crate::clock::elapsed(*t) >= REVEAL_HIGHLIGHT_DURATION {
            reveal.highlight = None;
        }
    }

    ui.spacing_mut().item_spacing.y = theme::SP_1;

    for entry in entries {
        let is_reveal_ancestor = reveal
            .path
            .as_ref()
            .map(|rp| rp.starts_with(&entry.path) && *rp != entry.path)
            .unwrap_or(false);
        let is_reveal_target = reveal
            .path
            .as_ref()
            .map(|rp| *rp == entry.path)
            .unwrap_or(false);
        let highlight_alpha = reveal
            .highlight
            .as_ref()
            .filter(|(p, _)| *p == entry.path)
            .map(|(_, t)| {
                let elapsed = crate::clock::elapsed(*t).as_secs_f32();
                let total = REVEAL_HIGHLIGHT_DURATION.as_secs_f32();
                (1.0 - (elapsed / total)).clamp(0.0, 1.0)
            });
        let is_highlighted = is_reveal_target || highlight_alpha.is_some();

        if entry.is_dir {
            let id = ui.make_persistent_id(&entry.path);
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                false,
            );
            if is_reveal_ancestor && !state.is_open() {
                state.set_open(true);
            }
            let chevron = if state.is_open() { "▼" } else { "▶" };
            let resp = ui
                .add(
                    egui::Label::new(
                        egui::RichText::new(format!("{} {}", chevron, entry.name))
                            .color(theme::active().fg_dir_entry)
                            .size(theme::FONT_UI_MD),
                    )
                    .truncate()
                    .sense(egui::Sense::click()),
                )
                .on_hover_text("Double-click to open terminal here");
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.double_clicked() {
                *open_terminal_at = Some(entry.path.clone());
            } else if resp.clicked() {
                state.toggle(ui);
            }
            resp.context_menu(|ui| {
                dir_entry_context_menu(ui, &entry.path);
            });
            state.show_body_indented(&resp, ui, |ui| {
                let children = cache.get_or_read(&entry.path);
                render_dir_tree(
                    ui,
                    &children,
                    open_editor,
                    open_terminal_at,
                    cache,
                    drag_state,
                    reveal,
                );
            });
        } else {
            let ext = entry
                .path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("");
            let is_md = ext == "md";
            let base_color = if is_md {
                theme::active().fg_md_file
            } else {
                theme::active().fg_other_file
            };

            let text_color = if is_highlighted {
                theme::active().accent
            } else {
                base_color
            };
            let mut label = egui::RichText::new(format!("{} {}", file_icon(ext), entry.name))
                .color(text_color)
                .size(theme::FONT_UI_MD);
            if is_highlighted {
                label = label.strong();
            }

            let resp = ui
                .add(
                    egui::Label::new(label)
                        .truncate()
                        .sense(egui::Sense::click_and_drag()),
                )
                .on_hover_text(&entry.name);

            if is_highlighted {
                let alpha = highlight_alpha.unwrap_or(1.0);
                let bg_rect = resp.rect.expand2(egui::vec2(2.0, 1.0));
                ui.painter().rect_filled(
                    bg_rect,
                    crate::theme::R_SM,
                    theme::active()
                        .accent
                        .linear_multiply(theme::BLEND_SUBTLE * alpha),
                );
            }

            if is_reveal_target {
                resp.scroll_to_me(Some(egui::Align::Center));
                reveal.highlight = Some((entry.path.clone(), crate::clock::now()));
                reveal.path = None;
                ui.ctx().request_repaint();
            }

            if highlight_alpha.is_some() {
                ui.ctx().request_repaint();
            }

            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                *open_editor = Some(entry.path.clone());
            }
            if resp.drag_started() {
                let origin = resp.interact_pointer_pos().unwrap_or_default();
                drag_state.set_payload(
                    super::drag::DragPayload::File(entry.path.clone()),
                    origin,
                    &entry.name,
                );
            }
            resp.context_menu(|ui| {
                dir_entry_context_menu(ui, &entry.path);
            });
        }
    }
}

pub(super) fn render_flat_file_list(
    ui: &mut egui::Ui,
    entries: &[FileEntry],
    root: &Path,
    open_editor: &mut Option<PathBuf>,
    open_terminal_at: &mut Option<PathBuf>,
    drag_state: &mut super::drag::DragState,
) {
    use crate::theme;
    let _ = open_terminal_at;
    if entries.is_empty() {
        ui.label(
            egui::RichText::new("No matching files")
                .italics()
                .color(theme::active().overlay0)
                .size(theme::FONT_UI_MD),
        );
        return;
    }

    ui.spacing_mut().item_spacing.y = 2.0;
    for entry in entries {
        let ext = entry
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        let is_md = ext == "md";
        let color = if is_md {
            theme::active().fg_md_file
        } else {
            theme::active().fg_other_file
        };
        let rel = entry.path.strip_prefix(root).unwrap_or(&entry.path);
        let display = rel.display().to_string();
        let resp = ui
            .add(
                egui::Label::new(
                    egui::RichText::new(format!("{} {}", file_icon(ext), display))
                        .color(color)
                        .size(theme::FONT_UI_MD),
                )
                .truncate()
                .sense(egui::Sense::click_and_drag()),
            )
            .on_hover_text(entry.path.display().to_string());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            *open_editor = Some(entry.path.clone());
        }
        if resp.drag_started() && !entry.is_dir {
            let origin = resp.interact_pointer_pos().unwrap_or_default();
            drag_state.set_payload(
                super::drag::DragPayload::File(entry.path.clone()),
                origin,
                &display,
            );
        }
        resp.context_menu(|ui| {
            dir_entry_context_menu(ui, &entry.path);
        });
    }
}

pub(super) fn is_supported_text_file(_path: &Path, content: &str) -> bool {
    if content.is_empty() {
        return true;
    }
    if content.len() >= 2_000_000 {
        return false;
    }
    let bytes = content.as_bytes();
    // Check first 8KB for binary indicators
    let check_len = bytes.len().min(8192);
    let sample = &bytes[..check_len];
    // Null bytes are a definitive binary signal
    if sample.contains(&0) {
        return false;
    }
    // High ratio of non-text control chars indicates binary (PDF, images, etc.)
    let control_count = sample
        .iter()
        .filter(|&&b| b < 0x20 && b != b'\n' && b != b'\r' && b != b'\t' && b != 0x1b)
        .count();
    let threshold = check_len / 8;
    control_count <= threshold
}

fn dir_entry_context_menu(ui: &mut egui::Ui, path: &Path) {
    if ui.button("Copy path").clicked() {
        let text = path.display().to_string();
        std::thread::spawn(crate::util::tracked(move || {
            let _ = crate::desktop::desktop().set_clipboard(text);
        }));
        ui.close();
    }
    if ui
        .button(crate::util::REVEAL_IN_FILE_MANAGER_LABEL)
        .clicked()
    {
        crate::desktop::desktop().reveal(path);
        ui.close();
    }
}

pub(super) fn file_icon(ext: &str) -> &'static str {
    match ext {
        "rs" => "⚙",
        "md" => "📝",
        "toml" | "yaml" | "yml" => "≡",
        "json" => "≡",
        "txt" => "≡",
        "sh" | "bat" | "ps1" | "cmd" => "▸",
        "py" => "▸",
        "js" | "ts" | "jsx" | "tsx" => "▸",
        _ => "·",
    }
}
