//! Ctrl+arrow on a shape: another like it on that side, joined by an elbow
//! arrow (`element/flowchart.ts`). While Ctrl is held they are a preview:
//! the same arrow again adds one more, another arrow starts over on that
//! side, Escape drops them. Letting go of Ctrl keeps them.

use crate::elbow::{self, Heading};
use crate::geometry::bounds;
use crate::{update, update_points, Editor, Gesture};
use rough::Point;
use scene::edit::{new_element, num, random_id};
use scene::{Element, Kind};
use serde_json::{json, Value};

/// `VERTICAL_OFFSET`, `HORIZONTAL_OFFSET`: the gap between shapes.
const GAP: f64 = 100.0;
/// `createBindingArrow`'s `PADDING`.
const PADDING: f64 = 6.0;

/// What a new shape takes from the one it is added to.
const LOOKS: [&str; 11] =
    ["type", "width", "height", "roundness", "roughness", "backgroundColor", "strokeColor", "strokeWidth", "opacity", "fillStyle", "strokeStyle"];

impl Editor {
    /// The shapes joined to `node` by elbow arrows on side `to`
    /// (`getSuccessors`, `getPredecessors`).
    pub(crate) fn joined(&self, node: &Element, to: Heading) -> Vec<Element> {
        let mut out = Vec::new();
        for from_here in [true, false] {
            for a in self.scene.visible() {
                let Some(l) = a.linear.as_ref().filter(|l| l.elbowed) else { continue };
                let bindings = self.bindings_of(a);
                let end = |start: bool| bindings.iter().find(|(s, _)| *s == start).map(|(_, id)| id.as_str());
                if end(from_here) != Some(node.id.as_str()) {
                    continue;
                }
                let Some(other) = end(!from_here).and_then(|id| self.visible(id)) else { continue };
                let Some(p) = (if from_here { l.points.first() } else { l.points.last() }) else { continue };
                if elbow::side_of(node, [a.x + p[0], a.y + p[1]]) == to {
                    out.push(other.clone());
                }
            }
        }
        out
    }

    /// `getOffsets`: where one more goes: straight across if that is free,
    /// else on alternate sides of what is there.
    fn next_place(&self, e: &Element, to: Heading) -> Point {
        let linked = self.joined(e, to);
        let vertical = matches!(to, Heading::Up | Heading::Down);
        let back = if matches!(to, Heading::Up | Heading::Left) { -1.0 } else { 1.0 };
        let (across, along) = (GAP + e.width, GAP + e.height);
        let clear = linked.iter().all(|o| {
            if vertical {
                o.x + o.width < e.x || o.x > e.x + e.width
            } else {
                o.y + o.height < e.y || o.y > e.y + e.height
            }
        });
        let n = linked.len();
        let steps = if clear {
            0.0
        } else if n % 2 == 1 {
            n.div_ceil(2) as f64
        } else {
            -(n as f64) / 2.0
        };
        if vertical {
            [e.x + steps * across, e.y + back * along]
        } else {
            [e.x + back * across, e.y + steps * along]
        }
    }

    /// `addNewNodes`: `n` of them, spread evenly about the middle.
    fn spread(e: &Element, to: Heading, n: usize) -> Vec<Point> {
        let back = if matches!(to, Heading::Up | Heading::Left) { -1.0 } else { 1.0 };
        let (across, along) = (GAP + e.width, GAP + e.height);
        let middle = (n as f64 - 1.0) / 2.0;
        (0..n)
            .map(|i| {
                let step = i as f64 - middle;
                if matches!(to, Heading::Up | Heading::Down) {
                    [e.x + step * across, e.y + back * along]
                } else {
                    [e.x + back * across, e.y + step * along]
                }
            })
            .collect()
    }

