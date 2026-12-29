//! Alt+arrow on a shape: to the shape joined to it on that side
//! (`FlowChartNavigator`). The same arrow again goes round the others on
//! that side, or, with none there, on to one not yet visited. Letting go
//! of Alt forgets the way taken.
//!
//! Excalidraw goes along elbow arrows only, and from single shapes. Here
//! any arrow will do, and a group counts as one shape: most library items
//! are groups, with an arrow bound to one of the shapes in them.

use crate::elbow::{self, Heading};
use crate::geometry::bounds_of;
use crate::{binding, Editor};
use rough::Point;
use std::collections::HashSet;

/// Where Alt+arrow has been since Alt was pressed.
#[derive(Debug, Default)]
pub(crate) struct Tour {
    to: Option<Heading>,
    /// The shapes one arrow away on that side, and which one it is at.
    level: Vec<String>,
    at: usize,
    visited: HashSet<String>,
}

impl Editor {
    /// Alt and an arrow key, with one shape or one group selected. True if
    /// it is handled, whether or not there was anywhere to go.
    pub(crate) fn explore(&mut self, to: Heading) -> bool {
        let Some(first) = self.selection.first() else { return false };
        let from = self.selection.clone();
        if from.len() > 1 {
            let whole = self.with_group(first);
            if whole.len() != from.len() || !whole.iter().all(|id| from.contains(id)) {
                return false;
            }
        }
        if let Some(next) = self.next_joined(&from, to) {
            self.select(vec![next]);
        }
        true
    }

    /// What arrows join to the shape or group `from` on side `to`: those it
    /// points at, then those pointing at it. A group is named by its first
    /// element.
    fn neighbours(&self, from: &[String], to: Heading) -> Vec<String> {
        let mut out = Vec::new();
        for from_here in [true, false] {
            for a in self.scene.visible() {
                let Some(l) = &a.linear else { continue };
                let bindings = self.bindings_of(a);
                let end = |start: bool| bindings.iter().find(|(s, _)| *s == start).map(|(_, id)| id);
                let (Some(here), Some(there)) = (end(from_here), end(!from_here)) else { continue };
                if !from.contains(here) || from.contains(there) {
                    continue;
                }
                let Some(p) = (if from_here { l.points.first() } else { l.points.last() }) else { continue };
                if self.side_of_all(from, [a.x + p[0], a.y + p[1]]) != Some(to) {
                    continue;
                }
                let Some(name) = self.with_group(there).into_iter().next() else { continue };
                if !out.contains(&name) {
                    out.push(name);
                }
            }
        }
        out
    }

    /// Which side of a shape, or of a group's bounds, `p` is on.
    fn side_of_all(&self, ids: &[String], p: Point) -> Option<Heading> {
        if let [id] = ids {
            return Some(elbow::side_of(self.visible(id)?, p));
        }
        let b = bounds_of(ids.iter().filter_map(|id| self.visible(id)))?;
        // From the middle, in halves of the box: its diagonals part the sides.
        let x = (2.0 * p[0] - b[0] - b[2]) / (b[2] - b[0]).max(1.0);
        let y = (2.0 * p[1] - b[1] - b[3]) / (b[3] - b[1]).max(1.0);
        Some(match (x.abs() >= y.abs(), x >= 0.0, y >= 0.0) {
            (true, true, _) => Heading::Right,
            (true, false, _) => Heading::Left,
            (false, _, true) => Heading::Down,
            (false, _, false) => Heading::Up,
        })
    }

    /// `exploreByDirection`.
    fn next_joined(&mut self, from: &[String], to: Heading) -> Option<String> {
        if !from.iter().filter_map(|id| self.visible(id)).any(binding::is_bindable) {
            return None;
        }
        if self.tour.to != Some(to) {
            self.tour = Tour::default();
        }
        self.tour.visited.insert(from.first()?.clone());
        if self.tour.level.len() > 1 {
            self.tour.at = (self.tour.at + 1) % self.tour.level.len();
            // Undone or deleted meanwhile: looked for again.
            let next = self.tour.level[self.tour.at].clone();
            if self.visible(&next).is_some() {
                return Some(next);
            }
        }
        let level = self.neighbours(from, to);
        let next = match level.first() {
            Some(first) => {
                let first = first.clone();
                (self.tour.level, self.tour.at) = (level, 0);
                first
            }
            None => [Heading::Up, Heading::Right, Heading::Down, Heading::Left]
                .into_iter()
                .filter(|h| *h != to)
                .flat_map(|h| self.neighbours(from, h))
                .find(|id| !self.tour.visited.contains(id))?,
        };
        self.tour.to = Some(to);
        self.tour.visited.insert(next.clone());
        Some(next)
    }

    /// Alt was let go.
    pub fn alt_released(&mut self) {
        self.tour = Tour::default();
    }
}
