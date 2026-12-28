//! Cropping an image (`element/cropElement.ts`): while it is being cropped,
//! its corners and sides cut it or give back what was cut, and dragging it
//! moves the picture behind the cut. The app starts it, since only the app
//! knows how large the picture itself is.

use crate::transform::Handle;
use crate::{geometry, update, update_num, Editor, Gesture, Modifiers};
use rough::Point;
use scene::edit::{num, Updates};
use scene::{Element, Kind};
use serde_json::{json, Value};

/// `MINIMAL_CROP_SIZE`.
const LEAST: f64 = 10.0;

/// The image being cropped, and its picture's own size in pixels.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cropping {
    id: String,
    natural: [f64; 2],
}

/// An image as cropped: the whole picture in the drawing's units, and how
/// much of it is cut away on each side as shown (flips counted in).
struct Cut {
    natural: [f64; 2],
    whole: [f64; 2],
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    flip: [bool; 2],
}

impl Cut {
    fn new(e: &Element, natural: [f64; 2]) -> Option<Self> {
        let img = e.image.as_ref()?;
        let [x, y, w, h, nw, nh] = img.crop.unwrap_or([0.0, 0.0, natural[0], natural[1], natural[0], natural[1]]);
        if [w, h, nw, nh].iter().any(|v| v.is_nan() || *v <= 0.0) {
            return None;
        }
        let whole = [e.width * nw / w, e.height * nh / h];
        let flip = [img.scale[0] < 0.0, img.scale[1] < 0.0];
        let (mut left, mut top) = (x * whole[0] / nw, y * whole[1] / nh);
        let (mut right, mut bottom) = (whole[0] - left - e.width, whole[1] - top - e.height);
        if flip[0] {
            std::mem::swap(&mut left, &mut right);
        }
        if flip[1] {
            std::mem::swap(&mut top, &mut bottom);
        }
        // Rounding, or a crop written by something else, may be a hair out.
        let [left, right, top, bottom] = [left, right, top, bottom].map(|v| v.max(0.0));
        Some(Self { natural: [nw, nh], whole, left, right, top, bottom, flip })
    }

    /// The `crop` for what is shown starting at `at` in the whole picture,
    /// `size` large; null when that is all of it.
    fn crop(&self, at: Point, size: [f64; 2]) -> Value {
        let mut v = [0.0; 4];
        for i in 0..2 {
            let k = self.natural[i] / self.whole[i];
            let start = if self.flip[i] { self.whole[i] - at[i] - size[i] } else { at[i] };
            v[i] = (start * k).max(0.0);
            v[i + 2] = size[i] * k;
        }
        let [nw, nh] = self.natural;
        if (v[2] - nw).abs() < 1e-4 && (v[3] - nh).abs() < 1e-4 {
            return Value::Null;
        }
        json!({ "x": num(v[0]), "y": num(v[1]), "width": num(v[2]), "height": num(v[3]), "naturalWidth": num(nw), "naturalHeight": num(nh) })
    }
}

fn within(v: f64, most: f64) -> f64 {
    v.max(LEAST).min(most)
}

/// `cropElement`: `e` with `handle` moved by `d` (along its own sides).
/// `keep`: its proportions stay.
fn cropped(e: &Element, natural: [f64; 2], handle: Handle, d: Point, keep: bool) -> Option<Updates> {
    let cut = Cut::new(e, natural)?;
    let (sx, sy) = handle.sides();
    let (w, h) = (e.width, e.height);
    let most_w = w + if sx < 0 { cut.left } else { cut.right };
    let most_h = h + if sy < 0 { cut.top } else { cut.bottom };
    let (out_x, out_y) = (d[0] * f64::from(sx), d[1] * f64::from(sy));
    let mut nw = if sx == 0 { w } else { within(w + out_x, most_w) };
    let mut nh = if sy == 0 { h } else { within(h + out_y, most_h) };
    let ratio = w / h;
    if keep && ratio.is_finite() && ratio > 0.0 {
        // A side takes the other two with it, evenly about the middle.
        let most_w = if sx == 0 { w + 2.0 * cut.left.min(cut.right) } else { most_w };
        let most_h = if sy == 0 { h + 2.0 * cut.top.min(cut.bottom) } else { most_h };
        if sy == 0 || (sx != 0 && out_x > out_y) {
            nh = within(nw / ratio, most_h);
            nw = nh * ratio;
        } else {
            nw = within(nh * ratio, most_w);
            nh = nw / ratio;
        }
    }
    let place = |side: i8, was: f64, now: f64| match side {
        -1 => was - now,
        1 => 0.0,
        _ => (was - now) / 2.0,
    };
    let (x0, y0) = (place(sx, w, nw), place(sy, h, nh));
    let centre = geometry::to_scene(e, [x0 + nw / 2.0, y0 + nh / 2.0]);
    Some(vec![
        update_num("x", centre[0] - nw / 2.0),
        update_num("y", centre[1] - nh / 2.0),
        update_num("width", nw),
        update_num("height", nh),
        update("crop", cut.crop([cut.left + x0, cut.top + y0], [nw, nh])),
    ])
}

