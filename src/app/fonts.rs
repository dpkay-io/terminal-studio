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

/// The optical size UI text is drawn at, on a font that has an `opsz` axis
/// (San Francisco): body text's, which a font clamps to its smallest
/// design. Its default is a Display design (28 for SF), about 14 % tighter
/// than the Text design the OS draws small text in.
const UI_OPTICAL_SIZE: f32 = crate::theme::FONT_UI_MD;

/// Inter Regular 4.1 (SIL Open Font License 1.1, `assets/fonts/Inter-LICENSE.txt`):
/// the UI font on a Linux desktop whose own sans font can't be found.
#[cfg(target_os = "linux")]
const BUNDLED_UI_FONT: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");

#[cfg(target_os = "macos")]
fn system_ui_font_candidates() -> Vec<PathBuf> {
    vec![PathBuf::from("/System/Library/Fonts/SFNS.ttf")]
}

#[cfg(target_os = "windows")]
fn system_ui_font_candidates() -> Vec<PathBuf> {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    vec![PathBuf::from(root).join("Fonts").join("segoeui.ttf")]
}

#[cfg(target_os = "linux")]
fn system_ui_font_candidates() -> Vec<PathBuf> {
    let desktop = desktop_font_family().and_then(|family| fc_match(&family));
    linux_ui_font_candidates(desktop, fc_match("sans-serif"))
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn system_ui_font_candidates() -> Vec<PathBuf> {
    Vec::new()
}

/// Where the Linux UI font may be, best first: the desktop's own font
/// (GNOME's or KDE's setting, as fontconfig resolves it), fontconfig's
/// sans-serif, then the usual fonts, for a system without fontconfig.
#[cfg(target_os = "linux")]
fn linux_ui_font_candidates(desktop: Option<PathBuf>, sans: Option<PathBuf>) -> Vec<PathBuf> {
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
    let mut candidates: Vec<PathBuf> = Vec::new();
    for path in desktop
        .into_iter()
        .chain(sans)
        .chain(known.into_iter().flatten())
    {
        if !candidates.contains(&path) {
            candidates.push(path);
        }
    }
    candidates
}

/// The desktop's interface font family: KDE's on a KDE desktop, else
/// GNOME's (also what GNOME-based desktops set); `None` when neither says.
#[cfg(target_os = "linux")]
fn desktop_font_family() -> Option<String> {
    let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.to_uppercase().contains("KDE"));
    if kde {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        return kde_font_family(&std::fs::read_to_string(config.join("kdeglobals")).ok()?);
    }
    gnome_font_family(&run_capped(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "font-name"],
    )?)
}

/// The family in `gsettings get org.gnome.desktop.interface font-name`'s
/// answer: `'Ubuntu Sans 11'` → `Ubuntu Sans` (quotes and size dropped).
#[cfg(target_os = "linux")]
fn gnome_font_family(answer: &str) -> Option<String> {
    let name = answer.trim().trim_matches('\'');
    let family = match name.rsplit_once(' ') {
        Some((family, size)) if size.parse::<f32>().is_ok() => family,
        _ if name.parse::<f32>().is_ok() => "",
        _ => name,
    };
    let family = family.trim();
    (!family.is_empty()).then(|| family.to_owned())
}

/// The family in kdeglobals' `[General]` `font=` (`Noto Sans,10,-1,…`).
#[cfg(target_os = "linux")]
fn kde_font_family(globals: &str) -> Option<String> {
    let mut in_general = false;
    for line in globals.lines().map(str::trim) {
        if line.starts_with('[') {
            in_general = line == "[General]";
        } else if let Some(value) = line.strip_prefix("font=").filter(|_| in_general) {
            let family = value.split(',').next()?.trim();
            return (!family.is_empty()).then(|| family.to_owned());
        }
    }
    None
}

/// The regular-style file fontconfig picks for `family`.
#[cfg(target_os = "linux")]
fn fc_match(family: &str) -> Option<PathBuf> {
    let pattern = format!("{family}:style=Regular");
    let out = run_capped("fc-match", &["--format=%{file}", &pattern])?;
    let path = PathBuf::from(out.trim());
    (!path.as_os_str().is_empty()).then_some(path)
}

/// `program`'s output when it succeeds within `HELPER_TIMEOUT` (fontconfig
/// can stall while it rebuilds its cache); else `None`, and it is stopped.
#[cfg(target_os = "linux")]
fn run_capped(program: &str, args: &[&str]) -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    const HELPER_TIMEOUT: Duration = Duration::from_secs(1);
    const POLL: Duration = Duration::from_millis(5);
    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if started.elapsed() < HELPER_TIMEOUT => std::thread::sleep(POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut out = String::new();
    child.stdout.take()?.read_to_string(&mut out).ok()?;
    Some(out)
}

