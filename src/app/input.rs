/// Whether the OS copy key doubles as SIGINT when nothing is selected.
/// Elsewhere it is Ctrl+C; on macOS it is Cmd+C, which must never interrupt.
pub(super) const COPY_KEY_INTERRUPTS: bool = !cfg!(target_os = "macos");
/// ETX, what Ctrl+C sends a terminal (the shell turns it into SIGINT).
pub(super) const INTERRUPT_BYTE: u8 = 0x03;

/// Held while clicking to open a URL or path: Cmd on macOS (where Ctrl+click
/// means right-click), Ctrl elsewhere. Shift is reserved for selection.
pub(super) fn is_link_modifier(modifiers: &egui::Modifiers) -> bool {
    modifiers.command && !modifiers.shift
}

/// Option+letter arrives as a key press (sent as a Meta sequence) immediately
/// followed by its composed text. Only the Meta sequence may reach the shell,
/// or a stray character is typed alongside it. Other text in the same frame is
/// genuine typing and must be kept.
pub(super) fn follows_translated_alt_key(events: &[egui::Event], index: usize) -> bool {
    let previous = index.checked_sub(1).and_then(|i| events.get(i));
    matches!(
        previous,
        Some(egui::Event::Key { key, pressed: true, modifiers, .. })
            if modifiers.alt && key_to_pty_bytes(key, modifiers, false).is_some()
    )
}

/// Ctrl+Tab or Ctrl+Shift+Tab, pressed or released.
pub(super) fn is_ctrl_tab(event: &egui::Event) -> bool {
    matches!(
        event,
        egui::Event::Key { key: egui::Key::Tab, modifiers, .. } if modifiers.ctrl || modifiers.command
    )
}

/// Move every Ctrl+Tab event out of `events` into `held`, in order. A focused
/// text box must never see Ctrl+Tab (egui would type a tab or move focus);
/// the held events go to the layout shortcuts instead.
pub(super) fn hold_ctrl_tab(events: &mut Vec<egui::Event>, held: &mut Vec<egui::Event>) {
    events.retain(|event| {
        if is_ctrl_tab(event) {
            held.push(event.clone());
            return false;
        }
        true
    });
}

const ESC: u8 = 0x1b;

/// 0–25 for the letter keys.
fn letter_index(key: &egui::Key) -> Option<u8> {
    let (first, last) = (egui::Key::A as u8, egui::Key::Z as u8);
    let key = *key as u8;
    (first..=last).contains(&key).then(|| key - first)
}

/// The control character Ctrl with `key` types: the letters, and what
/// terminals have always sent for the keys with `@ [ \ ] ^ _` on them (some
/// of those need Shift).
fn control_byte(key: &egui::Key, shift: bool) -> Option<u8> {
    use egui::Key::*;
    const NUL: u8 = 0;
    const FS: u8 = 0x1c;
    const GS: u8 = 0x1d;
    const RS: u8 = 0x1e;
    const US: u8 = 0x1f;
    const LF: u8 = b'\n';
    match key {
        Space | Num2 => return Some(NUL),
        Num6 => return Some(RS),
        Minus if shift => return Some(US),
        _ if shift => return None,
        _ => {}
    }
    match key {
        Enter => Some(LF),
        OpenBracket => Some(ESC),
        Backslash => Some(FS),
        CloseBracket => Some(GS),
        Slash => Some(US),
        _ => letter_index(key).map(|letter| letter + 1),
    }
}

/// The key press an `Event::Cut` stands for: Ctrl+X, or on Windows also
/// Shift+Delete. None on macOS, where ⌘X means nothing to a terminal.
pub(super) fn cut_key(modifiers: &egui::Modifiers) -> Option<(egui::Key, egui::Modifiers)> {
    if cfg!(target_os = "macos") {
        return None;
    }
    if modifiers.shift {
        return Some((egui::Key::Delete, *modifiers));
    }
    Some((egui::Key::X, egui::Modifiers::CTRL))
}

