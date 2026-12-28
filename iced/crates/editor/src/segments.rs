//! Elbow arrows under the pointer: an end dragged to another place or
//! shape, and a segment dragged by its middle, which then stays where it
//! was put until a double click on its handle lets it go.

use crate::elbow::End;
use crate::elbow_fixed::{Route, Segment};
use crate::{geometry, update, update_num, Editor, PointHandle};
use rough::Point;
use scene::edit::{num, update_points};
use scene::Element;
use serde_json::{json, Value};

/// Shorter on screen than this, a segment has no handle
/// (`isSegmentTooShort`).
const SHORT_PX: f64 = 5.0;

fn is_elbow(e: &Element) -> bool {
    e.linear.as_ref().is_some_and(|l| l.elbowed && l.points.len() >= 2)
}

fn point(v: &Value) -> Option<Point> {
    Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?])
}

/// The arrow's route as the drawing has it. Fixed segments that do not fit
/// its points, from a damaged file, count as not fixed.
fn route_of(e: &Element) -> Option<Route> {
    let points = e.linear.as_ref()?.points.clone();
    let raw = e.raw();
    let segment = |v: &Value| {
        let index = usize::try_from(v.get("index")?.as_u64()?).ok()?;
        let (start, end) = (point(v.get("start")?)?, point(v.get("end")?)?);
        (index > 0 && index < points.len()).then_some(Segment { index, start, end })
    };
    let mut fixed: Vec<Segment> = raw.get("fixedSegments").and_then(Value::as_array).into_iter().flatten().filter_map(segment).collect();
    fixed.sort_by_key(|s| s.index);
    fixed.dedup_by_key(|s| s.index);
    let flag = |key: &str| raw.get(key).and_then(Value::as_bool);
    Some(Route { at: [e.x, e.y], points, fixed, start_special: flag("startIsSpecial"), end_special: flag("endIsSpecial") })
}

pub(crate) fn segments_value(fixed: &[Segment]) -> Value {
    let point = |p: Point| json!([num(p[0]), num(p[1])]);
    if fixed.is_empty() {
        return Value::Null;
    }
    fixed.iter().map(|s| json!({ "index": s.index, "start": point(s.start), "end": point(s.end) })).collect()
}

impl Editor {
    fn elbow(&self, id: &str) -> Option<&Element> {
        self.visible(id).filter(|e| is_elbow(e))
    }

    /// The elbow arrow whose handles are shown: the only one selected.
    fn elbow_edited(&self) -> Option<&Element> {
        let [id] = self.selection.as_slice() else { return None };
        self.elbow(id).filter(|e| !crate::arrange::is_locked(e))
    }

