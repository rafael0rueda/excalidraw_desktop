//! Snapping to other shapes (`objectsSnapModeEnabled`): what is dragged,
//! resized, cropped or drawn lines up with the corners, middles and centres
//! of the shapes in view, and keeps the distances already between them.

use crate::geometry::{self, bounds_of, Bounds};
use crate::{Editor, Handle, Modifiers, Tool};
use rough::Point;
use scene::{Element, Kind};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// `SNAP_DISTANCE`, in screen pixels.
const SNAP_PX: f64 = 8.0;
/// `VISIBLE_GAPS_LIMIT_PER_AXIS`: pairs of shapes looked at.
const GAPS_LIMIT: usize = 99_999;

/// A line showing what something is snapped to, in the scene.
#[derive(Clone, Debug, PartialEq)]
pub enum SnapLine {
    /// Through points that line up, a cross on each.
    Points(Vec<Point>),
    /// A distance that is the same as another.
    Gap { from: Point, to: Point, horizontal: bool },
    /// From a point, crossed, to the pointer.
    Pointer(Point, Point),
}

/// The distance between two shapes, one beside the other.
#[derive(Clone, Debug)]
struct Gap {
    start: Bounds,
    end: Bounds,
    length: f64,
    /// What they share across the gap.
    overlap: [f64; 2],
}

/// What there is to snap to: looked up once for each gesture.
#[derive(Debug, Default)]
pub(crate) struct Guides {
    points: Vec<Point>,
    /// Between shapes side by side, and one above the other.
    gaps: [Vec<Gap>; 2],
}

/// What is being dragged, as it was picked up.
#[derive(Clone, Debug)]
pub(crate) struct Moving {
    points: Vec<Point>,
    pub bounds: Bounds,
}

impl Moving {
    pub fn new(elements: &[&Element], p: Point) -> Self {
        Self { points: snap_points(elements), bounds: bounds_of(elements.iter().copied()).unwrap_or([p[0], p[1], p[0], p[1]]) }
    }

