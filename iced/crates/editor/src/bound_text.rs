//! Text put into a shape, taken out of it, or given a shape of its own:
//! the right-click menu's entries (`actions/actionBoundText.tsx`).

use crate::{text, update, update_num, Editor};
use scene::edit::new_element;
use scene::{Element, Kind};
use serde_json::{json, Value};

/// `BOUND_TEXT_PADDING`.
const PADDING: f64 = 5.0;

fn is_free_text(e: &Element) -> bool {
    e.text.as_ref().is_some_and(|t| t.container_id.is_none())
}

fn with_bound(e: &Element, text: &str) -> Value {
    let mut bound = match e.raw().get("boundElements") {
        Some(Value::Array(b)) => b.clone(),
        _ => Vec::new(),
    };
    bound.push(json!({ "type": "text", "id": text }));
    Value::Array(bound)
}

impl Editor {
    /// The text and the shape without one, when just those are selected.
    fn text_and_shape(&self) -> Option<(String, String)> {
        let selected = self.selected();
        let [a, b] = selected.as_slice() else { return None };
        let (t, c) = if is_free_text(a) { (a, b) } else { (b, a) };
        let holds = matches!(c.kind, Kind::Rectangle | Kind::Diamond | Kind::Ellipse | Kind::Arrow);
        (is_free_text(t) && holds && self.bound_text_of(&c.id).is_none()).then(|| (t.id.clone(), c.id.clone()))
    }

    pub fn can_bind_text(&self) -> bool {
        self.text_and_shape().is_some()
    }

    /// The selected text becomes the selected shape's label.
    pub fn bind_text(&mut self) {
        let Some((t, c)) = self.text_and_shape() else { return };
        self.begin();
        self.label_with(&t, &c);
        // Just above its shape.
        let at = self.scene.position(&c).map_or(self.scene.elements.len(), |i| i + 1);
        self.move_ids(std::slice::from_ref(&t), at);
        self.commit();
        self.selection = vec![c];
    }

    fn label_with(&mut self, t: &str, c: &str) {
        self.change(t, vec![update("containerId", c), update("verticalAlign", "middle"), update("textAlign", "center"), update("autoResize", true)]);
        if let Some(bound) = self.scene.by_id(c).map(|e| with_bound(e, t)) {
            self.change(c, vec![update("boundElements", bound)]);
        }
        self.sync_label(c, true);
    }

    pub fn can_unbind_text(&self) -> bool {
        self.selected().iter().any(|e| self.bound_text_of(&e.id).is_some())
    }

    /// The labels of the selected shapes become text of their own, unwrapped.
    pub fn unbind_text(&mut self) {
        let labels: Vec<(String, String)> = self.selected().iter().filter_map(|e| Some((e.id.clone(), self.bound_text_of(&e.id)?))).collect();
        if labels.is_empty() {
            return;
        }
        self.begin();
        for (c, t) in labels {
            let Some(e) = self.scene.by_id(&t).cloned() else { continue };
            let original = e.raw().get("originalText").and_then(Value::as_str).unwrap_or_default().to_owned();
            let (w, h) = text::measure(&original, Self::font_of(&e), self.measure.as_ref());
            self.remove_bound(&c, &t);
            self.change(&t, vec![update("containerId", Value::Null), update("text", original), update_num("width", w), update_num("height", h)]);
        }
        self.commit();
    }

    pub fn can_wrap_text(&self) -> bool {
        let selected = self.selected();
        !selected.is_empty() && selected.iter().all(|e| is_free_text(e))
    }

    /// A rectangle around each selected text, which becomes its label.
    pub fn wrap_text(&mut self) {
        if !self.can_wrap_text() {
            return;
        }
        let texts: Vec<Element> = self.selected().into_iter().cloned().collect();
        self.begin();
        let mut made = Vec::new();
        for t in texts {
            let mut raw = new_element("rectangle", t.x - PADDING, t.y - PADDING, &self.style);
            raw.insert("width".into(), scene::edit::num(text::container_dimension(t.width, Kind::Rectangle)));
            raw.insert("height".into(), scene::edit::num(text::container_dimension(t.height, Kind::Rectangle)));
            raw.insert("opacity".into(), json!(100));
            for key in ["angle", "groupIds", "frameId", "boundElements"] {
                raw.insert(key.into(), t.raw().get(key).cloned().unwrap_or(Value::Null));
            }
            let at = self.scene.position(&t.id).unwrap_or(self.scene.elements.len());
            let Some(c) = self.add(at, raw) else { continue };
            // Arrows to the text now go to its shape.
            for a in self.bound_arrows_of(&t.id) {
                let Some(arrow) = self.scene.by_id(&a).cloned() else { continue };
                for key in ["startBinding", "endBinding"] {
                    let Some(mut b) = arrow.raw().get(key).filter(|b| b.get("elementId").and_then(Value::as_str) == Some(&t.id)).cloned() else { continue };
                    b["elementId"] = json!(c);
                    self.change(&a, vec![update(key, b)]);
                }
            }
            self.change(&t.id, vec![update("boundElements", Value::Null)]);
            self.label_with(&t.id, &c);
            made.push(c);
        }
        self.commit();
        self.selection = made;
    }
}
