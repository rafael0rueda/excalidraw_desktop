//! Lines and arrows drawn a click at a time, as Excalidraw's `multiElement`:
//! a click with the tool starts one, each further click adds a point, and the
//! last segment follows the pointer. A click on the last point, Escape or
//! Enter ends it; so does closing a line onto its first point, and an elbow
//! arrow's second click.

use crate::{geometry, update_points, Editor, Gesture, Modifiers, Tool};
use rough::Point;
use scene::Kind;

/// `DRAGGING_THRESHOLD`: less than this many screen pixels is a click.
const DRAGGING_PX: f64 = 10.0;
/// `LINE_CONFIRM_THRESHOLD`: this near a point is on it.
const CONFIRM_PX: f64 = 8.0;

impl Editor {
    pub(crate) fn is_click(&self, from: Point, to: Point) -> bool {
        geometry::distance(from, to) * self.zoom < DRAGGING_PX
    }

    fn on_point(&self, a: Point, b: Point) -> bool {
        geometry::distance(a, b) * self.zoom < CONFIRM_PX
    }

    fn points_of(&self, id: &str) -> Vec<Point> {
        self.scene.by_id(id).and_then(|e| e.linear.as_ref()).map(|l| l.points.clone()).unwrap_or_default()
    }

    fn is_elbow(&self, id: &str) -> bool {
        self.scene.by_id(id).and_then(|e| e.linear.as_ref()).is_some_and(|l| l.elbowed)
    }

    /// The segment after the `committed` points, out to `p`; none while the
    /// pointer is still on the last of them.
    pub(crate) fn points_move(&mut self, id: &str, origin: Point, committed: usize, p: Point, m: Modifiers) {
        if self.is_elbow(id) {
            self.create_to(id, origin, p, m);
        } else {
            let mut points = self.points_of(id);
            points.truncate(committed);
            let Some(&last) = points.last() else { return };
            let to = self.snap(p, m);
            let mut q = [to[0] - origin[0], to[1] - origin[1]];
            if m.shift {
                q = geometry::lock_angle(last, q);
            }
            if committed == 1 || !self.on_point([p[0] - origin[0], p[1] - origin[1]], last) {
                points.push(q);
            }
            self.change(id, vec![update_points(&points)]);
        }
        self.binding_hint = self.scene.by_id(id).filter(|e| e.kind == Kind::Arrow).and_then(|_| self.bindable_at(p, id));
    }

    /// A press while a line is being drawn by clicks.
    pub(crate) fn points_down(&mut self, p: Point, m: Modifiers) {
        let Some(Gesture::Points { id, origin, committed }) = self.gesture.take() else { return };
        let local = [p[0] - origin[0], p[1] - origin[1]];
        let on_last = self.points_of(&id).get(committed.saturating_sub(1)).is_some_and(|l| self.on_point(local, *l));
        if on_last && committed == 1 {
            // Still where it started.
            self.gesture = Some(Gesture::Points { id, origin, committed });
            return;
        }
        if on_last {
            self.gesture = Some(Gesture::Points { id, origin, committed });
            self.finish_points();
            return;
        }
        self.points_move(&id, origin, committed, p, m);
        let mut points = self.points_of(&id);
        let committed = points.len();
        let closed = committed >= 3 && self.on_point(points[0], points[committed - 1]);
        let is_line = self.scene.by_id(&id).is_some_and(|e| e.kind == Kind::Line);
        if closed && is_line {
            points[committed - 1] = points[0];
            self.change(&id, vec![update_points(&points)]);
        }
        let done = (closed && is_line) || self.is_elbow(&id);
        self.gesture = Some(Gesture::Points { id, origin, committed });
        if done {
            self.finish_points();
        }
    }

    /// Ends the line at its last clicked point. With only one, it was
    /// nothing.
    pub(crate) fn finish_points(&mut self) {
        let Some(Gesture::Points { id, committed, .. }) = self.gesture.take() else { return };
        self.binding_hint = None;
        if !self.tool_locked {
            self.tool = Tool::Selection;
        }
        if committed < 2 {
            self.history.cancel(&mut self.scene);
            self.remove_new(&id);
            self.selection.clear();
            return;
        }
        if !self.is_elbow(&id) {
            let mut points = self.points_of(&id);
            points.truncate(committed);
            self.change(&id, vec![update_points(&points)]);
        }
        self.rebind(&id);
        self.commit();
        self.selection = vec![id];
    }

    /// Ends what stays open between clicks or keys: a line drawn by clicks,
    /// a flowchart being added to. Every other action does this first.
    pub fn finish_open(&mut self) {
        match self.gesture {
            Some(Gesture::Points { .. }) => self.finish_points(),
            Some(Gesture::Flowchart { .. }) => self.finish_flowchart(),
            _ => {}
        }
    }
}