impl Editor {
    /// The one selected image, if it is not being cropped already.
    pub fn croppable(&self) -> Option<&Element> {
        let [id] = self.selection.as_slice() else { return None };
        self.visible(id).filter(|e| e.kind == Kind::Image && !crate::arrange::is_locked(e) && self.cropping().is_none())
    }

    /// Starts cropping it; `natural` is its picture's own size.
    pub fn start_crop(&mut self, natural: [f64; 2]) {
        if let Some(id) = self.croppable().map(|e| e.id.clone()) {
            self.crop = Some(Cropping { id, natural });
        }
    }

    /// The image being cropped. Picking or deleting something ends it.
    pub fn cropping(&self) -> Option<&Element> {
        let c = self.crop.as_ref()?;
        self.visible(&c.id).filter(|_| self.selection.as_slice() == [c.id.as_str()])
    }

    pub(crate) fn finish_crop(&mut self) -> bool {
        self.crop.take().is_some()
    }

    /// Where all of the picture is, uncropped, to show faintly: its centre,
    /// width and height.
    pub fn uncropped(&self) -> Option<(Point, [f64; 2])> {
        let e = self.cropping()?;
        e.image.as_ref()?.crop?;
        let cut = Cut::new(e, self.crop.as_ref()?.natural)?;
        let centre = geometry::to_scene(e, [cut.whole[0] / 2.0 - cut.left, cut.whole[1] / 2.0 - cut.top]);
        Some((centre, cut.whole))
    }

    /// A press while an image is being cropped. False if it was not on it,
    /// which ends the cropping.
    pub(crate) fn crop_down(&mut self, p: Point) -> bool {
        let Some(e) = self.cropping().cloned() else {
            self.finish_crop();
            return false;
        };
        match self.handle_at(p) {
            Some(Handle::Rotation) => return true,
            Some(handle) => {
                self.begin();
                self.gesture = Some(Gesture::Crop { original: Box::new(e), handle: Some(handle), start: p });
                return true;
            }
            None => {}
        }
        if self.element_at(p).is_none_or(|hit| hit.id != e.id) {
            self.finish_crop();
            return false;
        }
        if e.image.as_ref().is_none_or(|i| i.crop.is_none()) {
            // Nothing cut away to move into view: the image itself moves.
            return false;
        }
        self.begin();
        self.gesture = Some(Gesture::Crop { original: Box::new(e), handle: None, start: p });
        true
    }

    pub(crate) fn crop_move(&mut self, e: &Element, handle: Option<Handle>, start: Point, p: Point, m: Modifiers) {
        let Some(natural) = self.crop.as_ref().map(|c| c.natural) else { return };
        let mut p = p;
        if let Some(handle) = handle.filter(|_| p != start) {
            p = self.snap(p, m);
            if e.angle.abs() <= 0.01 {
                let off = self.snap_sides(geometry::bounds(e), handle, [p[0] - start[0], p[1] - start[1]], m);
                p = [p[0] + off[0], p[1] + off[1]];
            }
        }
        let d = geometry::rotate([p[0] - start[0], p[1] - start[1]], [0.0, 0.0], -e.angle);
        let updates = match handle {
            Some(handle) => cropped(e, natural, handle, d, m.shift),
            // The picture follows the pointer. (Excalidraw moves it by picture
            // pixels, so there it runs ahead or falls behind.)
            None => Cut::new(e, natural).map(|c| {
                let at = [(c.left - d[0]).clamp(0.0, c.left + c.right), (c.top - d[1]).clamp(0.0, c.top + c.bottom)];
                vec![update("crop", c.crop(at, [e.width, e.height]))]
            }),
        };
        if let Some(updates) = updates {
            self.change(&e.id, updates);
            let moving = std::collections::HashSet::from([e.id.clone()]);
            self.update_bound_arrows(&e.id, &moving);
        }
        if handle.is_some() && e.angle.abs() <= 0.01 {
            self.show_box_snaps(m);
        }
    }
}