    /// Ctrl and an arrow key. False if there is nothing to add to.
    pub(crate) fn flowchart(&mut self, to: Heading) -> bool {
        let (start, count) = match &self.gesture {
            Some(Gesture::Flowchart { start, to: was, count, .. }) => (start.clone(), if *was == to { count + 1 } else { 1 }),
            Some(_) => return false,
            None => match self.selection.as_slice() {
                [id] => (id.clone(), 1),
                _ => return false,
            },
        };
        self.drop_flowchart();
        let Some(e) = self.visible(&start).filter(|e| matches!(e.kind, Kind::Rectangle | Kind::Diamond | Kind::Ellipse)).cloned() else {
            return false;
        };
        let places = if count == 1 { vec![self.next_place(&e, to)] } else { Self::spread(&e, to, count) };
        self.begin();
        let mut ids = Vec::new();
        for at in places {
            let mut raw = new_element("rectangle", at[0], at[1], &self.style);
            for key in LOOKS {
                if let Some(v) = e.raw().get(key) {
                    raw.insert(key.into(), v.clone());
                }
            }
            let Some(node) = self.add(self.scene.elements.len(), raw) else { continue };
            let arrow = self.joining_arrow(&e, &node, to);
            ids.push(node);
            ids.extend(arrow);
        }
        // All in the shape's frame, if all of them touch it.
        if let Some(frame) = e.frame_id.as_deref().and_then(|f| self.visible(f)).map(|f| (f.id.clone(), bounds(f))) {
            let touches = |b: [f64; 4]| b[0] <= frame.1[2] && frame.1[0] <= b[2] && b[1] <= frame.1[3] && frame.1[1] <= b[3];
            if ids.iter().filter_map(|id| self.scene.by_id(id)).all(|n| touches(bounds(n))) {
                for id in &ids {
                    self.change(id, vec![update("frameId", frame.0.clone())]);
                }
            }
        }
        // Faint until Ctrl is let go.
        self.erasing = ids.iter().cloned().collect();
        self.gesture = Some(Gesture::Flowchart { start, to, count, ids });
        true
    }

    /// `createBindingArrow`: from `e` to the new shape `node`, bound to both.
    fn joining_arrow(&mut self, e: &Element, node: &str, to: Heading) -> Option<String> {
        let n = self.scene.by_id(node)?.clone();
        let mid = |e: &Element| [e.x + e.width / 2.0, e.y + e.height / 2.0];
        let (a, b) = (mid(e), mid(&n));
        let (from, end) = match to {
            Heading::Up => ([a[0], e.y - PADDING], [b[0], n.y + n.height + PADDING]),
            Heading::Down => ([a[0], e.y + e.height + PADDING], [b[0], n.y - PADDING]),
            Heading::Right => ([e.x + e.width + PADDING, a[1]], [n.x - PADDING, b[1]]),
            Heading::Left => ([e.x - PADDING, a[1]], [n.x + n.width + PADDING, b[1]]),
        };
        let mut style = self.style.clone();
        style.elbow = true;
        let mut raw = new_element("arrow", from[0], from[1], &style);
        for key in ["strokeColor", "strokeStyle", "strokeWidth", "opacity", "roughness"] {
            if let Some(v) = e.raw().get(key) {
                raw.insert(key.into(), v.clone());
            }
        }
        let id = random_id();
        raw.insert("id".into(), json!(id));
        raw.insert("startArrowhead".into(), Value::Null);
        let (_, points) = update_points(&[[0.0, 0.0], [end[0] - from[0], end[1] - from[1]]]);
        raw.insert("points".into(), points);
        for (key, p, target) in [("startBinding", from, e), ("endBinding", end, &n)] {
            let [fx, fy] = elbow::fixed_point_for(p, target);
            raw.insert(key.into(), json!({ "elementId": target.id, "focus": 0, "gap": 0, "fixedPoint": [num(fx), num(fy)] }));
        }
        raw.insert("width".into(), num((end[0] - from[0]).abs()));
        raw.insert("height".into(), num((end[1] - from[1]).abs()));
        let id = self.add(self.scene.elements.len(), raw)?;
        for target in [&e.id, &n.id] {
            let mut bound = match self.scene.by_id(target).and_then(|t| t.raw().get("boundElements")) {
                Some(Value::Array(b)) => b.clone(),
                _ => Vec::new(),
            };
            bound.push(json!({ "id": id, "type": "arrow" }));
            self.change(target, vec![update("boundElements", Value::Array(bound))]);
        }
        self.reroute(&id);
        Some(id)
    }

    /// Takes the preview away again.
    pub(crate) fn drop_flowchart(&mut self) {
        if let Some(Gesture::Flowchart { start, ids, .. }) = &self.gesture {
            self.changes.ids.extend(ids.iter().chain([start]).cloned());
            self.changes.order = true;
            self.gesture = None;
            self.erasing.clear();
            self.history.cancel(&mut self.scene);
        }
    }

    /// Ctrl let go: they are kept, and the first new shape is selected.
    pub(crate) fn finish_flowchart(&mut self) {
        let Some(Gesture::Flowchart { ids, .. }) = &self.gesture else { return };
        let ids = ids.clone();
        self.gesture = None;
        self.erasing.clear();
        self.changes.ids.extend(ids.iter().cloned());
        self.commit();
        self.selection = ids.into_iter().take(1).collect();
    }

    /// Ctrl was let go. True if that kept a flowchart's new shapes.
    pub fn ctrl_released(&mut self) -> bool {
        let open = matches!(self.gesture, Some(Gesture::Flowchart { .. }));
        self.finish_flowchart();
        open
    }
}