/// What a key press sends a terminal. `app_cursor_keys`: the program there
/// asked for the arrows, Home and End in their other form (`?1h`).
pub(super) fn key_to_pty_bytes(
    key: &egui::Key,
    modifiers: &egui::Modifiers,
    app_cursor_keys: bool,
) -> Option<Vec<u8>> {
    use egui::Key::*;
    // Cmd combinations belong to the app and the OS, never to the shell.
    if modifiers.mac_cmd {
        return None;
    }
    let ctrl = modifiers.ctrl;
    let shift = modifiers.shift;
    let alt = modifiers.alt;

    if ctrl && !alt {
        if let Some(byte) = control_byte(key, shift) {
            return Some(vec![byte]);
        }
    }

    if alt && !ctrl && !shift {
        if let Some(letter) = letter_index(key) {
            return Some(vec![ESC, b'a' + letter]);
        }
    }

    if alt && !ctrl && *key == Backspace {
        return Some(vec![0x1b, 0x7f]);
    }

    let arrow_mod: Option<u8> = match (shift, alt, ctrl) {
        (true, false, false) => Some(b'2'),
        (false, true, false) => Some(b'3'),
        (true, true, false) => Some(b'4'),
        (false, false, true) => Some(b'5'),
        (true, false, true) => Some(b'6'),
        (false, true, true) => Some(b'7'),
        (true, true, true) => Some(b'8'),
        _ => None,
    };
    let arrow: Option<u8> = match key {
        ArrowUp => Some(b'A'),
        ArrowDown => Some(b'B'),
        ArrowRight => Some(b'C'),
        ArrowLeft => Some(b'D'),
        _ => None,
    };
    if let (Some(m), Some(direction)) = (arrow_mod, arrow) {
        return Some(vec![ESC, b'[', b'1', b';', m, direction]);
    }
    let cursor_key = arrow.or(match key {
        Home => Some(b'H'),
        End => Some(b'F'),
        _ => None,
    });
    if let Some(cursor_key) = cursor_key {
        let introducer = if app_cursor_keys && arrow_mod.is_none() {
            b'O'
        } else {
            b'['
        };
        return Some(vec![ESC, introducer, cursor_key]);
    }

    Some(match key {
        Enter => b"\r".to_vec(),
        Backspace => b"\x7f".to_vec(),
        Tab if !shift => b"\t".to_vec(),
        Tab => b"\x1b[Z".to_vec(),
        Escape => b"\x1b".to_vec(),
        PageUp => b"\x1b[5~".to_vec(),
        PageDown => b"\x1b[6~".to_vec(),
        Delete => b"\x1b[3~".to_vec(),
        Insert => b"\x1b[2~".to_vec(),
        F1 => b"\x1bOP".to_vec(),
        F2 => b"\x1bOQ".to_vec(),
        F3 => b"\x1bOR".to_vec(),
        F4 => b"\x1bOS".to_vec(),
        F5 => b"\x1b[15~".to_vec(),
        F6 => b"\x1b[17~".to_vec(),
        F7 => b"\x1b[18~".to_vec(),
        F8 => b"\x1b[19~".to_vec(),
        F9 => b"\x1b[20~".to_vec(),
        F10 => b"\x1b[21~".to_vec(),
        F11 => b"\x1b[23~".to_vec(),
        F12 => b"\x1b[24~".to_vec(),
        _ => return None,
    })
}

/// Bracketed-paste start and end markers (`?2004h` mode).
const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";
/// The control characters a bracketed paste keeps. ESC could begin an end
/// marker, and Ctrl+C, Ctrl+Z or Ctrl+\ make a shell drop the paste: what
/// follows would count as typed and run by itself.
const PASTED_CONTROLS: [char; 3] = ['\t', '\n', '\r'];

/// The bytes that paste `text` into a terminal: wrapped in bracketed-paste
/// markers when the program running there turned that mode on, so it can
/// tell pasted text from typing. Without them a line break is sent as the
/// Enter key sends it: to a program that reads keys, a line feed is Ctrl+J.
pub(super) fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    if !bracketed {
        return text.replace("\r\n", "\r").replace('\n', "\r").into_bytes();
    }
    let mut bytes = Vec::with_capacity(PASTE_START.len() + text.len() + PASTE_END.len());
    bytes.extend_from_slice(PASTE_START);
    let may_be_pasted = |c: &char| !c.is_control() || PASTED_CONTROLS.contains(c);
    let kept: String = text.chars().filter(may_be_pasted).collect();
    bytes.extend_from_slice(kept.as_bytes());
    bytes.extend_from_slice(PASTE_END);
    bytes
}

