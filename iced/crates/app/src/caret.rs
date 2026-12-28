//! The caret and the selection of the text being typed.
//!
//! The text box over an element takes the typing, but iced lays its text out
//! on its own: always from the left, and wrapped by its own rules. The letters
//! on screen are the element's, centred or right-aligned and wrapped as
//! Excalidraw wraps them. So iced's caret is hidden, and the caret is drawn
//! here, against the text as it is shown; clicks are looked up the same way.

use crate::measure::Shaped;
use crate::{App, Message};
use editor::{text::normalize, Editor, Measure};
use iced::widget::text_editor::{Action, Content, Cursor, Position};
use iced::Point;
use scene::Element;
use std::time::{Duration, Instant};

/// How long the caret stays on, then off.
pub const BLINK: Duration = Duration::from_millis(500);

/// What the caret and the selection cover, in the drawing: `[x, y, w, h]`.
/// The caret has no width.
#[derive(Debug, Default, PartialEq)]
pub struct Marks {
    pub caret: Option<[f64; 4]>,
    pub selection: Vec<[f64; 4]>,
}

/// A line as shown: its text, and where that starts in what was typed.
#[derive(Debug, PartialEq)]
struct Line<'a> {
    start: usize,
    text: &'a str,
}

/// Where each line of `shown` (wrapped) comes from in `typed`. Wrapping only
/// breaks lines, and drops the spaces it breaks them at.
fn lines<'a>(typed: &str, shown: &'a str) -> Vec<Line<'a>> {
    let mut at = 0;
    let mut out = Vec::new();
    for text in shown.split('\n') {
        out.push(Line { start: at, text });
        at = (at + text.len()).min(typed.len());
        let rest = typed.get(at..).unwrap_or_default();
        let dropped = rest.len() - rest.trim_start_matches(|c: char| c != '\n' && c.is_whitespace()).len();
        at += dropped;
        if typed[at..].starts_with('\n') {
            at += 1;
        }
    }
    out
}

/// The line `offset` is on, and how far into it. Where a line was wrapped,
/// the start of the next one; among the spaces dropped there, the end.
fn place(lines: &[Line], offset: usize) -> (usize, usize) {
    let i = lines.iter().rposition(|l| l.start <= offset).unwrap_or(0);
    let mut within = (offset - lines[i].start.min(offset)).min(lines[i].text.len());
    while !lines[i].text.is_char_boundary(within) {
        within -= 1;
    }
    (i, within)
}

/// A place in the text box as an offset in the text as typed (normalized:
/// a tab is eight spaces there), and back.
fn to_offset(content: &Content, p: Position) -> usize {
    let mut offset = 0;
    for (i, line) in content.lines().enumerate() {
        if i == p.line {
            return offset + normalize(line.text.get(..p.column).unwrap_or(&line.text)).len();
        }
        offset += normalize(&line.text).len() + 1;
    }
    offset
}

fn to_position(content: &Content, offset: usize) -> Position {
    let mut left = offset;
    let mut last = Position { line: 0, column: 0 };
    for (i, line) in content.lines().enumerate() {
        let len = normalize(&line.text).len();
        if left <= len {
            let column = line.text.char_indices().map(|(at, _)| at).find(|at| normalize(&line.text[..*at]).len() >= left);
            return Position { line: i, column: column.unwrap_or(line.text.len()) };
        }
        left -= len + 1;
        last = Position { line: i, column: line.text.len() };
    }
    last
}

/// A text element's lines, laid out.
struct Shown<'a> {
    e: &'a Element,
    lines: Vec<Line<'a>>,
    family: f64,
    size: f64,
    line_height: f64,
    /// 0 for text from the left, 0.5 centred, 1 from the right.
    align: f64,
}

impl<'a> Shown<'a> {
    fn new(e: &'a Element, typed: &str) -> Option<Self> {
        let t = e.text.as_ref()?;
        let align = match t.text_align.as_str() {
            "center" => 0.5,
            "right" => 1.0,
            _ => 0.0,
        };
        Some(Self { e, lines: lines(typed, &t.text), family: t.font_family, size: t.font_size, line_height: t.font_size * t.line_height, align })
    }

    fn width(&self, text: &str) -> f64 {
        if text.is_empty() {
            0.0
        } else {
            Shaped.line_width(text, self.family, self.size)
        }
    }

    /// Where `within` bytes into line `i` is, from the element's left.
    fn x(&self, i: usize, within: usize) -> f64 {
        let text = self.lines[i].text;
        (self.e.width - self.width(text)) * self.align + self.width(&text[..within])
    }

    fn rect(&self, i: usize, from: f64, to: f64) -> [f64; 4] {
        [self.e.x + from, self.e.y + i as f64 * self.line_height, to - from, self.line_height]
    }

    /// The offset nearest to `(x, y)`, from the element's top left.
    fn hit(&self, x: f64, y: f64) -> usize {
        let i = ((y / self.line_height).max(0.0) as usize).min(self.lines.len() - 1);
        let line = &self.lines[i];
        let ends = line.text.char_indices().map(|(at, _)| at).chain([line.text.len()]);
        let near = ends.map(|at| (at, (self.x(i, at) - x).abs())).min_by(|a, b| a.1.total_cmp(&b.1));
        line.start + near.map_or(0, |(at, _)| at)
    }
}

