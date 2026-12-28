//! Elbow arrows with segments put where the user dragged them
//! (`fixedSegments`): Excalidraw 0.18.1's `handleSegmentMove`,
//! `handleSegmentRelease`, `handleEndpointDrag` and
//! `handleSegmentRenormalization`, ported as written.

use crate::elbow::{corner_points, dist, ends, normalize_update, remove_short_segments, route_between, sub, vector_to_heading, End, Ends, Heading, BASE_PADDING, DEDUP_THRESHOLD};
use rough::Point;

/// A segment kept in place: the one that ends at point `index`.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub index: usize,
    pub start: Point,
    pub end: Point,
}

/// What routing changes of an elbow arrow. Points and segments are from
/// `at`, where the arrow starts.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub at: Point,
    pub points: Vec<Point>,
    pub fixed: Vec<Segment>,
    /// The end has a corner of its own just outside the shape it is bound
    /// to, before the first segment that could be fixed.
    pub start_special: Option<bool>,
    pub end_special: Option<bool>,
}

fn heading(p: Point, from: Point) -> Heading {
    vector_to_heading(sub(p, from))
}

fn horizontal(p: Point, from: Point) -> bool {
    heading(p, from).is_horizontal()
}

impl Route {
    fn from_scene(points: &[Point], fixed: Vec<Segment>, start_special: Option<bool>, end_special: Option<bool>) -> Self {
        let (x, y, points) = normalize_update(points);
        Self { at: [x, y], points, fixed, start_special, end_special }
    }

    fn scene(&self, p: Point) -> Point {
        [self.at[0] + p[0], self.at[1] + p[1]]
    }

    fn scene_points(&self) -> Vec<Point> {
        self.points.iter().map(|p| self.scene(*p)).collect()
    }

    /// Routed afresh between its ends, with nothing fixed.
    pub fn fresh(start: &End, end: &End, dragging: bool) -> Option<Self> {
        let d = ends(start, end, dragging);
        let points = route_between(&d, start.arrowhead, end.arrowhead, start.bound.is_some())?;
        Some(Self::from_scene(&points, Vec::new(), None, None))
    }

    /// `moveFixedSegment`: the segment ending at `index` through `p`. Also
    /// the index it then has.
    pub fn move_segment(&self, index: usize, p: Point, start: &End, end: &End) -> Option<(Self, usize)> {
        if index == 0 || index >= self.points.len() {
            return None;
        }
        let (a, b) = (self.points[index - 1], self.points[index]);
        let flat = horizontal(b, a);
        let q = sub(p, self.at);
        let through = |c: Point| if flat { [c[0], q[1]] } else { [q[0], c[1]] };
        let moved = Segment { index, start: through(a), end: through(b) };
        let mut fixed = self.fixed.clone();
        fixed.retain(|s| s.index != index);
        let at = fixed.iter().filter(|s| s.index < index).count();
        fixed.insert(at, moved);
        let next = self.with_segment(fixed, at, &ends(start, end, false))?;
        let index = next.fixed.get(at)?.index;
        Some((next, index))
    }

    /// `handleSegmentMove`: `fixed`, of which the one at `active` moved.
    fn with_segment(&self, mut fixed: Vec<Segment>, active: usize, d: &Ends) -> Option<Self> {
        if self.fixed.get(active) == Some(&fixed[active]) {
            return Some(self.clone());
        }
        let last = self.points.len() - 1;
        let first_was_fixed = self.fixed.iter().any(|s| s.index == 1);
        let last_was_fixed = self.fixed.iter().any(|s| s.index == last);
        let length = dist(fixed[active].start, fixed[active].end);
        let padding = |h: Heading| {
            let far = if length < BASE_PADDING + 5.0 { length / 2.0 } else { BASE_PADDING };
            let by = if h.is_positive() { far } else { -far };
            if h.is_horizontal() {
                [by, 0.0]
            } else {
                [0.0, by]
            }
        };
        let add = |p: Point, q: Point| [p[0] + q[0], p[1] + q[1]];
        if !first_was_fixed && fixed[active].index == 1 && d.start_el.is_some() {
            fixed[active].start = add(fixed[active].start, padding(d.start_heading));
        }
        if !last_was_fixed && fixed[active].index == last && d.end_el.is_some() {
            fixed[active].end = add(fixed[active].end, padding(d.end_heading));
        }
        for s in &mut fixed {
            (s.start, s.end) = (self.scene(s.start), self.scene(s.end));
        }
        let mut points = self.scene_points();
        let (first_point, last_point) = (points[0], points[last]);
        let Segment { index: to, start, end } = fixed[active].clone();
        let from = to - 1;
        // The points either side follow, along their own segments.
        let across = |horizontal: bool| usize::from(horizontal);
        if from > 0 && points[from] != points[from - 1] {
            let dir = across(horizontal(points[from - 1], points[from]));
            points[from - 1][dir] = start[dir];
        }
        let after = (to < last && points[to] != points[to + 1]).then(|| across(horizontal(points[to + 1], points[to])));
        points[from] = start;
        points[to] = end;
        if let Some(dir) = after {
            points[to + 1][dir] = end[dir];
        }
        if let Some(s) = fixed.iter_mut().find(|s| s.index == from) {
            let dir = across(horizontal(s.end, s.start));
            s.start[dir] = start[dir];
            s.end = start;
        }
        if let Some(s) = fixed.iter_mut().find(|s| s.index == to + 1) {
            let dir = across(horizontal(s.end, s.start));
            s.end[dir] = end[dir];
            s.start = end;
        }
        // The first or last segment moved: new ones join it to the ends.
        if !first_was_fixed && from == 0 {
            let flat = if d.start_el.is_some() { d.start_heading.is_horizontal() } else { horizontal(points[1], points[0]) };
            points.insert(0, if flat { [start[0], first_point[1]] } else { [first_point[0], start[1]] });
            if d.start_el.is_some() {
                points.insert(0, first_point);
            }
            for s in &mut fixed {
                s.index += if d.start_el.is_some() { 2 } else { 1 };
            }
        }
        if !last_was_fixed && to == last {
            points.push(if d.end_heading.is_horizontal() { [end[0], last_point[1]] } else { [last_point[0], end[1]] });
            if d.end_el.is_some() {
                points.push(last_point);
            }
        }
        for s in &mut fixed {
            (s.start, s.end) = (sub(s.start, self.at), sub(s.end, self.at));
        }
        Some(Self::from_scene(&points, fixed, Some(false), Some(false)))
    }

