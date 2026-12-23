//! Where every title bar item goes, on every platform (pure).
//!
//! Left to right: sidebar toggle (the left corner), switcher ⇆ (+ its
//! shortcut hint), recently closed; in the middle Back ←, Forward → and the
//! title, centred on the bar as one group; then the update pill, the system
//! monitor, shortcuts ⌨ (+ hint), settings ⚙ and the explorer toggle (the
//! right corner). The window controls sit outside all of these: the traffic
//! lights at the left on macOS, – □ × at the right elsewhere. When the bar
//! is too narrow, the hints give way first, then the system monitor, then
//! the update pill, so the title keeps `TITLEBAR_MIN_TITLE_W`; the buttons
//! never do. A title too long to centre slides right up to the left
//! buttons and is cut at the right ones. Narrower still (a zoomed-in
//! window), the buttons share what is left: nothing ever overlaps.

use crate::theme;
use egui::{pos2, Rect};

/// What the title bar has to hold this frame.
#[derive(Clone, Copy, Debug)]
pub(super) struct TitlebarNeeds {
    pub(super) row: Rect,
    /// Window controls: left of everything on a Mac, right elsewhere.
    pub(super) controls_left: f32,
    pub(super) controls_right: f32,
    pub(super) button_w: f32,
    /// Shortcut hints beside their icons; 0 = none.
    pub(super) switcher_hint_w: f32,
    pub(super) shortcuts_hint_w: f32,
    pub(super) sys_monitor: bool,
    pub(super) update_pill: bool,
    /// The title's laid-out width.
    pub(super) title_w: f32,
}

/// Every item's place, full bar height; an absent one is `None`.
#[derive(Clone, Copy, Debug)]
pub(super) struct TitlebarLayout {
    pub(super) sidebar: Rect,
    pub(super) switcher: Rect,
    pub(super) closed_sessions: Rect,
    /// Back ← and Forward →, just before the title: actions, not view
    /// toggles, so they are not in `buttons()`.
    pub(super) back: Rect,
    pub(super) forward: Rect,
    /// The title, drawn from its left edge and cut at its right.
    pub(super) title: Rect,
    pub(super) update_pill: Option<Rect>,
    pub(super) sys_monitor: Option<Rect>,
    pub(super) shortcuts: Rect,
    pub(super) settings: Rect,
    pub(super) explorer: Rect,
    /// False when the hints gave way.
    pub(super) hints: bool,
}

/// Buttons that are always there: sidebar, switcher, recently closed,
/// shortcuts, settings, explorer.
pub(super) const BUTTON_COUNT: usize = 6;

/// Every button the bar holds: the view toggles, Back and Forward.
const ALL_BUTTONS: usize = BUTTON_COUNT + 2;

/// Which of the optional items are shown.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Extras {
    hints: bool,
    sys_monitor: bool,
    update_pill: bool,
}

impl Extras {
    /// From everything asked for down to nothing, in the order they give way.
    fn in_give_way_order(needs: &TitlebarNeeds) -> [Self; 4] {
        let (m, p) = (needs.sys_monitor, needs.update_pill);
        [
            Self {
                hints: true,
                sys_monitor: m,
                update_pill: p,
            },
            Self {
                hints: false,
                sys_monitor: m,
                update_pill: p,
            },
            Self {
                hints: false,
                sys_monitor: false,
                update_pill: p,
            },
            Self {
                hints: false,
                sys_monitor: false,
                update_pill: false,
            },
        ]
    }

    /// Width the extras take, gaps included.
    fn width(self, needs: &TitlebarNeeds) -> f32 {
        let hints = if self.hints {
            needs.switcher_hint_w + needs.shortcuts_hint_w
        } else {
            0.0
        };
        let monitor = if self.sys_monitor {
            theme::SYSMON_W
        } else {
            0.0
        };
        let pill = if self.update_pill {
            theme::UPDATE_BTN_W + theme::TITLEBAR_ICON_GAP
        } else {
            0.0
        };
        hints + monitor + pill
    }
}