/// The OS's UI font, found and memory-mapped once (on Linux, the bundled
/// one when the desktop's can't be found or read).
fn system_ui_font() -> Option<&'static [u8]> {
    static UI_FONT: OnceLock<Option<&'static [u8]>> = OnceLock::new();
    *UI_FONT.get_or_init(|| {
        let found = first_loadable(system_ui_font_candidates());
        #[cfg(target_os = "linux")]
        let found = found.or(Some(BUNDLED_UI_FONT));
        found
    })
}

/// Starts finding the UI font on its own thread, so the lookup (on Linux,
/// `gsettings` and `fc-match`) runs while the window and GPU start up;
/// `definitions()` waits for it only if it is still running then.
pub(super) fn prefetch() {
    #[expect(
        clippy::disallowed_methods,
        reason = "it runs before the app is there, which waits for it"
    )]
    let spawned = std::thread::Builder::new()
        .name("font-lookup".into())
        .spawn(|| {
            system_ui_font();
        });
    if let Err(err) = spawned {
        log::warn!("font lookup thread not started ({err}); fonts load on first use");
    }
}

/// The first readable candidate of each fallback font, memory-mapped once for
/// the life of the process: fonts like Arial Unicode are tens of MB, and a
/// mapping only pages in the glyph tables actually drawn.
fn loaded_fallbacks() -> &'static [(&'static str, &'static [u8])] {
    static LOADED: OnceLock<Vec<(&'static str, &'static [u8])>> = OnceLock::new();
    LOADED.get_or_init(|| {
        fallback_fonts()
            .into_iter()
            .filter_map(|font| Some((font.name, first_loadable(font.candidates)?)))
            .collect()
    })
}

/// The first of `paths` that is a font egui can read.
fn first_loadable(paths: impl IntoIterator<Item = PathBuf>) -> Option<&'static [u8]> {
    paths.into_iter().find_map(|path| load_font(&path))
}