    fn by(&self, d: Point) -> (Vec<Point>, Bounds) {
        let b = self.bounds;
        (
            self.points.iter().map(|p| round([p[0] + d[0], p[1] + d[1]])).collect(),
            [b[0] + d[0], b[1] + d[1], b[2] + d[0], b[3] + d[1]].map(round6),
        )
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Place {
    Between,
    After,
    Before,
}

enum Snap<'a> {
    Point(Point, Point),
    Gap(Place, &'a Gap),
}

/// The nearest snaps on one axis: all that are equally near.
struct Nearest<'a> {
    within: f64,
    snaps: Vec<(f64, Snap<'a>)>,
}

impl<'a> Nearest<'a> {
    fn offer(&mut self, offset: f64, snap: Snap<'a>) -> bool {
        let far = offset.abs();
        if far > self.within {
            return false;
        }
        if far < self.within {
            self.snaps.clear();
        }
        self.within = far;
        self.snaps.push((offset, snap));
        true
    }

    fn offset(&self) -> f64 {
        self.snaps.first().map_or(0.0, |s| s.0)
    }
}

fn round6(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

fn round(p: Point) -> Point {
    p.map(round6)
}

fn shared(a: [f64; 2], b: [f64; 2]) -> Option<[f64; 2]> {
    let s = [a[0].max(b[0]), a[1].min(b[1])];
    (s[0] <= s[1]).then_some(s)
}

/// `b` along an axis (0 across, 1 down).
fn span(b: Bounds, axis: usize) -> [f64; 2] {
    [b[axis], b[axis + 2]]
}

fn box_corners(b: Bounds) -> [Point; 4] {
    [[b[0], b[1]], [b[2], b[1]], [b[0], b[3]], [b[2], b[3]]]
}

/// `getElementsCorners`: the points of `elements` that snap. One shape's
/// corners and centre (a diamond's or ellipse's middles instead of
/// corners), or the box's around several.
fn snap_points(elements: &[&Element]) -> Vec<Point> {
    let mut out: Vec<Point> = match elements {
        [] => return Vec::new(),
        [e] => {
            let [a, b, c, d] = geometry::corners(e);
            let mid = |p: Point, q: Point| [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
            let mut v = if matches!(e.kind, Kind::Diamond | Kind::Ellipse) { vec![mid(d, a), mid(a, b), mid(b, c), mid(c, d)] } else { vec![a, b, d, c] };
            v.push(mid(a, c));
            v
        }
        many => {
            let Some(b) = bounds_of(many.iter().copied()) else { return Vec::new() };
            let mut v = box_corners(b).to_vec();
            v.push(geometry::center(b));
            v
        }
    };
    out.iter_mut().for_each(|p| *p = round(*p));
    out
}

/// The gaps along `axis` between boxes that face each other.
fn gaps(boxes: &mut [Bounds], axis: usize) -> Vec<Gap> {
    boxes.sort_by(|a, b| a[axis].total_cmp(&b[axis]));
    let across = 1 - axis;
    let pairs = (0..boxes.len()).flat_map(|i| (i + 1..boxes.len()).map(move |j| (i, j)));
    pairs
        .take(GAPS_LIMIT)
        .filter_map(|(i, j)| {
            let (start, end) = (boxes[i], boxes[j]);
            let length = end[axis] - start[axis + 2];
            let overlap = shared(span(start, across), span(end, across)).filter(|_| length > 0.0)?;
            Some(Gap { start, end, length, overlap })
        })
        .collect()
}

impl Guides {
    /// The nearest things to snap `points`, and the box `b`, to, on each axis.
    fn nearest(&self, points: &[Point], b: Option<Bounds>, within: f64) -> [Nearest<'_>; 2] {
        let mut out = [0, 1].map(|_| Nearest { within, snaps: Vec::new() });
        for p in points {
            for q in &self.points {
                for (axis, near) in out.iter_mut().enumerate() {
                    near.offer(q[axis] - p[axis], Snap::Point(*p, *q));
                }
            }
        }
        let Some(b) = b else { return out };
        for (axis, near) in out.iter_mut().enumerate() {
            let [lo, hi] = span(b, axis);
            for g in self.gaps[axis].iter().filter(|g| shared(span(b, 1 - axis), g.overlap).is_some()) {
                let middle = g.start[axis + 2] + g.length / 2.0;
                let _ = (g.length > hi - lo && near.offer(round6(middle - (lo + hi) / 2.0), Snap::Gap(Place::Between, g)))
                    || near.offer(round6(g.length - (lo - g.end[axis + 2])), Snap::Gap(Place::After, g))
                    || near.offer(round6((g.start[axis] - hi) - g.length), Snap::Gap(Place::Before, g));
            }
        }
        out
    }

    /// The lines for everything `points` and `b` are now exactly on.
    fn lines(&self, points: &[Point], b: Option<Bounds>) -> Vec<SnapLine> {
        let near = self.nearest(points, b, 0.0);
        let mut out = Vec::new();
        for (axis, near) in near.iter().enumerate() {
            let across = 1 - axis;
            let mut lines: Vec<(f64, Vec<Point>)> = Vec::new();
            for (_, snap) in &near.snaps {
                let Snap::Point(p, q) = snap else { continue };
                match lines.iter_mut().find(|l| l.0 == p[axis]) {
                    Some(l) => l.1.extend([*p, *q]),
                    None => lines.push((p[axis], vec![*p, *q])),
                }
            }
            for (_, mut points) in lines {
                points.sort_by(|a, b| a[across].total_cmp(&b[across]));
                points.dedup();
                out.push(SnapLine::Points(points));
            }
        }
        let Some(b) = b else { return out };
        for (axis, near) in near.iter().enumerate() {
            let [lo, hi] = span(b, axis);
            for (_, snap) in &near.snaps {
                let Snap::Gap(place, g) = snap else { continue };
                let Some(s) = shared(span(b, 1 - axis), g.overlap) else { continue };
                let at = (s[0] + s[1]) / 2.0;
                let own = (g.start[axis + 2], g.end[axis]);
                let pair = match place {
                    Place::Between => [(own.0, lo), (hi, own.1)],
                    Place::After => [own, (g.end[axis + 2], lo)],
                    Place::Before => [(hi, g.start[axis]), own],
                };
                for (from, to) in pair {
                    let point = |v: f64| round(if axis == 0 { [v, at] } else { [at, v] });
                    let line = SnapLine::Gap { from: point(from), to: point(to), horizontal: axis == 0 };
                    if !out.contains(&line) {
                        out.push(line);
                    }
                }
            }
        }
        out
    }
}

/// Tools whose shapes snap as they are drawn.
fn snappable(tool: Tool) -> bool {
    matches!(tool, Tool::Rectangle | Tool::Diamond | Tool::Ellipse | Tool::Frame)
}

impl Editor {
    /// `isSnappingEnabled`: Ctrl turns it round while it is held (with the
    /// grid on, Ctrl only leaves the grid).
    fn snaps(&self, m: Modifiers) -> bool {
        if self.snapping {
            !m.ctrl
        } else {
            m.ctrl && self.grid_size().is_none()
        }
    }

    fn in_view(&self) -> impl Iterator<Item = &Element> {
        self.scene.visible().filter(|e| e.kind != Kind::Unknown).filter(|e| {
            let b = geometry::bounds(e);
            self.shown.is_none_or(|v| b[0] <= v[2] && b[2] >= v[0] && b[1] <= v[3] && b[3] >= v[1])
        })
    }

    /// What the selection can snap to, if snapping is on: every shape in
    /// view that is not moving with it, whole groups as one.
    fn guides(&mut self, m: Modifiers) -> Option<Rc<Guides>> {
        if !self.snaps(m) {
            return None;
        }
        if let Some(g) = &self.guides {
            return Some(g.clone());
        }
        let moving: HashSet<String> = self.with_frames(self.selection.clone()).into_iter().collect();
        let others: Vec<&Element> = self.in_view().filter(|e| !moving.contains(&e.id)).collect();
        // `getMaximumGroups`: a label counts with its shape, never alone.
        let mut groups: Vec<Vec<&Element>> = Vec::new();
        let mut known: HashMap<&str, usize> = HashMap::new();
        for e in others {
            let label = e.text.as_ref().and_then(|t| t.container_id.as_ref()).is_some();
            if label && e.group_ids.is_empty() {
                continue;
            }
            let i = *known.entry(e.group_ids.last().unwrap_or(&e.id)).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[i].push(e);
            if let Some(t) = self.bound_text_of(&e.id).and_then(|t| self.visible(&t)) {
                groups[i].push(t);
            }
        }
        let mut boxes: Vec<Bounds> = groups.iter().filter_map(|g| bounds_of(g.iter().copied())).map(|b| b.map(round6)).collect();
        let points = groups.iter().flat_map(|g| snap_points(g)).collect();
        let guides = Rc::new(Guides { points, gaps: [gaps(&mut boxes, 0), gaps(&mut boxes, 1)] });
        self.guides = Some(guides.clone());
        Some(guides)
    }

    /// How far `moving`, dragged by `d`, is from what it snaps to.
    /// `free` says which axes may give.
    pub(crate) fn snap_drag(&mut self, moving: &Moving, d: Point, free: [bool; 2], m: Modifiers) -> Point {
        let Some(g) = self.guides(m) else { return [0.0; 2] };
        let (points, b) = moving.by(d);
        let near = g.nearest(&points, Some(b), SNAP_PX / self.zoom);
        [0, 1].map(|axis| if free[axis] { near[axis].offset() } else { 0.0 })
    }

    /// Shows what `moving` is on, dragged by `d`.
    pub(crate) fn show_drag_snaps(&mut self, moving: &Moving, d: Point, m: Modifiers) {
        if let Some(g) = self.guides(m) {
            let (points, b) = moving.by(d);
            self.snap_lines = g.lines(&points, Some(b));
        }
    }

    /// How far the sides of `b` that `handle` moves, moved by `d`, are from
    /// what they snap to.
    pub(crate) fn snap_sides(&mut self, b: Bounds, handle: Handle, d: Point, m: Modifiers) -> Point {
        let Some(g) = self.guides(m) else { return [0.0; 2] };
        let (sx, sy) = handle.sides();
        let xs = match sx {
            -1 => vec![b[0] + d[0]],
            1 => vec![b[2] + d[0]],
            _ => vec![b[0], b[2]],
        };
        let ys = match sy {
            -1 => vec![b[1] + d[1]],
            1 => vec![b[3] + d[1]],
            _ => vec![b[1], b[3]],
        };
        let points: Vec<Point> = xs.iter().flat_map(|x| ys.iter().map(|y| round([*x, *y]))).collect();
        let near = g.nearest(&points, None, SNAP_PX / self.zoom);
        [near[0].offset(), near[1].offset()]
    }

    /// How far `p`, a corner being drawn, is from what it snaps to.
    pub(crate) fn snap_corner(&mut self, p: Point, m: Modifiers) -> Point {
        let Some(g) = self.guides(m) else { return [0.0; 2] };
        let near = g.nearest(&[round(p)], None, SNAP_PX / self.zoom);
        [near[0].offset(), near[1].offset()]
    }

    /// Shows what the corners of the selection's box are on.
    pub(crate) fn show_box_snaps(&mut self, m: Modifiers) {
        if let (Some(g), Some(b)) = (self.guides(m), self.selection_bounds()) {
            self.snap_lines = g.lines(&box_corners(b.map(round6)), None);
        }
    }

    /// `getSnapLinesAtPointer`: where a shape started at `p` would start,
    /// from `p`, and the lines that show it.
    pub(crate) fn snap_pointer(&self, p: Point, m: Modifiers) -> (Point, Vec<SnapLine>) {
        if !snappable(self.tool) || !self.snaps(m) {
            return ([0.0; 2], Vec::new());
        }
        let mut within = [SNAP_PX / self.zoom; 2];
        let mut found: [Vec<Point>; 2] = Default::default();
        for e in self.in_view() {
            for q in snap_points(&[e]) {
                for axis in 0..2 {
                    let far = (q[axis] - p[axis]).abs();
                    if far <= within[axis] {
                        if far < within[axis] {
                            found[axis].clear();
                        }
                        within[axis] = far;
                        found[axis].push(q);
                    }
                }
            }
        }
        let offset = [0, 1].map(|axis| found[axis].first().map_or(0.0, |q| q[axis] - p[axis]));
        let across = found[0].iter().map(|q| SnapLine::Pointer(*q, [q[0], p[1]]));
        let down = found[1].iter().map(|q| SnapLine::Pointer(*q, [p[0], q[1]]));
        (offset, across.chain(down).collect())
    }
}