/// `width` wide, ending at `right`, full height of `row`.
fn ending_at(row: Rect, right: f32, width: f32) -> Rect {
    Rect::from_min_max(pos2(right - width, row.min.y), pos2(right, row.max.y))
}

/// `width` wide, starting at `left`, full height of `row`.
fn starting_at(row: Rect, left: f32, width: f32) -> Rect {
    Rect::from_min_max(pos2(left, row.min.y), pos2(left + width, row.max.y))
}

impl TitlebarLayout {
    /// The six buttons, left to right: sidebar, switcher, recently closed,
    /// shortcuts, settings, explorer.
    pub(super) fn buttons(&self) -> [Rect; BUTTON_COUNT] {
        [
            self.sidebar,
            self.switcher,
            self.closed_sessions,
            self.shortcuts,
            self.settings,
            self.explorer,
        ]
    }

    pub(super) fn new(needs: &TitlebarNeeds) -> Self {
        let row = needs.row;
        let left = row.min.x + needs.controls_left;
        let right = (row.max.x - needs.controls_right).max(left);
        let room = right - left;
        let gap = theme::TITLEBAR_ICON_GAP;
        let button_w = needs.button_w.min(room / ALL_BUTTONS as f32);
        // Gaps: after the left buttons, between → and the title, before the
        // right buttons.
        let fixed = ALL_BUTTONS as f32 * button_w + 3.0 * gap + theme::TITLEBAR_MIN_TITLE_W;
        let extras = Extras::in_give_way_order(needs)
            .into_iter()
            .find(|e| fixed + e.width(needs) <= room)
            .unwrap_or(Extras {
                hints: false,
                sys_monitor: false,
                update_pill: false,
            });
        let hint = |w: f32| if extras.hints { w } else { 0.0 };

        let sidebar = starting_at(row, left, button_w);
        let switcher = starting_at(row, sidebar.max.x, button_w + hint(needs.switcher_hint_w));
        let closed_sessions = starting_at(row, switcher.max.x, button_w);

        let explorer = ending_at(row, right, button_w);
        let settings = ending_at(row, explorer.min.x, button_w);
        let shortcuts = ending_at(row, settings.min.x, button_w + hint(needs.shortcuts_hint_w));
        let sys_monitor = extras
            .sys_monitor
            .then(|| ending_at(row, shortcuts.min.x, theme::SYSMON_W));
        let pill_right = sys_monitor.map_or(shortcuts.min.x, |r| r.min.x) - gap;
        let update_pill = extras
            .update_pill
            .then(|| ending_at(row, pill_right, theme::UPDATE_BTN_W));

        // The middle: ← → title, centred on the bar while it fits.
        let middle_right_edge = update_pill
            .or(sys_monitor)
            .map_or(shortcuts.min.x, |r| r.min.x);
        let arrows_w = 2.0 * button_w;
        // With the buttons squeezed to fill the bar, the gaps shrink first.
        let slack = (middle_right_edge - closed_sessions.max.x - arrows_w).max(0.0);
        let mid_gap = gap.min(slack / 3.0);
        let middle_left = closed_sessions.max.x + mid_gap;
        let middle_right = (middle_right_edge - mid_gap).max(middle_left);
        let title_w = needs.title_w.max(0.0);
        let group_w = arrows_w + mid_gap + title_w;
        let latest_start = (middle_right - group_w).max(middle_left);
        // Not `clamp`, which panics on a NaN bound: a title bar never may.
        let start = (row.center().x - group_w / 2.0)
            .max(middle_left)
            .min(latest_start);
        let back = starting_at(row, start, button_w);
        let forward = starting_at(row, back.max.x, button_w);
        let title_left = (forward.max.x + mid_gap).min(middle_right);
        // Never negative: rounding could put its right edge a hair before
        // its left.
        let title_right = (title_left + title_w).min(middle_right).max(title_left);
        let title = Rect::from_min_max(pos2(title_left, row.min.y), pos2(title_right, row.max.y));

        Self {
            sidebar,
            switcher,
            closed_sessions,
            back,
            forward,
            title,
            update_pill,
            sys_monitor,
            shortcuts,
            settings,
            explorer,
            hints: extras.hints,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HINT_W: f32 = 60.0;
    /// A usual title: a session name and its workspace.
    const TITLE_W: f32 = 220.0;
    /// Longer than any bar.
    const LONG_TITLE_W: f32 = 5000.0;

    fn row(width: f32) -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(width, theme::TITLEBAR_H))
    }