    /// `handleSegmentRelease`: the fixed segment `index` let go of, and the
    /// arrow routed again between its fixed neighbours.
    pub fn release(&self, index: usize, start: &End, end: &End) -> Option<Self> {
        let Some(at) = self.fixed.iter().position(|s| s.index == index) else { return Some(self.clone()) };
        if self.fixed.len() == 1 {
            return Self::fresh(start, end, false);
        }
        let before = at.checked_sub(1).map(|i| &self.fixed[i]);
        let after = self.fixed.get(at + 1);
        let last = self.points[self.points.len() - 1];
        let from = End { point: self.scene(before.map_or([0.0, 0.0], |s| s.end)), bound: start.bound.filter(|_| before.is_none()), hovered: None, arrowhead: false };
        let to = End { point: self.scene(after.map_or(last, |s| s.start)), bound: end.bound.filter(|_| after.is_none()), hovered: None, arrowhead: false };
        let between = route_between(&ends(&from, &to, false), false, false, start.bound.is_some())?;
        let (_, _, restored) = normalize_update(&between);

        let mut points = Vec::new();
        if let Some(s) = before {
            points.extend(self.points[..s.index].iter().map(|p| self.scene(*p)));
        }
        points.extend(restored.iter().map(|p| [from.point[0] + p[0], from.point[1] + p[1]]));
        if let Some(s) = after {
            points.extend(self.points[s.index..].iter().map(|p| self.scene(*p)));
        }
        let was = after.map_or(self.points.len(), |s| s.index) as i64 - before.map_or(0, |s| s.index) as i64 - 1;
        let shift = restored.len() as i64 - 1 - was;
        let mut fixed: Vec<(i64, Segment)> = self.fixed.iter().filter(|s| s.index != index).map(|s| (s.index as i64 + if s.index > index { shift } else { 0 }, s.clone())).collect();
        let mut simple = Vec::new();
        for (i, p) in points.iter().enumerate() {
            if i > 0 && i + 1 < points.len() {
                let (into, out) = (heading(*p, points[i - 1]), heading(points[i + 1], *p));
                let by = if into == out {
                    -1
                } else if into == out.flip() {
                    1
                } else {
                    0
                };
                for s in fixed.iter_mut().filter(|s| s.0 > i as i64) {
                    s.0 += by;
                }
                if by == -1 {
                    continue;
                }
                if by == 1 {
                    simple.push(*p);
                }
            }
            simple.push(*p);
        }
        let fixed = fixed.into_iter().map(|(i, s)| Some(Segment { index: usize::try_from(i).ok()?, ..s })).collect::<Option<Vec<_>>>()?;
        Some(Self::from_scene(&simple, fixed, Some(false), Some(false)))
    }