pub(super) fn shell_quote_path(path: &std::path::Path) -> String {
    let s = path.to_string_lossy();

    #[cfg(target_os = "windows")]
    {
        let needs_quoting = s.contains(' ')
            || s.contains('&')
            || s.contains('(')
            || s.contains(')')
            || s.contains('^')
            || s.contains('|')
            || s.contains('$')
            || s.contains('`')
            || s.contains('{')
            || s.contains('}')
            || s.contains(';');
        if needs_quoting {
            // Use single quotes for PowerShell safety (no variable expansion)
            format!("'{}'", s.replace('\'', "''"))
        } else {
            s.into_owned()
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let needs_quoting = s.chars().any(|c| {
            matches!(
                c,
                ' ' | '\t'
                    | '!'
                    | '"'
                    | '#'
                    | '$'
                    | '&'
                    | '\''
                    | '('
                    | ')'
                    | '*'
                    | ';'
                    | '<'
                    | '>'
                    | '?'
                    | '['
                    | '\\'
                    | ']'
                    | '^'
                    | '`'
                    | '{'
                    | '|'
                    | '}'
                    | '~'
            )
        });
        if needs_quoting {
            format!("'{}'", s.replace('\'', "'\\''"))
        } else {
            s.into_owned()
        }
    }
}

/// How a program asked to be told where the mouse is.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum MouseEncoding {
    /// A byte per coordinate.
    #[default]
    Bytes,
    /// A character per coordinate (`?1005h`).
    Utf8,
    /// Numbers written out (`?1006h`).
    Sgr,
}

impl MouseEncoding {
    /// The last column or row it can name, counted from 0.
    pub(super) fn last_place(self) -> u16 {
        match self {
            Self::Bytes => 222,
            Self::Utf8 => 2014,
            Self::Sgr => u16::MAX - 1,
        }
    }
}

