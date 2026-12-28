use std::path::Path;
use std::str::FromStr;
use std::sync::OnceLock;

use egui::text::LayoutJob;
use egui::{Color32, FontId, TextFormat, TextStyle};
use syntect::highlighting::{Color as SynColor, FontStyle, Style, Theme, ThemeItem, ThemeSettings};
use syntect::highlighting::{ScopeSelectors, StyleModifier};
use syntect::parsing::{SyntaxReference, SyntaxSet};

use crate::theme;

static SYNTAX_SET: OnceLock<SyntaxSet> = OnceLock::new();

fn syntax_set() -> &'static SyntaxSet {
    SYNTAX_SET.get_or_init(SyntaxSet::load_defaults_newlines)
}

fn syn_color(c: Color32) -> SynColor {
    SynColor {
        r: c.r(),
        g: c.g(),
        b: c.b(),
        a: c.a(),
    }
}

fn to_egui(c: SynColor) -> Color32 {
    crate::theme::rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

fn build_theme(t: &theme::Theme) -> Theme {
    let fg = syn_color(t.text);
    let bg = syn_color(t.bg_term);

    let scope = |sel: &str, color: Color32| ThemeItem {
        scope: ScopeSelectors::from_str(sel).unwrap_or_default(),
        style: StyleModifier {
            foreground: Some(syn_color(color)),
            background: None,
            font_style: None,
        },
    };

    let scope_italic = |sel: &str, color: Color32| ThemeItem {
        scope: ScopeSelectors::from_str(sel).unwrap_or_default(),
        style: StyleModifier {
            foreground: Some(syn_color(color)),
            background: None,
            font_style: Some(FontStyle::ITALIC),
        },
    };

    Theme {
        name: Some(String::from("terminal-studio")),
        author: None,
        settings: ThemeSettings {
            foreground: Some(fg),
            background: Some(bg),
            ..Default::default()
        },
        scopes: vec![
            scope_italic("comment", t.overlay0),
            scope("keyword, storage.type, storage.modifier", t.mauve),
            scope(
                "keyword.control, keyword.operator.logical, keyword.operator.assignment",
                t.mauve,
            ),
            scope("constant.numeric, constant.language", t.teal),
            scope("string, string.quoted", t.green),
            scope("variable, variable.other", t.text),
            scope("variable.parameter, variable.other.readwrite", t.red),
            scope("entity.name.function, support.function", t.blue),
            scope("entity.name.type, support.type, support.class", t.yellow),
            scope("entity.name.tag", t.red),
            scope("entity.other.attribute-name", t.yellow),
            scope("meta.decorator, punctuation.decorator", t.teal),
            scope("punctuation, meta.brace", t.subtext0),
            scope("constant.character.escape", t.teal),
            scope("markup.heading", t.blue),
            scope("markup.bold", t.text),
            scope("markup.italic", t.text),
            scope("markup.raw, markup.inline.raw", t.green),
        ],
    }
}

fn fallback_extension(ext: &str) -> Option<&'static str> {
    match ext {
        "kt" | "kts" => Some("java"),
        "ts" | "tsx" | "jsx" | "mjs" | "cjs" | "mts" | "cts" => Some("js"),
        "h" | "hpp" | "hxx" | "cc" | "cxx" => Some("cpp"),
        "gradle" => Some("groovy"),
        _ => None,
    }
}

pub fn find_syntax_for_file(path: &Path) -> Option<&'static SyntaxReference> {
    let ss = syntax_set();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        if let Some(syn) = ss.find_syntax_by_extension(ext) {
            return Some(syn);
        }
        if let Some(fallback) = fallback_extension(ext) {
            if let Some(syn) = ss.find_syntax_by_extension(fallback) {
                return Some(syn);
            }
        }
    }
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        return ss.find_syntax_by_extension(name);
    }
    None
}

pub fn find_syntax_for_language(lang: &str) -> Option<&'static SyntaxReference> {
    let ss = syntax_set();
    let lang_lower = lang.to_lowercase();
    ss.find_syntax_by_token(&lang_lower)
        .or_else(|| ss.find_syntax_by_extension(&lang_lower))
}

/// The editor's text format in `color`: its monospace font, lines
/// `theme::code_line_height` apart.
#[expect(
    clippy::disallowed_methods,
    reason = "the code font, at the size the style gives"
)]
fn code_format(ui: &egui::Ui, color: Color32) -> TextFormat {
    let size = ui.style().text_styles[&TextStyle::Monospace].size;
    TextFormat {
        line_height: Some(theme::code_line_height(size)),
        ..TextFormat::simple(FontId::monospace(size), color)
    }
}