/// What to draw for the text being typed in `editor`.
pub fn marks(editor: &Editor, content: &Content) -> Marks {
    let Some((e, typed)) = editor.editing_text() else { return Marks::default() };
    let Some(shown) = Shown::new(e, &typed) else { return Marks::default() };
    let cursor = content.cursor();
    let at = to_offset(content, cursor.position);
    let (i, within) = place(&shown.lines, at);
    let x = shown.x(i, within);
    let mut marks = Marks { caret: Some(shown.rect(i, x, x)), selection: Vec::new() };
    let other = selected_from(content).map_or(at, |p| to_offset(content, p));
    let (from, to) = (at.min(other), at.max(other));
    if from < to {
        let (first, last) = (place(&shown.lines, from), place(&shown.lines, to));
        for i in first.0..=last.0 {
            let a = if i == first.0 { first.1 } else { 0 };
            let b = if i == last.0 { last.1 } else { shown.lines[i].text.len() };
            if a < b {
                marks.selection.push(shown.rect(i, shown.x(i, a), shown.x(i, b)));
            }
        }
    }
    marks
}

/// The selection's other end.
fn selected_from(content: &Content) -> Option<Position> {
    content.cursor().selection
}

/// Does `action` in the text box, a click or a drag by the text as shown.
/// `zoom` turns the box's pixels into the drawing's.
pub fn perform(editor: &Editor, content: &mut Content, action: Action, zoom: f32) {
    let hit = |p: Point, content: &Content| {
        let (e, typed) = editor.editing_text()?;
        let shown = Shown::new(e, &typed)?;
        Some(to_position(content, shown.hit(f64::from(p.x / zoom), f64::from(p.y / zoom))))
    };
    match action {
        Action::Click(p) => {
            let to = hit(p, content);
            // Also lets go of what was selected.
            content.perform(Action::Click(p));
            if let Some(position) = to {
                content.move_to(Cursor { position, selection: None });
            }
        }
        Action::Drag(p) => {
            let from = content.cursor().selection.unwrap_or(content.cursor().position);
            let Some(position) = hit(p, content) else { return };
            if position == from {
                content.perform(Action::Click(p));
                content.move_to(Cursor { position, selection: None });
            } else {
                content.move_to(Cursor { position, selection: Some(from) });
            }
        }
        other => content.perform(other),
    }
}

impl App {
    /// The text box's typing, moves and clicks.
    pub fn text_action(&mut self, action: Action) {
        // On again at once, so it can be followed while it moves.
        self.caret_since = Instant::now();
        self.caret_on = true;
        let tab = self.tab_mut();
        let Some((_, content)) = &mut tab.text_box else { return };
        let edit = action.is_edit();
        perform(&tab.doc.editor, content, action, tab.view.zoom);
        if edit {
            let typed = content.text();
            tab.doc.editor.set_text(&typed);
        }
    }

    pub fn blink(&mut self, now: Instant) {
        let shown = now.saturating_duration_since(self.caret_since).as_millis() / BLINK.as_millis();
        self.caret_on = shown.is_multiple_of(2);
    }

    /// The clock the caret blinks by, while there is one.
    pub fn blinking(&self) -> Option<iced::Subscription<Message>> {
        self.tab().text_box.as_ref().map(|_| iced::time::every(BLINK).map(Message::Blink))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn starts(typed: &str, shown: &str) -> Vec<usize> {
        lines(typed, shown).iter().map(|l| l.start).collect()
    }

    #[test]
    fn wrapped_lines_are_found_in_what_was_typed() {
        assert_eq!(starts("one two", "one\ntwo"), [0, 4]);
        // A break that was typed, an empty line, and a word cut in two.
        assert_eq!(starts("a\n\nb", "a\n\nb"), [0, 2, 3]);
        assert_eq!(starts("abcdef", "abc\ndef"), [0, 3]);
        // Spaces dropped at both kinds of break.
        assert_eq!(starts("one   two  \nx", "one\ntwo\nx"), [0, 6, 12]);
        assert_eq!(starts("", ""), [0]);
        assert_eq!(starts("né è", "né\nè"), [0, 4]);
    }

    #[test]
    fn a_place_among_dropped_spaces_is_the_end_of_the_line() {
        let l = lines("one   two", "one\ntwo");
        assert_eq!(place(&l, 3), (0, 3));
        assert_eq!(place(&l, 5), (0, 3));
        assert_eq!(place(&l, 6), (1, 0));
        assert_eq!(place(&l, 9), (1, 3));
    }

    #[test]
    fn tabs_count_as_the_spaces_they_become() {
        let c = Content::with_text("a\tb\nc");
        let p = Position { line: 0, column: 2 };
        assert_eq!(to_offset(&c, p), 9);
        assert_eq!(to_position(&c, 9), p);
        assert_eq!(to_offset(&c, Position { line: 1, column: 1 }), 12);
        assert_eq!(to_position(&c, 12), Position { line: 1, column: 1 });
    }
}