/// The report of a mouse button at a cell; `None` when `encoding` can't name
/// the cell: the program would take it for another one.
pub(super) fn mouse_event_bytes(
    btn: u8,
    col: u16,
    row: u16,
    pressed: bool,
    encoding: MouseEncoding,
) -> Option<Vec<u8>> {
    if col.max(row) > encoding.last_place() {
        return None;
    }
    if encoding == MouseEncoding::Sgr {
        let end = if pressed { 'M' } else { 'm' };
        return Some(format!("\x1b[<{btn};{};{}{end}", col + 1, row + 1).into_bytes());
    }
    // These forms can't say which button was let go.
    const BUTTON_BITS: u8 = 0b11;
    /// Added to every number, so that none is a control character.
    const FIRST_PRINTABLE: u16 = 32;
    let btn = if pressed { btn } else { btn | BUTTON_BITS };
    let mut bytes = b"\x1b[M".to_vec();
    for number in [u16::from(btn), col + 1, row + 1] {
        let code = number + FIRST_PRINTABLE;
        match (encoding, u8::try_from(code)) {
            (MouseEncoding::Bytes, Ok(byte)) => bytes.push(byte),
            _ => {
                let c = char::from_u32(code.into())?;
                bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
            }
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_is_bracketed_only_when_the_program_asked() {
        assert_eq!(paste_bytes("a b", false), b"a b");
        assert_eq!(paste_bytes("a b", true), b"\x1b[200~a b\x1b[201~");
        assert_eq!(paste_bytes("", true), b"\x1b[200~\x1b[201~");
    }

    #[test]
    fn pasted_text_can_not_end_the_paste_itself() {
        let nested = "ls\x1b[20\x1b[201~1~\nrm x\n";
        assert_eq!(
            paste_bytes(nested, true),
            b"\x1b[200~ls[20[201~1~\nrm x\n\x1b[201~"
        );
        // Every control character there is, Ctrl+C, Ctrl+Z and Ctrl+\ too.
        let controls: String = (0..=0x9f_u8)
            .map(char::from)
            .filter(|c| c.is_control())
            .collect();
        assert_eq!(
            paste_bytes(&format!("a{controls}é日"), true),
            "\x1b[200~a\t\n\ré日\x1b[201~".as_bytes()
        );
        assert_eq!(paste_bytes("a\x1b[1m", false), b"a\x1b[1m");
    }

    #[test]
    fn a_line_break_is_pasted_as_the_enter_key() {
        assert_eq!(paste_bytes("a\nb\r\nc\rd", false), b"a\rb\rc\rd");
        assert_eq!(paste_bytes("a\nb", true), b"\x1b[200~a\nb\x1b[201~");
    }

    #[test]
    fn ctrl_types_the_control_characters() {
        use egui::Key::*;
        let ctrl = egui::Modifiers::CTRL;
        let ctrl_shift = ctrl | egui::Modifiers::SHIFT;
        for (key, modifiers, byte) in [
            (Space, ctrl, 0x00),
            (Space, ctrl_shift, 0x00),
            (Num2, ctrl_shift, 0x00),
            (OpenBracket, ctrl, 0x1b),
            (Backslash, ctrl, 0x1c),
            (CloseBracket, ctrl, 0x1d),
            (Num6, ctrl_shift, 0x1e),
            (Slash, ctrl, 0x1f),
            (Minus, ctrl_shift, 0x1f),
        ] {
            assert_eq!(
                key_to_pty_bytes(&key, &modifiers, false),
                Some(vec![byte]),
                "{key:?}"
            );
        }
        let ctrl_alt = ctrl | egui::Modifiers::ALT;
        assert_eq!(key_to_pty_bytes(&OpenBracket, &ctrl_alt, false), None);
        assert_eq!(key_to_pty_bytes(&Minus, &ctrl, false), None);
        assert_eq!(key_to_pty_bytes(&A, &ctrl_shift, false), None);
    }

    #[test]
    fn every_letter_has_its_control_and_meta_form() {
        for (i, letter) in (b'A'..=b'Z').enumerate() {
            let key = egui::Key::from_name(&(letter as char).to_string()).expect("a letter key");
            assert_eq!(
                key_to_pty_bytes(&key, &egui::Modifiers::CTRL, false),
                Some(vec![i as u8 + 1])
            );
            assert_eq!(
                key_to_pty_bytes(&key, &egui::Modifiers::ALT, false),
                Some(vec![0x1b, letter.to_ascii_lowercase()])
            );
        }
        assert_eq!(letter_index(&egui::Key::Num9), None);
        assert_eq!(letter_index(&egui::Key::F1), None);
    }

    #[test]
    fn application_cursor_keys_change_the_plain_keys_only() {
        use egui::Key::*;
        for (key, normal, application) in [
            (ArrowUp, b"\x1b[A", b"\x1bOA"),
            (ArrowDown, b"\x1b[B", b"\x1bOB"),
            (ArrowRight, b"\x1b[C", b"\x1bOC"),
            (ArrowLeft, b"\x1b[D", b"\x1bOD"),
            (Home, b"\x1b[H", b"\x1bOH"),
            (End, b"\x1b[F", b"\x1bOF"),
        ] {
            let plain = egui::Modifiers::NONE;
            assert_eq!(key_to_pty_bytes(&key, &plain, false), Some(normal.to_vec()));
            assert_eq!(
                key_to_pty_bytes(&key, &plain, true),
                Some(application.to_vec())
            );
        }
        let shift = egui::Modifiers::SHIFT;
        assert_eq!(
            key_to_pty_bytes(&ArrowUp, &shift, true),
            Some(b"\x1b[1;2A".to_vec())
        );
        assert_eq!(
            key_to_pty_bytes(&Home, &shift, true),
            Some(b"\x1b[H".to_vec())
        );
    }

    #[test]
    fn cut_is_ctrl_x_where_it_is_not_a_mac_key() {
        let ctrl_x = cut_key(&egui::Modifiers::CTRL);
        let shift_delete = cut_key(&egui::Modifiers::SHIFT);
        let with_ctrl = cut_key(&(egui::Modifiers::CTRL | egui::Modifiers::SHIFT));
        if cfg!(target_os = "macos") {
            assert_eq!((ctrl_x, shift_delete), (None, None));
            return;
        }
        let bytes = |press: Option<(egui::Key, egui::Modifiers)>| {
            let (key, modifiers) = press.expect("a key press");
            key_to_pty_bytes(&key, &modifiers, false).expect("a terminal's key")
        };
        assert_eq!(bytes(ctrl_x), [0x18]);
        assert_eq!(bytes(shift_delete), b"\x1b[3~");
        assert_eq!(with_ctrl.map(|(key, _)| key), Some(egui::Key::Delete));
    }

    #[test]
    fn without_sgr_a_release_names_no_button() {
        let bytes = |btn, pressed| mouse_event_bytes(btn, 0, 0, pressed, MouseEncoding::Bytes);
        assert_eq!(bytes(0, true).as_deref(), Some(b"\x1b[M !!".as_slice()));
        assert_eq!(bytes(0, false).as_deref(), Some(b"\x1b[M#!!".as_slice()));
        assert_eq!(
            bytes(2 | 8, false).as_deref(),
            Some(b"\x1b[M+!!".as_slice())
        );
    }

    #[test]
    fn only_ctrl_tab_counts_as_ctrl_tab() {
        let tab = |m| key_press(egui::Key::Tab, m);
        assert!(is_ctrl_tab(&tab(egui::Modifiers::CTRL)));
        assert!(is_ctrl_tab(&tab(
            egui::Modifiers::CTRL | egui::Modifiers::SHIFT
        )));
        assert!(!is_ctrl_tab(&tab(egui::Modifiers::NONE)), "Tab indents");
        assert!(
            !is_ctrl_tab(&tab(egui::Modifiers::SHIFT)),
            "Shift+Tab outdents"
        );
        assert!(!is_ctrl_tab(&egui::Event::Text("\t".into())));
    }

    #[test]
    fn hold_ctrl_tab_moves_only_ctrl_tab() {
        let ctrl_tab = key_press(egui::Key::Tab, egui::Modifiers::CTRL);
        let ctrl_tab_up = egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::CTRL,
        };
        let tab = key_press(egui::Key::Tab, egui::Modifiers::NONE);
        let text = egui::Event::Text("a".into());
        let mut events = vec![
            tab.clone(),
            ctrl_tab.clone(),
            text.clone(),
            ctrl_tab_up.clone(),
        ];
        let mut held = Vec::new();
        hold_ctrl_tab(&mut events, &mut held);
        assert_eq!(events, vec![tab, text]);
        assert_eq!(held, vec![ctrl_tab, ctrl_tab_up]);
    }

    fn key_press(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn test_only_text_after_option_key_is_dropped() {
        let events = [
            egui::Event::Text("x".into()),
            key_press(egui::Key::B, mods(false, false, true)),
            egui::Event::Text("\u{222B}".into()),
            egui::Event::Text("y".into()),
        ];
        assert!(!follows_translated_alt_key(&events, 0));
        assert!(follows_translated_alt_key(&events, 2));
        assert!(!follows_translated_alt_key(&events, 3));
    }

    #[test]
    fn test_plain_typing_keeps_its_text() {
        let events = [
            key_press(egui::Key::B, mods(false, false, false)),
            egui::Event::Text("b".into()),
        ];
        assert!(!follows_translated_alt_key(&events, 1));
    }

    #[test]
    fn test_cmd_keys_never_reach_the_shell() {
        let cmd = egui::Modifiers {
            mac_cmd: true,
            command: true,
            ..Default::default()
        };
        for key in [egui::Key::C, egui::Key::ArrowLeft, egui::Key::Enter] {
            assert_eq!(key_to_pty_bytes(&key, &cmd, false), None);
        }
    }

    #[test]
    fn test_link_modifier_excludes_shift() {
        let command = egui::Modifiers {
            command: true,
            ..Default::default()
        };
        let with_shift = egui::Modifiers {
            shift: true,
            ..command
        };
        assert!(is_link_modifier(&command));
        assert!(!is_link_modifier(&with_shift));
        assert!(!is_link_modifier(&egui::Modifiers::CTRL));
    }

    fn mods(ctrl: bool, shift: bool, alt: bool) -> egui::Modifiers {
        egui::Modifiers {
            alt,
            ctrl,
            shift,
            mac_cmd: false,
            command: false,
        }
    }

    // ── Ctrl+letter ────────────────────────────────────────────────────────

    #[test]
    fn test_ctrl_a() {
        assert_eq!(
            key_to_pty_bytes(&egui::Key::A, &mods(true, false, false), false),
            Some(vec![1])
        );
    }

    #[test]
    fn test_ctrl_c() {
        assert_eq!(
            key_to_pty_bytes(&egui::Key::C, &mods(true, false, false), false),
            Some(vec![3])
        );
    }

    #[test]
    fn test_ctrl_z() {
        assert_eq!(
            key_to_pty_bytes(&egui::Key::Z, &mods(true, false, false), false),
            Some(vec![26])
        );
    }

    #[test]
    fn test_ctrl_enter() {
        assert_eq!(
            key_to_pty_bytes(&egui::Key::Enter, &mods(true, false, false), false),
            Some(vec![10])
        );
    }

    // ── Alt+letter ─────────────────────────────────────────────────────────

    #[test]
    fn test_alt_a() {
        assert_eq!(
            key_to_pty_bytes(&egui::Key::A, &mods(false, false, true), false),
            Some(vec![0x1b, b'a'])
        );
    }

    #[test]
    fn test_alt_z() {
        assert_eq!(
            key_to_pty_bytes(&egui::Key::Z, &mods(false, false, true), false),
            Some(vec![0x1b, b'z'])
        );
    }

    #[test]
    fn test_alt_backspace() {
        assert_eq!(
            key_to_pty_bytes(&egui::Key::Backspace, &mods(false, false, true), false),
            Some(vec![0x1b, 0x7f])
        );
    }

    // ── Arrow keys with modifiers ──────────────────────────────────────────

    #[test]
    fn test_arrow_shift() {
        // Shift+Up → \x1b[1;2A
        assert_eq!(
            key_to_pty_bytes(&egui::Key::ArrowUp, &mods(false, true, false), false),
            Some(vec![0x1b, b'[', b'1', b';', b'2', b'A'])
        );
    }

    #[test]
    fn test_arrow_ctrl() {
        // Ctrl+Right → \x1b[1;5C
        assert_eq!(
            key_to_pty_bytes(&egui::Key::ArrowRight, &mods(true, false, false), false),
            Some(vec![0x1b, b'[', b'1', b';', b'5', b'C'])
        );
    }

    #[test]
    fn test_arrow_alt() {
        // Alt+Left → \x1b[1;3D
        assert_eq!(
            key_to_pty_bytes(&egui::Key::ArrowLeft, &mods(false, false, true), false),
            Some(vec![0x1b, b'[', b'1', b';', b'3', b'D'])
        );
    }

    // ── Bare keys ──────────────────────────────────────────────────────────

    #[test]
    fn test_bare_enter() {
        assert_eq!(
            key_to_pty_bytes(&egui::Key::Enter, &mods(false, false, false), false),
            Some(b"\r".to_vec())
        );
    }

    #[test]
    fn test_bare_tab() {
        assert_eq!(
            key_to_pty_bytes(&egui::Key::Tab, &mods(false, false, false), false),
            Some(b"\t".to_vec())
        );
    }

    #[test]
    fn test_shift_tab() {
        assert_eq!(
            key_to_pty_bytes(&egui::Key::Tab, &mods(false, true, false), false),
            Some(b"\x1b[Z".to_vec())
        );
    }

    #[test]
    fn test_escape() {
        assert_eq!(
            key_to_pty_bytes(&egui::Key::Escape, &mods(false, false, false), false),
            Some(b"\x1b".to_vec())
        );
    }

    // ── Function keys ──────────────────────────────────────────────────────

    #[test]
    fn test_f1() {
        assert_eq!(
            key_to_pty_bytes(&egui::Key::F1, &mods(false, false, false), false),
            Some(b"\x1bOP".to_vec())
        );
    }

    #[test]
    fn test_f12() {
        assert_eq!(
            key_to_pty_bytes(&egui::Key::F12, &mods(false, false, false), false),
            Some(b"\x1b[24~".to_vec())
        );
    }

    // ── Navigation keys ────────────────────────────────────────────────────

    #[test]
    fn test_home_end_page() {
        assert_eq!(
            key_to_pty_bytes(&egui::Key::Home, &mods(false, false, false), false),
            Some(b"\x1b[H".to_vec())
        );
        assert_eq!(
            key_to_pty_bytes(&egui::Key::End, &mods(false, false, false), false),
            Some(b"\x1b[F".to_vec())
        );
        assert_eq!(
            key_to_pty_bytes(&egui::Key::PageUp, &mods(false, false, false), false),
            Some(b"\x1b[5~".to_vec())
        );
        assert_eq!(
            key_to_pty_bytes(&egui::Key::PageDown, &mods(false, false, false), false),
            Some(b"\x1b[6~".to_vec())
        );
    }

    // ── Unknown key ────────────────────────────────────────────────────────

    #[test]
    fn test_unknown_key_returns_none() {
        // Num0 with no modifiers is not mapped
        assert_eq!(
            key_to_pty_bytes(&egui::Key::Num0, &mods(false, false, false), false),
            None
        );
    }

    // ── Mouse SGR mode ─────────────────────────────────────────────────────

    #[test]
    fn test_mouse_sgr_press() {
        let bytes = mouse_event_bytes(0, 5, 10, true, MouseEncoding::Sgr);
        // \x1b[<0;6;11M
        assert_eq!(bytes, Some(b"\x1b[<0;6;11M".to_vec()));
    }

    #[test]
    fn test_mouse_sgr_release() {
        let bytes = mouse_event_bytes(0, 5, 10, false, MouseEncoding::Sgr);
        // \x1b[<0;6;11m
        assert_eq!(bytes, Some(b"\x1b[<0;6;11m".to_vec()));
    }

    // ── Mouse X11 mode ─────────────────────────────────────────────────────

    #[test]
    fn test_mouse_x11() {
        let bytes = mouse_event_bytes(0, 5, 10, true, MouseEncoding::Bytes);
        // btn+32=32, col+1+32=38, row+1+32=43
        assert_eq!(bytes, Some(vec![0x1b, b'[', b'M', 32, 38, 43]));
    }

    /// The bug: a click past column 223 was reported in column 223.
    #[test]
    fn a_cell_the_encoding_cannot_name_is_not_reported() {
        let at = |col, encoding| mouse_event_bytes(0, col, 0, true, encoding);
        assert_eq!(
            at(222, MouseEncoding::Bytes).as_deref(),
            Some(b"\x1b[M \xff!".as_slice())
        );
        assert_eq!(at(223, MouseEncoding::Bytes), None);
        let as_text = |col| at(col, MouseEncoding::Utf8).map(|b| String::from_utf8(b).unwrap());
        assert_eq!(as_text(5).as_deref(), Some("\x1b[M &!"));
        assert_eq!(as_text(223).as_deref(), Some("\x1b[M \u{100}!"));
        let last = format!("\x1b[M {}!", char::from_u32(0x7ff).unwrap());
        assert_eq!(as_text(2014).as_deref(), Some(last.as_str()));
        assert_eq!(as_text(2015), None);
        assert_eq!(
            at(5000, MouseEncoding::Sgr).as_deref(),
            Some(b"\x1b[<0;5001;1M".as_slice())
        );
    }

    // ── shell_quote_path ──────────────────────────────────────────────────

    #[test]
    fn test_quote_simple_path() {
        use std::path::Path;
        #[cfg(target_os = "windows")]
        assert_eq!(
            shell_quote_path(Path::new(r"C:\Users\test\file.txt")),
            r"C:\Users\test\file.txt"
        );
        #[cfg(not(target_os = "windows"))]
        assert_eq!(
            shell_quote_path(Path::new("/home/test/file.txt")),
            "/home/test/file.txt"
        );
    }

    #[test]
    fn test_quote_path_with_spaces() {
        use std::path::Path;
        #[cfg(target_os = "windows")]
        assert_eq!(
            shell_quote_path(Path::new(r"C:\My Files\doc.txt")),
            r"'C:\My Files\doc.txt'"
        );
        #[cfg(not(target_os = "windows"))]
        assert_eq!(
            shell_quote_path(Path::new("/home/my files/doc.txt")),
            "'/home/my files/doc.txt'"
        );
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn test_quote_path_with_single_quote() {
        use std::path::Path;
        assert_eq!(
            shell_quote_path(Path::new("/home/it's a file")),
            "'/home/it'\\''s a file'"
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn test_quote_path_with_ampersand() {
        use std::path::Path;
        assert_eq!(
            shell_quote_path(Path::new(r"C:\Tom & Jerry\file.txt")),
            r"'C:\Tom & Jerry\file.txt'"
        );
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn test_quote_path_with_special_chars() {
        use std::path::Path;
        assert_eq!(
            shell_quote_path(Path::new("/home/test/file (1).txt")),
            "'/home/test/file (1).txt'"
        );
    }
}
