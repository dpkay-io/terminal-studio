//! The fonts the UI and terminal draw with: the OS's own UI font first for
//! UI text (San Francisco, Segoe UI, the Linux desktop's sans font), then
//! egui's bundled fonts, then the system fonts that cover what those lack
//! (symbols, dingbats such as ✓ and ✕, CJK and Hangul), so such characters
//! render instead of as boxes. The terminal and code keep egui's monospace.

use std::path::PathBuf;
use std::sync::OnceLock;

use egui::{FontData, FontDefinitions, FontFamily};

/// One fallback font: its key in egui's font table and the places it may be
/// installed on this OS (the first that exists is used).
struct FallbackFont {
    name: &'static str,
    candidates: Vec<PathBuf>,
}

impl FallbackFont {
    fn new(name: &'static str, candidates: impl IntoIterator<Item = PathBuf>) -> Self {
        Self {
            name,
            candidates: candidates.into_iter().collect(),
        }
    }
}

#[cfg(target_os = "macos")]
fn fallback_fonts() -> Vec<FallbackFont> {
    const FONTS: &str = "/System/Library/Fonts";
    let at = |file: &str| [PathBuf::from(FONTS).join(file)];
    vec![
        FallbackFont::new("symbol_fallback", at("Apple Symbols.ttf")),
        // Dingbats (✓ ✕ ✗ ✘) and technical symbols missing from the above.
        FallbackFont::new("menlo_fallback", at("Menlo.ttc")),
        // Broad coverage, including CJK ideographs, kana and Hangul.
        FallbackFont::new("unicode_fallback", at("Supplemental/Arial Unicode.ttf")),
    ]
}

#[cfg(target_os = "windows")]
fn fallback_fonts() -> Vec<FallbackFont> {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    let fonts = PathBuf::from(root).join("Fonts");
    let at = |file: &str| [fonts.join(file)];
    vec![
        FallbackFont::new("symbol_fallback", at("seguisym.ttf")),
        // CJK ideographs and kana (Microsoft YaHei).
        FallbackFont::new("cjk_fallback", at("msyh.ttc")),
        // Hangul (Malgun Gothic).
        FallbackFont::new("hangul_fallback", at("malgun.ttf")),
    ]
}

/// Where distributions install Noto fonts (Debian/Ubuntu, Fedora, Arch).
#[cfg(target_os = "linux")]
const NOTO_DIRS: [&str; 7] = [
    "/usr/share/fonts/truetype/noto",
    "/usr/share/fonts/opentype/noto",
    "/usr/share/fonts/noto",
    "/usr/share/fonts/noto-cjk",
    "/usr/share/fonts/google-noto",
    "/usr/share/fonts/google-noto-cjk",
    "/usr/share/fonts/TTF",
];

/// Where distributions install DejaVu.
#[cfg(target_os = "linux")]
const DEJAVU_DIRS: [&str; 3] = [
    "/usr/share/fonts/truetype/dejavu",
    "/usr/share/fonts/dejavu",
    "/usr/share/fonts/TTF",
];

/// `file` in each of `dirs`.
#[cfg(target_os = "linux")]
fn within(dirs: &[&str], file: &str) -> Vec<PathBuf> {
    dirs.iter()
        .map(|dir| PathBuf::from(dir).join(file))
        .collect()
}

#[cfg(target_os = "linux")]
fn fallback_fonts() -> Vec<FallbackFont> {
    vec![
        FallbackFont::new(
            "symbol_fallback",
            within(&NOTO_DIRS, "NotoSansSymbols2-Regular.ttf"),
        ),
        FallbackFont::new("dejavu_fallback", within(&DEJAVU_DIRS, "DejaVuSans.ttf")),
        // CJK ideographs, kana and Hangul.
        FallbackFont::new(
            "cjk_fallback",
            within(&NOTO_DIRS, "NotoSansCJK-Regular.ttc"),
        ),
    ]
}

/// Key of the OS's UI font in egui's font table.
const SYSTEM_UI: &str = "system_ui";

/// Inter Regular 4.1 (SIL Open Font License 1.1, `assets/fonts/Inter-LICENSE.txt`):
/// the UI font on a Linux desktop whose own sans font can't be found.
#[cfg(target_os = "linux")]
const BUNDLED_UI_FONT: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");

