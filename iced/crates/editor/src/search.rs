//! Finding text in the drawing (`SearchMenu`), with where each match is as
//! shown, to mark it.

use crate::geometry::Bounds;
use crate::{text, text_box, Editor};
use scene::{Element, Kind};

/// Words shown around a match, and how much of those before it.
const WORDS_BEFORE: usize = 2;
const WORDS_AFTER: usize = 5;
const CHARS_BEFORE: usize = 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    /// The text element it is in.
    pub id: String,
    /// Some of the text before it, the match, and some after.
    pub preview: [String; 3],
    /// What it covers, a box for each line, in the element's own coordinates
    /// (from its top left, unrotated).
    pub boxes: Vec<Bounds>,
}

/// Where `query` is in `text`, whatever the case: byte ranges that do not
/// overlap.
fn find(text: &str, query: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let mut wanted = query.chars();
        let mut here = text[at..].char_indices();
        let end = loop {
            let Some(q) = wanted.next() else { break Some(here.next().map_or(text.len(), |(i, _)| at + i)) };
            match here.next() {
                Some((_, c)) if c == q || c.to_lowercase().eq(q.to_lowercase()) => {}
                _ => break None,
            }
        };
        match end {
            Some(end) if end > at => {
                out.push((at, end));
                at = end;
            }
            _ => at += text[at..].chars().next().map_or(1, char::len_utf8),
        }
    }
    out
}

/// JavaScript's `split(/\s+/)`.
fn words(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find(char::is_whitespace) {
        out.push(&rest[..i]);
        rest = rest[i..].trim_start();
    }
    out.push(rest);
    out
}

/// `getMatchPreview`.
fn preview(text: &str, (from, to): (usize, usize)) -> [String; 3] {
    let (before, after) = (&text[..from], &text[to..]);
    let apart = before.ends_with(char::is_whitespace);
    let list = words(before);
    let start = list.len().saturating_sub(WORDS_BEFORE + 1 + usize::from(!apart));
    let mut shown = list[start..].join(" ");
    let extra = shown.chars().count().saturating_sub(CHARS_BEFORE);
    shown = shown.chars().skip(extra).collect();
    if start > 0 {
        shown.insert_str(0, "...");
    }
    let list = words(after);
    let take = WORDS_AFTER + 1;
    let mut rest = list[..take.min(list.len())].join(" ");
    if list.len() > take {
        rest.push_str("...");
    }
    [shown, text[from..to].to_owned(), rest]
}

impl Editor {
    /// Every place `query` is written, from the top of the drawing down.
    pub fn find(&self, query: &str) -> Vec<Match> {
        let query = query.trim();
        if query.is_empty() {
            return Vec::new();
        }
        let mut texts: Vec<&Element> = self.scene.visible().filter(|e| e.kind == Kind::Text).collect();
        texts.sort_by(|a, b| a.y.total_cmp(&b.y));
        let mut out = Vec::new();
        for e in texts {
            let written = text_box::original(e);
            for at in find(&written, query) {
                let boxes = self.boxes(e, &written, at);
                if !boxes.is_empty() {
                    out.push(Match { id: e.id.clone(), preview: preview(&written, at), boxes });
                }
            }
        }
        out
    }

    /// `getMatchedLines`: what `from..to` of `written` covers as shown.
    fn boxes(&self, e: &Element, written: &str, (from, to): (usize, usize)) -> Vec<Bounds> {
        let Some(t) = &e.text else { return Vec::new() };
        let width = |s: &str| if s.is_empty() { 0.0 } else { self.measure.line_width(s, t.font_family, t.font_size) };
        let high = t.font_size * t.line_height;
        let lines = text::source_lines(written, &t.text);
        let part = |i: usize| {
            let l = &lines[i];
            let (a, b) = (from.max(l.start), to.min(l.start + l.text.len()));
            let (a, b) = (a.checked_sub(l.start)?, b.checked_sub(l.start)?);
            let (before, found) = (l.text.get(..a)?, l.text.get(a..b).filter(|f| !f.is_empty())?);
            let spare = e.width - width(l.text);
            let left = match t.text_align.as_str() {
                "center" => spare / 2.0,
                "right" => spare,
                _ => 0.0,
            } + width(before);
            Some([left, i as f64 * high, left + width(found), (i + 1) as f64 * high])
        };
        (0..lines.len()).filter_map(part).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_do_not_mind_case_or_overlap() {
        assert_eq!(find("aAa", "aa"), [(0, 2)]);
        assert_eq!(find("Éa é", "é"), [(0, 2), (4, 6)]);
        assert_eq!(find("a.b", "."), [(1, 2)]);
        assert!(find("ab", "abc").is_empty());
    }

    #[test]
    fn a_preview_has_a_few_words_either_side() {
        let text = "one two three four five six seven eight nine ten eleven";
        let at = text.find("four").unwrap();
        let [before, found, after] = preview(text, (at, at + 4));
        assert_eq!((before.as_str(), found.as_str(), after.as_str()), ("...two three ", "four", " five six seven eight nine..."));
        assert_eq!(preview("Ab", (0, 1)), ["", "A", "b"].map(str::to_owned));
    }
}