    fn mac(width: f32) -> TitlebarNeeds {
        TitlebarNeeds {
            row: row(width),
            controls_left: theme::MAC_TRAFFIC_LIGHTS_W,
            controls_right: 0.0,
            button_w: theme::MAC_TITLEBAR_BTN_W,
            switcher_hint_w: HINT_W,
            shortcuts_hint_w: HINT_W,
            sys_monitor: true,
            update_pill: true,
            title_w: TITLE_W,
        }
    }

    fn pc(width: f32) -> TitlebarNeeds {
        TitlebarNeeds {
            controls_left: 0.0,
            controls_right: 3.0 * theme::TITLEBAR_BTN_W,
            button_w: theme::TITLEBAR_BTN_W,
            ..mac(width)
        }
    }

    fn items(l: &TitlebarLayout) -> Vec<(&'static str, Rect)> {
        let mut v = vec![
            ("sidebar", l.sidebar),
            ("switcher", l.switcher),
            ("closed_sessions", l.closed_sessions),
            ("back", l.back),
            ("forward", l.forward),
            ("title", l.title),
            ("shortcuts", l.shortcuts),
            ("settings", l.settings),
            ("explorer", l.explorer),
        ];
        v.extend(l.update_pill.map(|r| ("update_pill", r)));
        v.extend(l.sys_monitor.map(|r| ("sys_monitor", r)));
        v
    }

    fn assert_no_overlap(needs: &TitlebarNeeds) {
        let l = TitlebarLayout::new(needs);
        let all = items(&l);
        let inner_min = needs.row.min.x + needs.controls_left;
        // A bar narrower than its window controls leaves no room at all.
        let inner_max = (needs.row.max.x - needs.controls_right).max(inner_min);
        let w = needs.row.width();
        for (name, r) in &all {
            assert!(r.width() >= 0.0, "{name} has negative width at {w}");
            assert!(
                r.min.x >= inner_min - f32::EPSILON && r.max.x <= inner_max + 0.001,
                "{name} {r:?} leaves the bar or covers the window controls at {w}"
            );
            assert_eq!(r.min.y, needs.row.min.y, "{name} top at {w}");
            assert_eq!(r.max.y, needs.row.max.y, "{name} bottom at {w}");
        }
        for (i, (a_name, a)) in all.iter().enumerate() {
            for (b_name, b) in &all[i + 1..] {
                assert!(
                    a.max.x <= b.min.x + 0.001 || b.max.x <= a.min.x + 0.001,
                    "{a_name} {a:?} overlaps {b_name} {b:?} at {w}"
                );
            }
        }
    }

    #[test]
    fn nothing_overlaps_at_any_width() {
        for platform in [mac as fn(f32) -> TitlebarNeeds, pc] {
            let mut width = 427.0;
            while width <= 2560.0 {
                for hint in [0.0, HINT_W] {
                    for sys_monitor in [false, true] {
                        for update_pill in [false, true] {
                            for title_w in [0.0, TITLE_W, LONG_TITLE_W] {
                                assert_no_overlap(&TitlebarNeeds {
                                    switcher_hint_w: hint,
                                    shortcuts_hint_w: hint,
                                    sys_monitor,
                                    update_pill,
                                    title_w,
                                    ..platform(width)
                                });
                            }
                        }
                    }
                }
                width += 7.0;
            }
        }
    }

    /// A window zoomed in far enough has fewer points than the buttons
    /// need: they get narrower rather than piling up.
    #[test]
    fn a_bar_narrower_than_its_buttons_still_has_no_overlap() {
        for width in [0.0, 60.0, 150.0, 300.0, 396.0] {
            for title_w in [0.0, TITLE_W, LONG_TITLE_W] {
                assert_no_overlap(&TitlebarNeeds {
                    title_w,
                    ..mac(width)
                });
                assert_no_overlap(&TitlebarNeeds {
                    title_w,
                    ..pc(width)
                });
            }
        }
    }