#[cfg(target_os = "macos")]
fn system_ui_font_path() -> Option<PathBuf> {
    Some(PathBuf::from("/System/Library/Fonts/SFNS.ttf"))
}

#[cfg(target_os = "windows")]
fn system_ui_font_path() -> Option<PathBuf> {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    Some(PathBuf::from(root).join("Fonts").join("segoeui.ttf"))
}

#[cfg(target_os = "linux")]
fn system_ui_font_path() -> Option<PathBuf> {
    linux_ui_font_path(fc_match_sans(), |path| path.is_file())
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn system_ui_font_path() -> Option<PathBuf> {
    None
}

/// The desktop's UI font: what fontconfig names as its regular sans font,
/// else the first common one installed. `None` = use the bundled one.
#[cfg(target_os = "linux")]
fn linux_ui_font_path(
    fc_match: Option<PathBuf>,
    exists: impl Fn(&std::path::Path) -> bool,
) -> Option<PathBuf> {
    let known = [
        within(&["/usr/share/fonts/truetype/ubuntu"], "Ubuntu-R.ttf"),
        within(&NOTO_DIRS, "NotoSans-Regular.ttf"),
        within(
            &[
                "/usr/share/fonts/cantarell",
                "/usr/share/fonts/opentype/cantarell",
            ],
            "Cantarell-Regular.otf",
        ),
        within(&DEJAVU_DIRS, "DejaVuSans.ttf"),
    ];
    fc_match
        .into_iter()
        .chain(known.into_iter().flatten())
        .find(|path| exists(path))
}

/// `fc-match`'s regular sans-serif font file. Capped at
/// `FC_MATCH_TIMEOUT`: fontconfig can stall while it rebuilds its cache,
/// and this runs once at start-up.
#[cfg(target_os = "linux")]
fn fc_match_sans() -> Option<PathBuf> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    const FC_MATCH_TIMEOUT: Duration = Duration::from_secs(1);
    const POLL: Duration = Duration::from_millis(10);
    let mut child = Command::new("fc-match")
        .args(["--format=%{file}", "sans-serif:style=Regular"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if started.elapsed() < FC_MATCH_TIMEOUT => std::thread::sleep(POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut out = String::new();
    child.stdout.take()?.read_to_string(&mut out).ok()?;
    let path = PathBuf::from(out.trim());
    (!path.as_os_str().is_empty()).then_some(path)
}

/// The OS's UI font, memory-mapped once (on Linux, the bundled one when
/// the desktop's can't be found).
fn system_ui_font() -> Option<&'static [u8]> {
    static UI_FONT: OnceLock<Option<&'static [u8]>> = OnceLock::new();
    *UI_FONT.get_or_init(|| {
        let mapped = system_ui_font_path().and_then(|path| map_font(&path));
        #[cfg(target_os = "linux")]
        let mapped = mapped.or(Some(BUNDLED_UI_FONT));
        mapped
    })
}

/// The first readable candidate of each fallback font, memory-mapped once for
/// the life of the process: fonts like Arial Unicode are tens of MB, and a
/// mapping only pages in the glyph tables actually drawn.
fn loaded_fallbacks() -> &'static [(&'static str, &'static [u8])] {
    static LOADED: OnceLock<Vec<(&'static str, &'static [u8])>> = OnceLock::new();
    LOADED.get_or_init(|| {
        fallback_fonts()
            .into_iter()
            .filter_map(|font| {
                let bytes = font.candidates.iter().find_map(|path| map_font(path))?;
                Some((font.name, bytes))
            })
            .collect()
    })
}

/// Maps a font file read-only. The mapping is intentionally never unmapped:
/// egui borrows the bytes until the process exits, and `loaded_fallbacks`
/// maps each file at most once.
fn map_font(path: &std::path::Path) -> Option<&'static [u8]> {
    let file = std::fs::File::open(path).ok()?;
    // SAFETY: system font files are not modified in place while mapped
    // (package managers and OS updates replace them by rename or snapshot).
    let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    if map.is_empty() {
        return None;
    }
    let map: &'static memmap2::Mmap = Box::leak(Box::new(map));
    Some(&map[..])
}