    /// `handleEndpointDrag`: its ends where `start` and `end` say, the fixed
    /// segments where they are.
    pub fn with_ends(&self, start: &End, end: &End, dragging: bool) -> Option<Self> {
        if self.fixed.is_empty() {
            return Self::fresh(start, end, dragging);
        }
        let d = ends(start, end, dragging);
        let old = self.scene_points();
        let n = old.len();
        let (mut start_special, mut end_special) = (self.start_special == Some(true), self.end_special == Some(true));
        let mut fixed = self.fixed.clone();
        let (skip, skip_end) = (2 + usize::from(start_special), 2 + usize::from(end_special));
        let mut points: Vec<Point> = if skip + skip_end < n { old[skip..n - skip_end].to_vec() } else { Vec::new() };
        // Just outside a shape, the way the arrow leaves it.
        let outside = |p: Point, h: Heading| {
            let by = if h.is_positive() { BASE_PADDING } else { -BASE_PADDING };
            [p[0] + by, p[1] + by]
        };
        {
            let (second, third) = (*old.get(skip - 1)?, *old.get(skip)?);
            let (flat, second_flat) = (d.start_heading.is_horizontal(), horizontal(second, third));
            let p = d.start;
            if d.start_el.is_some() && flat == second_flat {
                let out = outside(p, d.start_heading);
                points.insert(0, if second_flat { [out[0], third[1]] } else { [third[0], out[1]] });
                points.insert(0, if flat { [out[0], p[1]] } else { [p[0], out[1]] });
                if !start_special {
                    start_special = true;
                    fixed.iter_mut().filter(|s| s.index > 1).for_each(|s| s.index += 1);
                }
            } else {
                points.insert(0, if second_flat { [p[0], second[1]] } else { [second[0], p[1]] });
                if start_special {
                    start_special = false;
                    fixed.iter_mut().filter(|s| s.index > 1).for_each(|s| s.index -= 1);
                }
            }
            points.insert(0, p);
        }
        {
            let (second, third) = (*old.get(n.checked_sub(skip_end)?)?, *old.get(n.checked_sub(skip_end + 1)?)?);
            let (flat, second_flat) = (d.end_heading.is_horizontal(), horizontal(third, second));
            let p = d.end;
            if d.end_el.is_some() && flat == second_flat {
                let out = outside(p, d.end_heading);
                points.push(if second_flat { [out[0], third[1]] } else { [third[0], out[1]] });
                points.push(if flat { [out[0], p[1]] } else { [p[0], out[1]] });
                end_special = true;
            } else {
                points.push(if second_flat { [p[0], second[1]] } else { [second[0], p[1]] });
                end_special = false;
            }
            points.push(p);
        }
        let fixed = fixed.iter().map(|s| Some(Segment { index: s.index, start: sub(*points.get(s.index.checked_sub(1)?)?, d.start), end: sub(*points.get(s.index)?, d.start) }));
        let fixed = fixed.collect::<Option<Vec<_>>>()?;
        Some(Self::from_scene(&points, fixed, Some(start_special), Some(end_special)))
    }

    /// `handleSegmentRenormalization`, when a drag ends: segments in line
    /// become one, those of no length go, and an arrow left with none fixed
    /// but at its ends is routed afresh.
    pub fn renormalized(&self, start: &End, end: &End) -> Option<Self> {
        if self.fixed.is_empty() {
            return Some(self.clone());
        }
        let mut fixed = self.fixed.clone();
        let points = self.scene_points();
        let mut merged: Vec<Point> = Vec::new();
        for (i, p) in points.iter().enumerate() {
            if i >= 2 && heading(*p, points[i - 1]) == heading(points[i - 1], points[i - 2]) {
                if let Some(s) = fixed.iter_mut().find(|s| s.index == i) {
                    s.start = sub(points[i - 2], self.at);
                }
                if let Some(at) = fixed.iter().position(|s| s.index == i - 1) {
                    fixed.remove(at);
                }
                merged.pop();
                fixed.iter_mut().filter(|s| s.index > i - 1).for_each(|s| s.index -= 1);
            }
            merged.push(*p);
        }
        let mut next: Vec<Point> = Vec::new();
        for (i, p) in merged.iter().enumerate() {
            if i >= 3 && dist(merged[i - 2], merged[i - 1]) < DEDUP_THRESHOLD {
                fixed.retain(|s| s.index != i - 1 && s.index != i - 2);
                next.truncate(next.len().saturating_sub(2));
                fixed.iter_mut().filter(|s| s.index > i - 2).for_each(|s| s.index = s.index.saturating_sub(2));
                let flat = horizontal(*p, merged[i - 1]);
                next.push(if flat { [p[0], merged[i - 2][1]] } else { [merged[i - 2][0], p[1]] });
                continue;
            }
            next.push(*p);
        }
        fixed.retain(|s| s.index != 1 && s.index != next.len() - 1);
        if fixed.is_empty() {
            return Self::fresh(start, end, false);
        }
        Some(Self::from_scene(&next, fixed, self.start_special, self.end_special))
    }
}

/// A route's corners, as `route_between` finishes them.
pub(crate) fn tidy(points: Vec<Point>) -> Option<Vec<Point>> {
    let points = corner_points(remove_short_segments(points));
    (!points.is_empty()).then_some(points)
}