    #[test]
    fn closed_sessions_is_beside_the_switcher_on_every_platform() {
        for needs in [mac(1280.0), pc(1280.0)] {
            let l = TitlebarLayout::new(&needs);
            assert_eq!(l.closed_sessions.min.x, l.switcher.max.x);
            assert_eq!(l.switcher.min.x, l.sidebar.max.x);
            assert_eq!(l.closed_sessions.width(), needs.button_w);
        }
    }

    /// ← → sit right before the title, the title one gap after →, whatever
    /// its length.
    #[test]
    fn the_arrows_sit_just_before_the_title() {
        for needs in [mac(1280.0), pc(1280.0)] {
            for title_w in [0.0, TITLE_W, LONG_TITLE_W] {
                let l = TitlebarLayout::new(&TitlebarNeeds { title_w, ..needs });
                assert_eq!(l.back.width(), needs.button_w);
                assert_eq!(
                    l.title.min.x,
                    l.forward.max.x + theme::TITLEBAR_ICON_GAP,
                    "title {title_w}"
                );
                assert!(l.back.min.x > l.closed_sessions.max.x, "title {title_w}");
            }
        }
    }

    /// With room, ← → and the title are centred on the bar as one group,
    /// and the title gets its whole width.
    #[test]
    fn the_arrows_and_title_are_centred_on_the_bar() {
        for platform in [mac(1280.0), pc(1280.0)] {
            // The monitor and pill would push it left at this width.
            let needs = TitlebarNeeds {
                sys_monitor: false,
                update_pill: false,
                ..platform
            };
            let l = TitlebarLayout::new(&needs);
            let mid = (l.back.min.x + l.title.max.x) / 2.0;
            assert!((mid - needs.row.center().x).abs() < 0.01, "{mid}");
            assert_eq!(l.title.width(), TITLE_W);
        }
    }

    /// A title too long to centre moves left as far as the left buttons
    /// allow and is cut at the right ones; ← never covers recently closed.
    #[test]
    fn a_long_title_slides_left_and_is_cut_at_the_right_buttons() {
        let needs = TitlebarNeeds {
            title_w: LONG_TITLE_W,
            ..pc(1280.0)
        };
        let l = TitlebarLayout::new(&needs);
        let gap = theme::TITLEBAR_ICON_GAP;
        assert_eq!(l.back.min.x, l.closed_sessions.max.x + gap);
        let right_buttons = l.update_pill.or(l.sys_monitor).unwrap_or(l.shortcuts);
        assert_eq!(l.title.max.x, right_buttons.min.x - gap);
    }

    /// A title a bit wider than centring allows stops at the right buttons,
    /// shifted left only as far as needed.
    #[test]
    fn a_title_that_almost_fits_is_shifted_only_as_needed() {
        let base = TitlebarLayout::new(&pc(1280.0));
        let right_end = base.update_pill.unwrap().min.x - theme::TITLEBAR_ICON_GAP;
        // Centred, this title would run past the right buttons by 40.
        let centred_room = 2.0 * (right_end - pc(1280.0).row.center().x);
        let title_w = centred_room - 2.0 * pc(1280.0).button_w - theme::TITLEBAR_ICON_GAP + 40.0;
        let l = TitlebarLayout::new(&TitlebarNeeds {
            title_w,
            ..pc(1280.0)
        });
        assert!((l.title.max.x - right_end).abs() < 0.01);
        assert!((l.title.width() - title_w).abs() < 0.01);
        assert!(l.back.min.x > l.closed_sessions.max.x + theme::TITLEBAR_ICON_GAP);
    }

    #[test]
    fn forward_follows_back() {
        for needs in [mac(1280.0), pc(1280.0)] {
            let l = TitlebarLayout::new(&needs);
            assert_eq!(l.forward.min.x, l.back.max.x);
            assert_eq!(l.forward.width(), needs.button_w);
        }
    }