pub fn highlight_layout_job(
    ui: &egui::Ui,
    text: &str,
    syntax: &SyntaxReference,
    wrap_width: f32,
) -> LayoutJob {
    let t = theme::active();
    let syn_theme = build_theme(t);
    let ss = syntax_set();
    let h = syntect::highlighting::Highlighter::new(&syn_theme);
    let mut highlight_state =
        syntect::highlighting::HighlightState::new(&h, syntect::parsing::ScopeStack::new());
    let mut parse_state = syntect::parsing::ParseState::new(syntax);

    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;

    for line in LinesWithEndings::new(text) {
        let ops = parse_state.parse_line(line, ss).unwrap_or_default();
        let regions: Vec<(Style, &str)> =
            syntect::highlighting::HighlightIterator::new(&mut highlight_state, &ops, line, &h)
                .collect();

        for (style, segment) in regions {
            let raw_color = to_egui(style.foreground);
            let bg_rgb = [t.md_code_bg.r(), t.md_code_bg.g(), t.md_code_bg.b()];
            let color =
                theme::ensure_readable([raw_color.r(), raw_color.g(), raw_color.b()], bg_rgb);
            let mut format = code_format(ui, color);
            if style.font_style.contains(FontStyle::ITALIC) {
                format.italics = true;
            }
            if style.font_style.contains(FontStyle::UNDERLINE) {
                format.underline = egui::Stroke::new(1.0_f32, color);
            }
            job.append(segment, 0.0, format);
        }
    }

    job
}

/// A file without a syntax, laid out like highlighted code: the editor's
/// monospace font in the text colour.
pub fn plain_layout_job(ui: &egui::Ui, text: &str, wrap_width: f32) -> LayoutJob {
    let mut job =
        LayoutJob::single_section(text.to_owned(), code_format(ui, ui.visuals().text_color()));
    job.wrap.max_width = wrap_width;
    job
}

pub fn highlighted_lines(text: &str, syntax: &SyntaxReference) -> Vec<Vec<(Color32, String)>> {
    let t = theme::active();
    let syn_theme = build_theme(t);
    let ss = syntax_set();
    let h = syntect::highlighting::Highlighter::new(&syn_theme);
    let mut highlight_state =
        syntect::highlighting::HighlightState::new(&h, syntect::parsing::ScopeStack::new());
    let mut parse_state = syntect::parsing::ParseState::new(syntax);

    let mut result = Vec::new();
    for line in LinesWithEndings::new(text) {
        let ops = parse_state.parse_line(line, ss).unwrap_or_default();
        let regions: Vec<(Style, &str)> =
            syntect::highlighting::HighlightIterator::new(&mut highlight_state, &ops, line, &h)
                .collect();
        let spans: Vec<(Color32, String)> = regions
            .into_iter()
            .map(|(style, seg)| {
                (
                    to_egui(style.foreground),
                    seg.trim_end_matches(['\r', '\n']).to_string(),
                )
            })
            .collect();
        result.push(spans);
    }
    result
}

struct LinesWithEndings<'a> {
    remaining: &'a str,
}

impl<'a> LinesWithEndings<'a> {
    fn new(text: &'a str) -> Self {
        Self { remaining: text }
    }
}

