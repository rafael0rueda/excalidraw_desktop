//! Text of a width set by hand: its left or right side pulled wraps its lines
//! to fit, until "Enable text auto-resizing" lets it be as wide as it needs.

use crate::{text, update, update_num, Editor};
use rough::Point;
use scene::edit::Updates;
use scene::Element;
use serde_json::Value;

/// Whether a text is as wide as its longest line (`autoResize`).
pub fn auto_resize(e: &Element) -> bool {
    e.raw().get("autoResize").and_then(Value::as_bool).unwrap_or(true)
}

/// The text as typed, before any wrapping.
pub(crate) fn original(e: &Element) -> String {
    let shown = || e.text.as_ref().map(|t| t.text.clone());
    e.raw().get("originalText").and_then(Value::as_str).map(str::to_owned).or_else(shown).unwrap_or_default()
}

impl Editor {
    /// Text `e` wrapped to `width`, but no narrower than a space and its
    /// padding (`getMinTextElementWidth`). `place` says where it then goes.
    pub(crate) fn wrapped_to(&self, e: &Element, width: f64, place: impl Fn(f64, f64) -> Point) -> Updates {
        let font = Self::font_of(e);
        let m = self.measure.as_ref();
        let least = text::measure("", font, m).0 + text::BOUND_TEXT_PADDING * 2.0;
        let width = width.max(least);
        let wrapped = text::wrap(&original(e), font, width, m);
        let height = text::measure(&wrapped, font, m).1;
        let [x, y] = place(width, height);
        vec![
            update("text", wrapped),
            update_num("width", width),
            update_num("height", height),
            update_num("x", x),
            update_num("y", y),
            update("autoResize", false),
        ]
    }

    /// The one selected text, if its width was set by hand.
    fn fixed_text(&self) -> Option<&Element> {
        let [id] = self.selection.as_slice() else { return None };
        self.visible(id).filter(|e| e.text.is_some() && !auto_resize(e))
    }

    pub fn can_auto_resize(&self) -> bool {
        self.fixed_text().is_some()
    }

    /// Its lines as typed, and as wide as they are.
    pub fn enable_auto_resize(&mut self) {
        self.finish_text();
        let Some(e) = self.fixed_text().cloned() else { return };
        let typed = original(&e);
        let (w, h) = text::measure(&typed, Self::font_of(&e), self.measure.as_ref());
        self.begin();
        self.change(&e.id, vec![update("autoResize", true), update("text", typed), update_num("width", w), update_num("height", h)]);
        let moving = std::collections::HashSet::from([e.id.clone()]);
        self.update_bound_arrows(&e.id, &moving);
        self.commit();
    }
}
