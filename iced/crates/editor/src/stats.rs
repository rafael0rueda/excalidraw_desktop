//! The numbers of the selection, and setting them: Excalidraw 0.18.1's
//! Stats (`components/Stats`), without its panel, which is the app's.
//!
//! A group counts as one thing: it has the box around it, and is scaled as a
//! whole. Several things picked together each get the number typed.

use crate::geometry::{self, bounds_of};
use crate::props::type_name;
use crate::transform::Resize;
use crate::{Editor, Gesture, Handle, Modifiers, Prop};
use rough::Point;
use scene::edit::update_num;
use scene::{Element, Kind};
use serde_json::json;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stat {
    X,
    Y,
    Width,
    Height,
    /// In degrees, from 0 to 360.
    Angle,
    FontSize,
}

impl Stat {
    pub const ALL: [Stat; 6] = [Stat::X, Stat::Y, Stat::Width, Stat::Height, Stat::Angle, Stat::FontSize];

    /// `STEP_SIZE`: with Shift, a drag goes from one multiple of it to the next.
    fn step(self) -> f64 {
        match self {
            Stat::Angle => 15.0,
            Stat::FontSize => 4.0,
            _ => 10.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub stat: Stat,
    /// To two decimals; none when what is selected differs in it.
    pub value: Option<f64>,
    /// A text's size follows its font, an elbow arrow's its route, and an
    /// image being cropped is changed on the drawing.
    pub editable: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    /// What is selected: its type, or "Group", or nothing for a mixture.
    pub kind: Option<&'static str>,
    pub shapes: usize,
    pub rows: Vec<Row>,
    /// All of the picture of the image being cropped.
    pub uncropped: Option<[f64; 2]>,
}

/// What a number is of: a shape, or a group of them.
pub(crate) struct Unit {
    shapes: Vec<Element>,
    /// What moves with them: labels, and what is in a frame.
    rest: Vec<Element>,
}

fn is_frame(e: &Element) -> bool {
    matches!(e.kind, Kind::Frame | Kind::MagicFrame)
}

fn elbowed(e: &Element) -> bool {
    e.linear.as_ref().is_some_and(|l| l.elbowed)
}

fn two_decimals(v: f64) -> f64 {
    // Adding zero turns -0 into 0.
    (v * 100.0).round() / 100.0 + 0.0
}

/// Without what adding and subtracting left behind the number typed.
fn clean(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

impl Unit {
    fn one(&self) -> Option<&Element> {
        if let [e] = self.shapes.as_slice() { Some(e) } else { None }
    }

    /// The text whose size it has: itself, or its label.
    fn text(&self) -> Option<&Element> {
        let e = self.one()?;
        if e.text.is_some() {
            return Some(e);
        }
        self.labels().next()
    }

    fn labels(&self) -> impl Iterator<Item = &Element> {
        let of = |id: &String| self.shapes.iter().any(|s| s.id == *id);
        self.rest.iter().filter(move |e| e.text.as_ref().and_then(|t| t.container_id.as_ref()).is_some_and(of))
    }

    fn value(&self, stat: Stat) -> Option<f64> {
        // Turned, a shape is where its own top left corner is.
        let (at, size) = match self.one() {
            Some(e) => {
                let b = geometry::local_box(e);
                (geometry::to_scene(e, [b[0], b[1]]), [b[2] - b[0], b[3] - b[1]])
            }
            None => {
                let b = bounds_of(self.shapes.iter())?;
                ([b[0], b[1]], [b[2] - b[0], b[3] - b[1]])
            }
        };
        match stat {
            Stat::X => Some(at[0]),
            Stat::Y => Some(at[1]),
            Stat::Width => Some(size[0]),
            Stat::Height => Some(size[1]),
            Stat::Angle => self.one().filter(|e| !is_frame(e) && !elbowed(e)).map(|e| two_decimals(e.angle.to_degrees()).rem_euclid(360.0)),
            Stat::FontSize => self.text()?.text.as_ref().map(|t| t.font_size),
        }
    }

    fn editable(&self, stat: Stat) -> bool {
        !matches!(stat, Stat::Width | Stat::Height) || self.one().is_none_or(|e| e.text.is_none() && !elbowed(e))
    }
}

impl Editor {
    fn stat_units(&self) -> Vec<Unit> {
        let mut units: Vec<(String, Vec<Element>)> = Vec::new();
        for e in self.selected() {
            let key = self.outer_group(e).unwrap_or(&e.id);
            match units.iter_mut().find(|(k, _)| k == key) {
                Some((_, shapes)) => shapes.push(e.clone()),
                None => units.push((key.clone(), vec![e.clone()])),
            }
        }
        let unit = |shapes: Vec<Element>| {
            let ids: Vec<String> = shapes.iter().map(|e| e.id.clone()).collect();
            let rest = self.with_contents(ids.clone()).into_iter().filter(|id| !ids.contains(id));
            Unit { rest: rest.filter_map(|id| self.scene.by_id(&id).cloned()).collect(), shapes }
        };
        units.into_iter().map(|(_, shapes)| unit(shapes)).collect()
    }

    /// The numbers of the selection; none with nothing selected, or a frame
    /// together with something in it.
    pub fn stats(&self) -> Option<Stats> {
        let selected = self.selected();
        let inside = |e: &&Element| e.frame_id.as_ref().is_some_and(|f| self.selection.contains(f));
        if selected.is_empty() || selected.iter().any(inside) {
            return None;
        }
        let units = self.stat_units();
        let cropping = self.cropping().is_some();
        let rows = Stat::ALL.into_iter().filter_map(|stat| {
            let values: Vec<f64> = units.iter().filter_map(|u| u.value(stat)).map(two_decimals).collect();
            let first = *values.first()?;
            let editable = !cropping && units.iter().any(|u| u.value(stat).is_some() && u.editable(stat));
            Some(Row { stat, value: values.iter().all(|v| *v == first).then_some(first), editable })
        });
        let kind = match (selected.as_slice(), units.len()) {
            ([e], _) => Some(match type_name(e) {
                "rectangle" => "Rectangle",
                "diamond" => "Diamond",
                "ellipse" => "Ellipse",
                "arrow" => "Arrow",
                "line" => "Line",
                "freedraw" => "Drawing",
                "text" => "Text",
                "image" if cropping => "Image cropping",
                "image" => "Image",
                "frame" | "magicframe" => "Frame",
                "embeddable" | "iframe" => "Web embed",
                _ => "Shape",
            }),
            (_, 1) => Some("Group"),
            _ => None,
        };
        Some(Stats { kind, shapes: selected.len(), rows: rows.collect(), uncropped: self.uncropped().map(|(_, size)| size.map(two_decimals)) })
    }

    /// The drawing: how many shapes, and how wide and tall it is all told.
    pub fn extent(&self) -> (usize, [f64; 2]) {
        let size = bounds_of(self.scene.visible()).map_or([0.0; 2], |b| [b[2].round() - b[0].round(), b[3].round() - b[1].round()]);
        (self.scene.visible().count(), size)
    }

    /// `getNormalizedGridStep`.
    pub fn set_grid_step(&mut self, step: f64) {
        self.scene.set_app_state("gridStep", json!(step.round().clamp(1.0, 100.0) as i64));
    }

    /// The number typed, for all that is selected: one undo step.
    pub fn set_stat(&mut self, stat: Stat, value: f64) {
        if self.gesture.is_some() || self.cropping().is_some() || !value.is_finite() {
            return;
        }
        self.finish_text();
        let units = self.stat_units();
        self.begin();
        self.apply_stat(&units, stat, |_| value);
        self.stat_done(&units, stat);
    }

    /// A number being dragged, until `stat_end`; `cancel_gesture` puts
    /// everything back.
    pub fn stat_start(&mut self, stat: Stat) {
        if self.gesture.is_some() || self.cropping().is_some() {
            return;
        }
        self.finish_text();
        let units = self.stat_units();
        self.begin();
        self.gesture = Some(Gesture::Stat { stat, units });
    }

    /// Dragged this far from where it started, each from its own number; to
    /// multiples of the step with Shift.
    pub fn stat_drag(&mut self, change: f64, stepped: bool) {
        match self.gesture.take() {
            Some(Gesture::Stat { stat, units }) => {
                self.apply_stat(&units, stat, |v| if stepped { ((v + change) / stat.step()).round() * stat.step() } else { (v + change).round() });
                self.gesture = Some(Gesture::Stat { stat, units });
            }
            other => self.gesture = other,
        }
    }

    pub fn stat_end(&mut self) {
        match self.gesture.take() {
            Some(Gesture::Stat { stat, units }) => self.stat_done(&units, stat),
            other => self.gesture = other,
        }
    }

    fn stat_done(&mut self, units: &[Unit], stat: Stat) {
        if matches!(stat, Stat::X | Stat::Y) {
            let moved: HashSet<String> = units.iter().flat_map(|u| u.shapes.iter().chain(&u.rest)).filter(|e| self.scene.by_id(&e.id).is_some_and(|now| (now.x, now.y) != (e.x, e.y))).map(|e| e.id.clone()).collect();
            self.rebind_moved(&moved);
            for arrow in moved.iter().flat_map(|id| self.bound_arrows_of(id)).collect::<HashSet<_>>() {
                self.tidy_elbow(&arrow);
            }
        }
        self.commit();
    }

    /// Everything from how `units` have it, not from how it is now: a drag
    /// comes here again and again.
    fn apply_stat(&mut self, units: &[Unit], stat: Stat, to: impl Fn(f64) -> f64) {
        let mut moving: HashSet<String> = HashSet::new();
        for u in units {
            let Some(was) = u.value(stat).filter(|_| u.editable(stat)) else { continue };
            let value = to(was);
            moving.extend(u.shapes.iter().map(|e| e.id.clone()));
            match stat {
                Stat::X | Stat::Y => {
                    for e in u.shapes.iter().chain(&u.rest) {
                        moving.insert(e.id.clone());
                        let by = value - was;
                        self.change(&e.id, vec![if stat == Stat::X { update_num("x", clean(e.x + by)) } else { update_num("y", clean(e.y + by)) }]);
                    }
                }
                Stat::Width | Stat::Height => self.size_unit(u, stat, was, value.max(1.0)),
                Stat::Angle => {
                    for e in &u.shapes {
                        self.change(&e.id, vec![update_num("angle", value.rem_euclid(360.0).to_radians())]);
                        self.sync_label(&e.id, false);
                    }
                }
                Stat::FontSize => {
                    let Some(t) = u.text() else { continue };
                    // A label may have made its shape taller: from the start again.
                    for e in u.shapes.iter().chain([t]) {
                        self.change(&e.id, vec![update_num("x", e.x), update_num("y", e.y), update_num("width", e.width), update_num("height", e.height)]);
                    }
                    self.apply(&t.id, &Prop::FontSize(value.round().max(4.0)));
                }
            }
        }
        for id in &moving {
            self.update_bound_arrows(id, &moving);
        }
    }

    /// `resizeSingleElement` by the right side or the bottom, or
    /// `resizeGroup` from the top left.
    fn size_unit(&mut self, u: &Unit, stat: Stat, was: f64, value: f64) {
        let wide = stat == Stat::Width;
        let updates = if let Some(e) = u.one() {
            let b = geometry::local_box(e);
            let c = geometry::center(b);
            let side = |at: f64| -> Point { geometry::to_scene(e, if wide { [b[0] + at, c[1]] } else { [c[0], b[1] + at] }) };
            let resize = Resize::new(vec![e.clone()], if wide { Handle::E } else { Handle::S }, side(was));
            let mut updates = resize.updates(side(value), Modifiers::default());
            if e.linear.is_none() && e.free_draw.is_none() {
                for (_, u) in &mut updates {
                    u.push(update_num(if wide { "width" } else { "height" }, value));
                }
            }
            updates
        } else {
            let Some(b) = bounds_of(u.shapes.iter()).filter(|_| was > 0.0) else { return };
            let scale = value / was;
            for label in u.labels() {
                let size = label.text.as_ref().map_or(20.0, |t| t.font_size);
                self.change(&label.id, vec![update_num("fontSize", size * scale)]);
            }
            let corner = [b[0] + (b[2] - b[0]) * scale, b[1] + (b[3] - b[1]) * scale];
            Resize::new(u.shapes.clone(), Handle::SE, [b[2], b[3]]).updates(corner, Modifiers::default())
        };
        for (id, updates) in updates {
            self.change(&id, updates);
            self.sync_label(&id, true);
        }
    }
}