/// Maps a font file read-only, if egui's font parser can read it (its first
/// face, the one egui uses): egui panics on a font it can't parse, and a
/// path from fontconfig may name any file. The mapping of a good font is
/// intentionally never unmapped: egui borrows the bytes until the process
/// exits, and each lookup maps a file at most once.
fn load_font(path: &std::path::Path) -> Option<&'static [u8]> {
    let file = std::fs::File::open(path).ok()?;
    // SAFETY: system font files are not modified in place while mapped
    // (package managers and OS updates replace them by rename or snapshot).
    let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    if map.is_empty() || skrifa::FontRef::from_index(&map[..], 0).is_err() {
        if !map.is_empty() {
            log::warn!("{} is not a font egui can read; skipped", path.display());
        }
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
    // The scenario tests draw with egui's own fonts only, the same everywhere.
    #[cfg(feature = "testkit")]
    if super::testkit::is_running() {
        return fonts;
    }
    if let Some(bytes) = system_ui_font() {
        let text_design = egui::FontTweak {
            coords: egui::epaint::text::VariationCoords::new([(b"opsz", UI_OPTICAL_SIZE)]),
            ..Default::default()
        };
        fonts.font_data.insert(
            SYSTEM_UI.to_owned(),
            std::sync::Arc::new(FontData::from_static(bytes).tweak(text_design)),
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
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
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

        /// The desktop's own font comes first, then fontconfig's sans-serif,
        /// then the usual fonts (for a system without fontconfig).
        #[test]
        fn the_desktop_font_comes_first() {
            let desktop = PathBuf::from("/fonts/Desktop-Regular.ttf");
            let sans = PathBuf::from("/fonts/Sans.ttf");
            let all = linux_ui_font_candidates(Some(desktop.clone()), Some(sans.clone()));
            assert_eq!(all[..2], [desktop, sans]);
            assert!(all.iter().any(|p| p.ends_with("DejaVuSans.ttf")));
            let none = linux_ui_font_candidates(None, None);
            assert!(none[0].ends_with("Ubuntu-R.ttf"));
        }

        /// The same file named twice is tried once.
        #[test]
        fn a_font_named_twice_is_listed_once() {
            let same = PathBuf::from("/fonts/Same.ttf");
            let all = linux_ui_font_candidates(Some(same.clone()), Some(same.clone()));
            assert_eq!(all.iter().filter(|p| **p == same).count(), 1);
        }

        /// GNOME's interface font: `gsettings get` prints it quoted, with
        /// its size last.
        #[test]
        fn gnome_font_family_drops_quotes_and_size() {
            assert_eq!(
                gnome_font_family("'Ubuntu Sans 11'\n").as_deref(),
                Some("Ubuntu Sans")
            );
            assert_eq!(
                gnome_font_family("'Cantarell 11'").as_deref(),
                Some("Cantarell")
            );
            assert_eq!(
                gnome_font_family("'Noto Sans'").as_deref(),
                Some("Noto Sans")
            );
            assert_eq!(gnome_font_family("").as_deref(), None);
            assert_eq!(gnome_font_family("'11'").as_deref(), None);
        }

        /// KDE's interface font: `font=` in kdeglobals' [General] group,
        /// the family before the first comma; other groups' fonts don't count.
        #[test]
        fn kde_font_family_reads_the_general_group() {
            let globals = "[WM]\nfont=Hack,10\n[General]\nfont=Noto Sans,10,-1,5,50,0,0,0,0,0\n";
            assert_eq!(kde_font_family(globals).as_deref(), Some("Noto Sans"));
            assert_eq!(kde_font_family("[WM]\nfont=Hack,10\n").as_deref(), None);
            assert_eq!(kde_font_family("[General]\nfont=,10\n").as_deref(), None);
        }
    }

    /// The bundled font ships with its licence in the Linux package, and
    /// the package's copyright file says which licence covers it.
    #[test]
    fn the_linux_package_carries_the_bundled_fonts_licence() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
        let copyright = read("packaging/linux/copyright");
        assert!(copyright.contains("Files: assets/fonts/Inter-Regular.ttf"));
        assert!(copyright.contains("License: OFL-1.1"));
        assert!(read("scripts/package-linux.sh").contains("assets/fonts/Inter-LICENSE.txt"));
    }

    /// A file that isn't a font (or that egui's parser can't read) is never
    /// given to egui, which would panic at start-up: the next one is used.
    #[test]
    fn a_file_that_is_not_a_font_is_skipped() {
        let dir = std::env::temp_dir().join(format!("ts-font-garbage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let garbage = dir.join("garbage.ttf");
        std::fs::write(&garbage, b"not a font, only some text").unwrap();
        let inter =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/Inter-Regular.ttf");
        assert!(load_font(&garbage).is_none());
        let picked = first_loadable([garbage, inter.clone()]).expect("the real font");
        assert_eq!(
            picked.len() as u64,
            std::fs::metadata(&inter).unwrap().len()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A UI font with an optical-size axis (San Francisco) draws small text
    /// in its Text design, as the OS does, not its tighter Display default.
    #[test]
    fn small_ui_text_uses_the_text_optical_size() {
        use skrifa::MetadataProvider as _;
        let Some(bytes) = system_ui_font() else {
            return;
        };
        let font = skrifa::FontRef::new(bytes).unwrap();
        if !font
            .axes()
            .iter()
            .any(|a| a.tag() == skrifa::Tag::new(b"opsz"))
        {
            return;
        }
        /// The Text design is roughly 14 % wider at 13 px (SF, measured).
        const AT_LEAST_WIDER: f32 = 1.05;
        let width = |definitions: FontDefinitions| {
            let ctx = egui::Context::default();
            ctx.set_fonts(definitions);
            let mut width = 0.0;
            for _ in 0..2 {
                let _ = crate::egui_test_frames::run_ui(&ctx, Default::default(), |ui| {
                    width = ui
                        .fonts_mut(|f| {
                            f.layout_no_wrap(
                                "Terminal Studio".into(),
                                egui::FontId::proportional(crate::theme::FONT_UI_MD),
                                egui::Color32::WHITE,
                            )
                        })
                        .size()
                        .x;
                });
            }
            width
        };
        let ours = definitions();
        let mut display = ours.clone();
        display.font_data.insert(
            SYSTEM_UI.to_owned(),
            std::sync::Arc::new(FontData::from_static(bytes)),
        );
        let (text, display) = (width(ours), width(display));
        assert!(text > display * AT_LEAST_WIDER, "{text} vs {display}");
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
        assert!(load_font(&dir.join("absent.ttf")).is_none());
        assert!(load_font(&empty).is_none());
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

        /// Non-ASCII characters inside `"..."` literals, written out or as
        /// `\u{..}` escapes, skipping `//` comment lines.
        fn non_ascii_in_string_literals(source: &str) -> Vec<char> {
            let mut found = Vec::new();
            for line in source.lines() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                let mut in_string = false;
                let mut chars = line.chars().peekable();
                while let Some(c) = chars.next() {
                    match (in_string, c) {
                        (true, '\\') => {
                            if chars.next_if_eq(&'u').is_some() && chars.next_if_eq(&'{').is_some()
                            {
                                let hex: String =
                                    chars.by_ref().take_while(|&h| h != '}').collect();
                                found.extend(
                                    u32::from_str_radix(&hex, 16)
                                        .ok()
                                        .and_then(char::from_u32)
                                        .filter(|c| !c.is_ascii()),
                                );
                            } else {
                                chars.next();
                            }
                        }
                        (_, '"') => in_string = !in_string,
                        (true, c) if !c.is_ascii() => found.push(c),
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

        /// Most icons are written as escapes ("\u{231A}"), which the scan
        /// must read as the characters they are.
        #[test]
        fn literal_scan_reads_unicode_escapes() {
            let source = "let w = \"\\u{231A} x\\u{41}\"; let n = \"\\n\";";
            assert_eq!(non_ascii_in_string_literals(source), vec!['⌚']);
        }
    }
}