    /// The reported bug: on macOS the shortcuts button was drawn over the
    /// recently-closed button.
    #[test]
    fn mac_closed_sessions_is_not_under_the_shortcuts_button() {
        let l = TitlebarLayout::new(&TitlebarNeeds {
            switcher_hint_w: 40.0,
            shortcuts_hint_w: 40.0,
            ..mac(1280.0)
        });
        assert!(!l.closed_sessions.intersects(l.shortcuts.shrink(0.5)));
        assert!(l.closed_sessions.max.x < l.title.min.x);
        assert!(l.title.max.x < l.shortcuts.min.x);
    }

    #[test]
    fn everything_shows_when_there_is_room() {
        for needs in [mac(1600.0), pc(1600.0)] {
            let l = TitlebarLayout::new(&needs);
            assert!(l.hints && l.sys_monitor.is_some() && l.update_pill.is_some());
            assert_eq!(l.switcher.width(), needs.button_w + HINT_W);
            assert_eq!(l.shortcuts.width(), needs.button_w + HINT_W);
            assert!(l.title.width() >= theme::TITLEBAR_MIN_TITLE_W);
        }
    }

    #[test]
    fn extras_give_way_in_order() {
        // (hints, monitor, pill) shown, from wide to narrow.
        let mut seen: Vec<(bool, bool, bool)> = Vec::new();
        let mut width = 1600.0;
        while width >= 300.0 {
            let needs = pc(width);
            let l = TitlebarLayout::new(&needs);
            let state = (l.hints, l.sys_monitor.is_some(), l.update_pill.is_some());
            if seen.last() != Some(&state) {
                seen.push(state);
            }
            // No button ever goes: each keeps its full width while extras remain.
            if state != (false, false, false) {
                for r in [
                    l.sidebar,
                    l.back,
                    l.forward,
                    l.closed_sessions,
                    l.settings,
                    l.explorer,
                ] {
                    assert_eq!(r.width(), needs.button_w, "at {width}");
                }
            }
            width -= 1.0;
        }
        assert_eq!(
            seen,
            vec![
                (true, true, true),
                (false, true, true),
                (false, false, true),
                (false, false, false),
            ]
        );
    }

    #[test]
    fn buttons_are_listed_left_to_right() {
        for needs in [mac(1280.0), pc(1280.0)] {
            let b = TitlebarLayout::new(&needs).buttons();
            assert!(b.windows(2).all(|w| w[0].max.x <= w[1].min.x), "{b:?}");
        }
    }

    #[test]
    fn long_hints_give_way() {
        let needs = TitlebarNeeds {
            switcher_hint_w: 400.0,
            ..pc(theme::MIN_WINDOW_W)
        };
        let l = TitlebarLayout::new(&needs);
        assert!(!l.hints);
        assert_eq!(l.switcher.width(), needs.button_w);
        assert_no_overlap(&needs);
    }

    #[test]
    fn hidden_extras_take_no_room() {
        let needs = TitlebarNeeds {
            sys_monitor: false,
            update_pill: false,
            title_w: LONG_TITLE_W,
            ..pc(1280.0)
        };
        let l = TitlebarLayout::new(&needs);
        assert_eq!(l.sys_monitor, None);
        assert_eq!(l.update_pill, None);
        assert_eq!(l.title.max.x, l.shortcuts.min.x - theme::TITLEBAR_ICON_GAP);
    }

    /// The panel toggles are in the corners: the sidebar's first at the
    /// left, the explorer's last at the right, settings just before it.
    #[test]
    fn the_panel_toggles_are_in_the_corners() {
        let needs = pc(1280.0);
        let l = TitlebarLayout::new(&needs);
        assert_eq!(l.explorer.max.x, needs.row.max.x - needs.controls_right);
        assert_eq!(l.settings.max.x, l.explorer.min.x);
        assert_eq!(l.shortcuts.max.x, l.settings.min.x);
        assert_eq!(l.sidebar.min.x, needs.row.min.x);
        let m = mac(1280.0);
        let l = TitlebarLayout::new(&m);
        assert_eq!(l.explorer.max.x, m.row.max.x);
        assert_eq!(l.sidebar.min.x, m.row.min.x + theme::MAC_TRAFFIC_LIGHTS_W);
    }
}
