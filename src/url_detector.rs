//! Web addresses in a line of text.

use std::ops::Range;
use std::sync::OnceLock;

use regex::Regex;

static URL_REGEX: OnceLock<Regex> = OnceLock::new();

fn url_regex() -> &'static Regex {
    URL_REGEX.get_or_init(|| Regex::new(r"https?://[^\s<>\[\]\{\}|\\^`\x00-\x1f\x7f]+").unwrap())
}

/// The addresses in `text` and where they stand, in bytes.
pub fn detect_urls(text: &str) -> Vec<(Range<usize>, String)> {
    url_regex()
        .find_iter(text)
        .map(|found| {
            let url = without_punctuation(found.as_str());
            (found.start()..found.start() + url.len(), url.to_string())
        })
        .collect()
}

/// `url` without what ends the sentence or closes the brackets and quotes it
/// stands in. A bracket opened within the address belongs to it.
fn without_punctuation(url: &str) -> &str {
    let count = |bracket: char| url.matches(bracket).count();
    let (opened, mut closed) = (count('('), count(')'));
    let mut url = url;
    while let Some(last) = url.chars().last() {
        let is_around = match last {
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' => true,
            ')' => closed > opened,
            _ => false,
        };
        if !is_around {
            break;
        }
        closed -= usize::from(last == ')');
        url = &url[..url.len() - last.len_utf8()];
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<String> {
        let urls = detect_urls(text);
        for (at, url) in &urls {
            assert_eq!(&text[at.clone()], url);
        }
        urls.into_iter().map(|(_, url)| url).collect()
    }

    #[test]
    fn addresses_are_found_where_they_stand() {
        assert_eq!(
            found("日本 http://a.b/c and https://d.e?f=g#h"),
            ["http://a.b/c", "https://d.e?f=g#h"]
        );
        assert!(found("no address: ftp://a.b, http:/x").is_empty());
    }

    #[test]
    fn the_sentence_around_an_address_is_not_part_of_it() {
        for text in [
            "Open http://a.b/c.",
            "(see http://a.b/c)",
            "(see http://a.b/c).",
            "url=\"http://a.b/c\"",
            "is it http://a.b/c?",
            "<http://a.b/c>, then",
        ] {
            assert_eq!(found(text), ["http://a.b/c"], "{text}");
        }
        let with_brackets = "http://a.b/wiki/Rust_(language)";
        assert_eq!(found(with_brackets), [with_brackets]);
        assert_eq!(found(&format!("({with_brackets})")), [with_brackets]);
        let many = format!("http://a.b/({}", ")".repeat(200_000));
        assert_eq!(found(&many), ["http://a.b/()"], "and at once");
    }
}