/// egui's defaults with the OS's UI font in front of UI text and every
/// installed fallback font appended to each family, after egui's own fonts:
/// a glyph egui's fonts have keeps its look; only characters they lack come
/// from the system fonts.
pub(super) fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    if let Some(bytes) = system_ui_font() {
        fonts.font_data.insert(
            SYSTEM_UI.to_owned(),
            std::sync::Arc::new(FontData::from_static(bytes)),
        );
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, SYSTEM_UI.to_owned());
    }
    for (name, bytes) in loaded_fallbacks() {
        fonts.font_data.insert(
            (*name).to_owned(),
            std::sync::Arc::new(FontData::from_static(bytes)),
        );
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push((*name).to_owned());
        }
    }
    fonts
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAMILIES: [FontFamily; 2] = [FontFamily::Proportional, FontFamily::Monospace];

    /// egui's own fonts keep their order: right after the system UI font in
    /// Proportional (when there is one), first in Monospace.
    #[test]
    fn egui_fonts_stay_in_order_in_every_family() {
        let defaults = FontDefinitions::default();
        let ours = definitions();
        let skip_ui = usize::from(system_ui_font().is_some());
        let theirs = &defaults.families[&FontFamily::Proportional];
        assert_eq!(
            &ours.families[&FontFamily::Proportional][skip_ui..skip_ui + theirs.len()],
            &theirs[..]
        );
        let theirs = &defaults.families[&FontFamily::Monospace];
        assert_eq!(
            &ours.families[&FontFamily::Monospace][..theirs.len()],
            &theirs[..]
        );
    }

    #[test]
    fn the_system_ui_font_comes_first_in_proportional_only() {
        let ours = definitions();
        if system_ui_font().is_some() {
            assert_eq!(ours.families[&FontFamily::Proportional][0], SYSTEM_UI);
            assert!(ours.font_data.contains_key(SYSTEM_UI));
        }
        assert!(!ours.families[&FontFamily::Monospace]
            .iter()
            .any(|f| f == SYSTEM_UI));
    }

    /// The weight class a TrueType/OpenType font (or a collection's first
    /// face) declares in its OS/2 table; None if it has none.
    fn weight_class(bytes: &[u8]) -> Option<u16> {
        let u16_at = |at: usize| Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
        let u32_at = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
        let face = if bytes.get(..4)? == b"ttcf" {
            u32_at(12)? as usize
        } else {
            0
        };
        let tables = u16_at(face + 4)? as usize;
        (0..tables).find_map(|i| {
            let record = face + 12 + i * 16;
            (bytes.get(record..record + 4)? == b"OS/2")
                .then(|| u32_at(record + 8))
                .flatten()
                .and_then(|offset| u16_at(offset as usize + 4))
        })
    }

    /// Regular, not light (egui's bundled Ubuntu Light, which users found
    /// hard to read, is 300).
    #[test]
    fn system_ui_font_is_regular_weight() {
        const REGULAR: u16 = 400;
        if let Some(bytes) = system_ui_font() {
            assert_eq!(weight_class(bytes), Some(REGULAR));
        }
        #[cfg(target_os = "linux")]
        assert_eq!(weight_class(BUNDLED_UI_FONT), Some(REGULAR));
    }

    #[cfg(target_os = "linux")]
    mod linux_ui_font {
        use super::super::*;
        use std::path::Path;

        #[test]
        fn fc_match_wins_when_it_exists() {
            let fc = PathBuf::from("/fonts/Desktop-Regular.ttf");
            assert_eq!(linux_ui_font_path(Some(fc.clone()), |_| true), Some(fc));
        }

        #[test]
        fn known_paths_when_fc_match_fails() {
            let dejavu = |p: &Path| p.ends_with("DejaVuSans.ttf");
            let found = linux_ui_font_path(Some("/gone.ttf".into()), dejavu).unwrap();
            assert!(found.ends_with("DejaVuSans.ttf"));
            assert!(linux_ui_font_path(None, dejavu)
                .unwrap()
                .ends_with("DejaVuSans.ttf"));
        }

        #[test]
        fn none_found_means_the_bundled_font() {
            assert_eq!(linux_ui_font_path(None, |_| false), None);
            assert!(!BUNDLED_UI_FONT.is_empty());
        }
    }

    #[test]
    fn every_fallback_font_is_registered_in_every_family() {
        let ours = definitions();
        for (name, _) in loaded_fallbacks() {
            assert!(ours.font_data.contains_key(*name), "{name}");
            for family in FAMILIES {
                assert!(ours.families[&family].iter().any(|n| n == name), "{name}");
            }
        }
    }

    #[test]
    fn fonts_are_mapped_once() {
        let first = loaded_fallbacks().as_ptr();
        let _ = definitions();
        assert_eq!(loaded_fallbacks().as_ptr(), first);
    }

    #[test]
    fn a_missing_or_empty_font_file_is_skipped() {
        let dir = std::env::temp_dir().join(format!("ts-font-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let empty = dir.join("empty.ttf");
        std::fs::write(&empty, b"").unwrap();
        assert!(map_font(&dir.join("absent.ttf")).is_none());
        assert!(map_font(&empty).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Glyph checks against the real system fonts. Required on macOS, whose
    /// system fonts are fixed by the OS; opt-in elsewhere (`cargo test --
    /// --ignored glyph_coverage`), where they depend on which font packages
    /// are installed.
    mod glyph_coverage {
        use super::*;

        const PROBE_SIZE: f32 = 14.0;

        /// A context whose font atlas is built from `definitions()`.
        fn context_with_app_fonts() -> egui::Context {
            let ctx = egui::Context::default();
            ctx.set_fonts(definitions());
            let _ = crate::egui_test_frames::run_pass(&ctx, egui::RawInput::default(), |_| {});
            ctx
        }

        /// The characters of `text` (whitespace aside) no font in `family` has.
        fn missing_glyphs(ctx: &egui::Context, family: &FontFamily, text: &str) -> Vec<char> {
            let id = egui::FontId::new(PROBE_SIZE, family.clone());
            ctx.fonts_mut(|f| {
                text.chars()
                    .filter(|c| !c.is_whitespace() && !f.has_glyph(&id, *c))
                    .collect()
            })
        }

        /// Symbols the UI draws and that terminal programs commonly print
        /// (test runners' ✓/✗, prompts' ⎇, key glyphs), plus CJK and Hangul.
        #[test]
        #[cfg_attr(
            not(target_os = "macos"),
            ignore = "depends on installed font packages"
        )]
        fn common_symbols_and_cjk_render() {
            const COMMON: &str =
                "✓✕✗✘✔✖⎇⌘⌥⇧⌃⏎…•·→←↑↓▶▼●○■□★⚠⚙ℹ═│┌┐└┘├┤┬┴┼█▌▐░▒▓⠿日本語中文한국어かなカナ";
            let ctx = context_with_app_fonts();
            for family in FAMILIES {
                assert_eq!(
                    missing_glyphs(&ctx, &family, COMMON),
                    Vec::<char>::new(),
                    "{family:?}"
                );
            }
        }

        /// Every non-ASCII character in the source's string literals (UI
        /// labels, icons, test text) has a glyph, so a newly added symbol
        /// that would draw as a box fails here.
        #[test]
        #[cfg_attr(
            not(target_os = "macos"),
            ignore = "depends on installed font packages"
        )]
        fn every_symbol_in_the_source_renders() {
            let mut used = String::new();
            let mut dirs = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
            while let Some(dir) = dirs.pop() {
                for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        dirs.push(path);
                    } else if path.extension().is_some_and(|e| e == "rs") {
                        used.extend(non_ascii_in_string_literals(
                            &std::fs::read_to_string(&path).unwrap(),
                        ));
                    }
                }
            }
            assert!(!used.is_empty());
            let ctx = context_with_app_fonts();
            for family in FAMILIES {
                assert_eq!(
                    missing_glyphs(&ctx, &family, &used),
                    Vec::<char>::new(),
                    "{family:?}"
                );
            }
        }

        /// Non-ASCII characters inside `"..."` literals, skipping `//`
        /// comment lines.
        fn non_ascii_in_string_literals(source: &str) -> Vec<char> {
            let mut found = Vec::new();
            for line in source.lines() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                let mut in_string = false;
                let mut escaped = false;
                for c in line.chars() {
                    match (in_string, escaped, c) {
                        (true, true, _) => escaped = false,
                        (true, false, '\\') => escaped = true,
                        (_, false, '"') => in_string = !in_string,
                        (true, false, c) if !c.is_ascii() => found.push(c),
                        _ => {}
                    }
                }
            }
            found
        }

        #[test]
        fn literal_scan_finds_only_characters_inside_strings() {
            let source = "let a = \"✓ ok\"; // ✗ trailing\n// ★ comment line\nlet b = \"\\\"✕\";";
            assert_eq!(non_ascii_in_string_literals(source), vec!['✓', '✕']);
        }
    }
}
