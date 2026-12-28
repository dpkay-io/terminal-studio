//! Everything the Markdown preview can draw: each kind of text and block, and
//! what a link does under the pointer.

use egui::{vec2, MouseWheelUnit, PointerButton, Pos2};

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Editor,
        &[
            ("markdown_text_of_every_kind", text_of_every_kind),
            ("markdown_blocks_of_every_kind", blocks_of_every_kind),
            ("following_markdown_links", following_links),
        ],
    )
}

const TEXT: &str = "---
title: not drawn
---
# First level
## Second level
### Third level
#### Fourth level
##### Fifth level
###### Sixth level

Plain, *slanted*, **strong**, ~~struck~~, `inline code` and a footnote[^1].
An image with a name ![the logo](logo.png) and one without ![](bare.png).
Keys <kbd>K</kbd> and a break<br/>made by a tag, then two spaces  
for another.

---

    indented code

```rust
fn main() {
    let answer = 42;
}
```

```unheard-of
in no language
```

```
```

<div>Text of an <b>HTML</b> block <unclosed</div>

<!-- only a comment -->

[^1]: What the footnote says.
";

const BLOCKS: &str = "| Left | Centred | Right |
|:-----|:-------:|------:|
| one  | two<br>lines | 3 |
| four | five | 6 |
| short row |

| A | B |
|---|---|
| a long sentence that has to be wrapped over several lines of its column, because there is no room for all of it in one of them | x |

> A plain quote.

> [!NOTE]
> a note

> [!TIP]
> a tip

> [!IMPORTANT]
> important

> [!WARNING]
> a warning

> [!CAUTION]
> a caution

- [ ] to do
- [x] done

9. nine
10. ten

- outer
  - middle
    - inner

      a second paragraph of it
    ```
    code in an item
    ```
";

/// Opens `name` of alpha, which holds `text`, and shows it as Markdown.
fn preview(h: &mut Harness, name: &str, text: &str) {
    h.write_file(&format!("alpha/{name}"), text);
    h.start_in_alpha();
    let entry = h.in_panel(&format!("\u{1f4dd} {name}"));
    h.click(entry, PointerButton::Primary);
    h.settle("it in an editor", |p| p.panes.len() == 2);
    h.press_shortcut(AppAction::ToggleMarkdownPreview);
}

const MIDDLE: Pos2 = Pos2::new(600.0, 400.0);

fn page_down(h: &mut Harness) {
    h.scroll(MIDDLE, vec2(0.0, -600.0), MouseWheelUnit::Point);
}

fn text_of_every_kind(h: &mut Harness) {
    preview(h, "text.md", TEXT);
    assert!(h.probe().shows("First level"));
    assert!(!h.probe().shows("not drawn"), "the front matter");
    assert!(h.probe().shows("[image: bare.png]"));
    h.record("headings and text");
    page_down(h);
    assert!(h.probe().shows("What the footnote says."));
    assert!(h.probe().shows("in no language"));
    assert!(!h.probe().shows("only a comment"));
    h.record("rules, code, HTML and the footnote");
}

fn blocks_of_every_kind(h: &mut Harness) {
    preview(h, "blocks.md", BLOCKS);
    assert!(h.probe().shows("Centred") && h.probe().shows("short row"));
    h.record("tables and quotes");
    page_down(h);
    assert!(h.probe().shows("code in an item"));
    h.record("alerts and lists");

    // Too many columns for the pane: the table scrolls sideways.
    let columns = 30;
    let row = |cell: &str| format!("|{}\n", format!(" {cell} |").repeat(columns));
    let wide = format!("{}{}{}", row("heading"), row("---"), row("unbreakable"));
    h.write_file("alpha/blocks.md", &wide);
    h.settle("the new text", |p| p.shows("unbreakable"));
    let shown = h.texts("unbreakable").len();
    assert!(shown < columns, "not all of them fit: {shown}");
    h.record("a table wider than the pane");
    h.scroll(MIDDLE, vec2(-400.0, 0.0), MouseWheelUnit::Point);
    h.record("scrolled sideways");
}

fn following_links(h: &mut Harness) {
    let text = "[outside](https://example.com/page)\n\n[here](#first) only\n";
    preview(h, "links.md", text);
    let outside = h.find_text("outside").center();
    h.move_to(outside);
    h.advance(std::time::Duration::from_secs(1));
    assert!(h.probe().shows("https://example.com/page"));
    h.record("where a link goes");
    h.click(outside, PointerButton::Primary);
    let asked = h.asked();
    assert!(
        asked.iter().any(|a| a.contains("example.com/page")),
        "{asked:?}"
    );
    h.record("opened in the browser");

    let inside = h.find_text("here").center();
    h.click(inside, PointerButton::Primary);
    assert!(h.asked().is_empty(), "a place in the file is not opened");
    let beside = h.find_text("only").center();
    h.click(beside, PointerButton::Primary);
    assert!(h.asked().is_empty(), "nor is plain text");
}