impl<'a> Iterator for LinesWithEndings<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        if self.remaining.is_empty() {
            return None;
        }
        let end = self
            .remaining
            .find('\n')
            .map(|i| i + 1)
            .unwrap_or(self.remaining.len());
        let line = &self.remaining[..end];
        self.remaining = &self.remaining[end..];
        Some(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// The tops of a code galley's rows, laid out in a real egui frame.
    fn row_tops(job: impl Fn(&egui::Ui) -> LayoutJob) -> (Vec<f32>, f32) {
        let ctx = egui::Context::default();
        let mut tops = Vec::new();
        let mut size = 0.0;
        let _ = crate::egui_test_frames::run_ui(&ctx, Default::default(), |ui| {
            size = ui.style().text_styles[&TextStyle::Monospace].size;
            let galley = ui.fonts_mut(|f| f.layout_job(job(ui)));
            tops = galley.rows.iter().map(|row| row.min_y()).collect();
        });
        (tops, size)
    }

    const THREE_LINES: &str = "fn a() {}\nlet b = 1;\n// c\n";

    /// Code lines sit `theme::code_line_height` apart (1.5 × the font on a
    /// Mac, 1.35 elsewhere), not packed at the font's own height.
    #[test]
    fn highlighted_lines_are_line_height_apart() {
        let rust = find_syntax_for_file(std::path::Path::new("a.rs")).unwrap();
        let (tops, size) =
            row_tops(|ui| highlight_layout_job(ui, THREE_LINES, rust, f32::INFINITY));
        assert!(tops.len() >= 3, "{tops:?}");
        let step = theme::code_line_height(size);
        assert_eq!(step, (size * theme::CODE_LINE_HEIGHT).round());
        for pair in tops.windows(2).take(2) {
            assert_eq!(pair[1] - pair[0], step, "{tops:?}");
        }
    }

    /// A file with no syntax lays out with the same spacing: a line of
    /// text is the same height either way.
    #[test]
    fn plain_text_lines_match_highlighted_ones() {
        let rust = find_syntax_for_file(std::path::Path::new("a.rs")).unwrap();
        let (plain, _) = row_tops(|ui| plain_layout_job(ui, THREE_LINES, f32::INFINITY));
        let (highlighted, _) =
            row_tops(|ui| highlight_layout_job(ui, THREE_LINES, rust, f32::INFINITY));
        assert_eq!(plain, highlighted);
    }

    #[test]
    fn find_syntax_by_rs_extension() {
        let path = PathBuf::from("test.rs");
        let syn = find_syntax_for_file(&path);
        assert!(syn.is_some());
        assert!(syn.unwrap().name.contains("Rust"));
    }

    #[test]
    fn find_syntax_by_py_extension() {
        let path = PathBuf::from("main.py");
        let syn = find_syntax_for_file(&path);
        assert!(syn.is_some());
        assert!(syn.unwrap().name.contains("Python"));
    }

    #[test]
    fn find_syntax_by_language_name() {
        let syn = find_syntax_for_language("rust");
        assert!(syn.is_some());
        assert!(syn.unwrap().name.contains("Rust"));
    }

    #[test]
    fn find_syntax_by_language_name_case_insensitive() {
        let syn = find_syntax_for_language("JavaScript");
        assert!(syn.is_some());
    }

    #[test]
    fn find_syntax_unknown_extension() {
        let path = PathBuf::from("file.xyzxyz");
        let syn = find_syntax_for_file(&path);
        assert!(syn.is_none());
    }

    #[test]
    fn lines_with_endings_basic() {
        let lines: Vec<&str> = LinesWithEndings::new("a\nb\nc").collect();
        assert_eq!(lines, vec!["a\n", "b\n", "c"]);
    }

    #[test]
    fn lines_with_endings_trailing_newline() {
        let lines: Vec<&str> = LinesWithEndings::new("a\n").collect();
        assert_eq!(lines, vec!["a\n"]);
    }

    #[test]
    fn lines_with_endings_empty() {
        let lines: Vec<&str> = LinesWithEndings::new("").collect();
        assert!(lines.is_empty());
    }

    #[test]
    fn highlighted_lines_produces_output() {
        let syn = find_syntax_for_language("rust").unwrap();
        let lines = highlighted_lines("fn main() {}\n", syn);
        assert_eq!(lines.len(), 1);
        assert!(!lines[0].is_empty());
    }

    #[test]
    fn find_syntax_for_kotlin() {
        let syn = find_syntax_for_file(&PathBuf::from("Main.kt"));
        assert!(syn.is_some(), ".kt should fall back to Java");
    }

    #[test]
    fn find_syntax_for_kotlin_script() {
        let syn = find_syntax_for_file(&PathBuf::from("build.gradle.kts"));
        assert!(syn.is_some(), ".kts should fall back to Java");
    }

    #[test]
    fn find_syntax_for_gradle() {
        let syn = find_syntax_for_file(&PathBuf::from("build.gradle"));
        assert!(syn.is_some(), ".gradle should fall back to Groovy");
    }

    #[test]
    fn find_syntax_for_tsx() {
        let syn = find_syntax_for_file(&PathBuf::from("App.tsx"));
        assert!(syn.is_some(), ".tsx should resolve");
    }

    #[test]
    fn find_syntax_common_extensions() {
        let cases = [
            ("file.rs", true),
            ("file.py", true),
            ("file.js", true),
            ("file.ts", true),
            ("file.java", true),
            ("file.c", true),
            ("file.cpp", true),
            ("file.h", true),
            ("file.cs", true),
            ("file.go", true),
            ("file.rb", true),
            ("file.php", true),
            ("file.swift", false),
            ("file.sh", true),
            ("file.bash", true),
            ("file.json", true),
            ("file.xml", true),
            ("file.html", true),
            ("file.css", true),
            ("file.sql", true),
            ("file.md", true),
            ("file.yaml", true),
            ("file.yml", true),
            ("file.toml", false),
            ("file.kt", true),
            ("file.kts", true),
            ("file.mjs", true),
            ("file.cjs", true),
            ("Makefile", true),
            ("Dockerfile", false),
        ];
        for (name, expected) in cases {
            let result = find_syntax_for_file(&PathBuf::from(name));
            assert_eq!(
                result.is_some(),
                expected,
                "{name}: expected syntax={expected}, got {:?}",
                result.map(|s| &s.name)
            );
        }
    }

    #[test]
    fn highlighted_lines_multi_line() {
        let syn = find_syntax_for_language("python").unwrap();
        let code = "def hello():\n    print(\"hi\")\n";
        let lines = highlighted_lines(code, syn);
        assert_eq!(lines.len(), 2);
    }
}
