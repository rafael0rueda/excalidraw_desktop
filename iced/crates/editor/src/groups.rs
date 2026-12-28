//! Being inside a group (`editingGroupId`): a double click on a selected
//! group's element enters the group, where its elements, or the groups
//! nested in it, are picked on their own. Picking anything outside, or
//! nothing, leaves it.

use crate::geometry::{bounds_of, Bounds};
use crate::Editor;
use scene::Element;

fn in_group(e: &Element, group: &str) -> bool {
    e.group_ids.iter().any(|g| g == group)
}

impl Editor {
    /// The group being edited, while something in it is selected.
    pub(crate) fn group_in(&self) -> Option<&str> {
        let group = self.editing_group.as_deref()?;
        self.selection.iter().filter_map(|id| self.visible(id)).any(|e| in_group(e, group)).then_some(group)
    }

    /// The group `e` is picked with: its outermost, or inside a group the
    /// outermost below that one.
    pub(crate) fn outer_group<'a>(&self, e: &'a Element) -> Option<&'a String> {
        let within = self.group_in().and_then(|g| e.group_ids.iter().position(|x| x == g));
        e.group_ids[..within.unwrap_or(e.group_ids.len())].last()
    }

    /// Keeps the group being edited only if `picked` has something in it.
    pub(crate) fn stay_in_group(&mut self, group: Option<String>, picked: &[String]) {
        self.editing_group = group.filter(|g| picked.iter().filter_map(|id| self.visible(id)).any(|e| in_group(e, g)));
    }

    /// A double click on `id`: into its group, if it was picked with one.
    pub(crate) fn enter_group(&mut self, id: &str) -> bool {
        if !self.selection.iter().any(|s| s == id) {
            return false;
        }
        let Some(group) = self.visible(id).and_then(|e| self.outer_group(e)).cloned() else { return false };
        if self.scene.visible().filter(|e| in_group(e, &group)).count() < 2 {
            return false;
        }
        self.editing_group = Some(group);
        self.selection = self.with_group(id);
        true
    }

    /// Whether Ungroup would do anything.
    pub fn can_ungroup(&self) -> bool {
        self.selected().iter().any(|e| self.outer_group(e).is_some())
    }

    /// The group being edited, for its dashed outline.
    pub fn editing_group_bounds(&self) -> Option<Bounds> {
        let group = self.group_in()?;
        bounds_of(self.scene.visible().filter(|e| in_group(e, group)))
    }
}