    /// Its handles: both ends, and the middle of every segment.
    pub(crate) fn elbow_handles(&self) -> Vec<PointHandle> {
        let Some((e, r)) = self.elbow_edited().and_then(|e| Some((e, route_of(e)?))) else { return Vec::new() };
        let at = |p: Point| geometry::to_scene(e, p);
        let last = r.points.len() - 1;
        let mut out = vec![PointHandle::Point(0, at(r.points[0])), PointHandle::Point(last, at(r.points[last]))];
        for (i, w) in r.points.windows(2).enumerate() {
            if geometry::distance(w[0], w[1]) * self.zoom < SHORT_PX {
                continue;
            }
            let middle = at([(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0]);
            let fixed = r.fixed.iter().any(|s| s.index == i + 1);
            out.push(if fixed { PointHandle::Fixed(i, middle) } else { PointHandle::Mid(i, middle) });
        }
        out
    }

    /// Gives elbow arrow `id` the route `f` makes of the one it has, its
    /// ends where they are or at `moved`: (the start?, where). False if it
    /// makes none.
    fn route_with(&mut self, id: &str, moved: Option<(bool, Point)>, f: impl FnOnce(&Route, &End, &End) -> Option<Route>) -> bool {
        let Some(a) = self.elbow(id).cloned() else { return false };
        let Some(r) = route_of(&a) else { return false };
        let Some(l) = &a.linear else { return false };
        let bound = |key: &str| -> Option<(Element, [f64; 2])> {
            let b = a.raw().get(key)?;
            Some((self.visible(b.get("elementId")?.as_str()?)?.clone(), point(b.get("fixedPoint")?)?))
        };
        // An end being dragged is on whatever is under it, not on what it
        // is bound to.
        let end = |start: bool, p: Point| {
            let held = moved.filter(|m| m.0 == start);
            let at = held.map_or_else(|| geometry::to_scene(&a, p), |m| m.1);
            let on = if held.is_some() { None } else { bound(if start { "startBinding" } else { "endBinding" }) };
            let over = held.and_then(|_| self.bindable_at(at, id)).and_then(|t| self.visible(&t).cloned());
            (at, on, over)
        };
        let (s, e) = (end(true, r.points[0]), end(false, r.points[r.points.len() - 1]));
        let start = End { point: s.0, bound: s.1.as_ref().map(|(e, fp)| (e, *fp)), hovered: s.2.as_ref(), arrowhead: l.start_arrowhead.is_some() };
        let end = End { point: e.0, bound: e.1.as_ref().map(|(e, fp)| (e, *fp)), hovered: e.2.as_ref(), arrowhead: l.end_arrowhead.is_some() };
        let Some(next) = f(&r, &start, &end) else { return false };
        if next != r {
            // `normalizeArrowElementUpdate`'s fields.
            let updates = vec![
                update_points(&next.points),
                update_num("x", next.at[0]),
                update_num("y", next.at[1]),
                update("fixedSegments", segments_value(&next.fixed)),
                update("startIsSpecial", json!(next.start_special)),
                update("endIsSpecial", json!(next.end_special)),
            ];
            self.change(id, updates);
            self.sync_label(id, false);
        }
        true
    }

    /// An elbow arrow routed again between its ends, bound ones at their
    /// fixed points and fixed segments kept (`updateElbowArrowPoints`).
    pub(crate) fn reroute(&mut self, id: &str) {
        // Fixed segments its ends cannot be joined to are let go.
        let _ = self.route_with(id, None, |r, s, e| r.with_ends(s, e, false)) || self.route_with(id, None, |_, s, e| Route::fresh(s, e, false));
    }

    /// One end of an elbow arrow, dragged to `p`. False if `id` is not one.
    pub(crate) fn drag_elbow_end(&mut self, id: &str, start: bool, p: Point) -> bool {
        if self.elbow(id).is_none() {
            return false;
        }
        let to = Some((start, p));
        let _ = self.route_with(id, to, |r, s, e| r.with_ends(s, e, true)) || self.route_with(id, to, |_, s, e| Route::fresh(s, e, true));
        self.binding_hint = self.bindable_at(p, id);
        true
    }

    /// `moveFixedSegment`: the segment that ends at point `index`, dragged
    /// to go through `p`. The index it has after.
    pub(crate) fn drag_segment(&mut self, id: &str, index: usize, p: Point) -> usize {
        let mut now = index;
        self.route_with(id, None, |r, s, e| {
            let (next, i) = r.move_segment(index, p, s, e)?;
            now = i;
            Some(next)
        });
        now
    }

    /// The end of a drag: an elbow arrow's segments tidied up.
    pub(crate) fn tidy_elbow(&mut self, id: &str) {
        self.route_with(id, None, |r, s, e| r.renormalized(s, e));
    }

    /// A double click on the handle of a segment put in place lets it go
    /// (`deleteFixedSegment`). True if `p` was on any segment's handle.
    pub(crate) fn release_segment_at(&mut self, p: Point) -> bool {
        let Some(id) = self.elbow_edited().map(|e| e.id.clone()) else { return false };
        match self.point_handle_at(p) {
            Some(PointHandle::Fixed(i, _)) => {
                self.begin();
                self.route_with(&id, None, |r, s, e| r.release(i + 1, s, e));
                self.tidy_elbow(&id);
                self.commit();
                true
            }
            Some(PointHandle::Mid(..)) => true,
            _ => false,
        }
    }
}
