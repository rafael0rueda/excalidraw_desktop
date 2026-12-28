//! Alt+arrow on a shape: to the shape joined to it on that side
//! (`FlowChartNavigator`). The same arrow again goes round the others on
//! that side, or, with none there, on to one not yet visited. Letting go
//! of Alt forgets the way taken.

use crate::elbow::Heading;
use crate::{binding, Editor};
use scene::Element;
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
    /// Alt and an arrow key, with one element selected. True if it is
    /// handled, whether or not there was anywhere to go.
    pub(crate) fn explore(&mut self, to: Heading) -> bool {
        let [id] = self.selection.as_slice() else { return false };
        let Some(e) = self.visible(id).cloned() else { return false };
        if let Some(next) = self.next_joined(&e, to) {
            self.editing_group = None;
            self.selection = vec![next];
        }
        true
    }

    /// `exploreByDirection`.
    fn next_joined(&mut self, e: &Element, to: Heading) -> Option<String> {
        if !binding::is_bindable(e) {
            return None;
        }
        if self.tour.to != Some(to) {
            self.tour = Tour::default();
        }
        self.tour.visited.insert(e.id.clone());
        if self.tour.level.len() > 1 {
            self.tour.at = (self.tour.at + 1) % self.tour.level.len();
            // Undone or deleted meanwhile: looked for again.
            let next = self.tour.level[self.tour.at].clone();
            if self.visible(&next).is_some() {
                return Some(next);
            }
        }
        let level: Vec<String> = self.joined(e, to).into_iter().map(|n| n.id).collect();
        let next = match level.first() {
            Some(first) => {
                let first = first.clone();
                (self.tour.level, self.tour.at) = (level, 0);
                first
            }
            None => [Heading::Up, Heading::Right, Heading::Down, Heading::Left]
                .into_iter()
                .filter(|h| *h != to)
                .flat_map(|h| self.joined(e, h))
                .map(|n| n.id)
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
