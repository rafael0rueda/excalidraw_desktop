//! The drawing, prepared and tessellated in chunks.
//!
//! Elements are prepared once per change (`render::prepare`, as Excalidraw's
//! `ShapeCache`), and tessellated in chunks of consecutive elements, each
//! with its own geometry cache. An edit invalidates only the chunks holding
//! what changed: dragging one element in a 10 000-element drawing
//! re-tessellates 256 of them, not all (plan, phase 1 follow-up: a whole-scene
//! rebuild took 72 ms).

use crate::paint::{self, Images};
use editor::Changes;
use iced::widget::canvas::Cache;
use render::Prepared;
use scene::Scene;
use std::collections::HashMap;

/// Elements per chunk: small enough to re-tessellate within a frame, large
/// enough that drawing the chunks is not many small draws.
const CHUNK: usize = 256;

pub type Bounds = [f64; 4];

pub struct Chunk {
    pub ids: Vec<String>,
    pub cache: Cache,
    pub bounds: Option<Bounds>,
}

pub struct Layers {
    pub prepared: HashMap<String, Prepared>,
    pub images: Images,
    /// What each of `images` was decoded from: its file, crop and flip are
    /// in its pixels, so it is decoded again when one of them changes.
    decoded: HashMap<String, scene::Image>,
    /// The whole picture of the image being cropped, by its element: its
    /// file is not decoded again at each move.
    pub cropping: Option<(String, image::RgbaImage)>,
    pub chunks: Vec<Chunk>,
    chunk_of: HashMap<String, usize>,
    /// The canvas colour, which fills "outline" arrowheads.
    pub canvas_css: String,
    /// What the eraser is over: drawn at a fifth of its opacity
    /// (`ELEMENT_READY_TO_ERASE_OPACITY`).
    pub dimmed: std::collections::HashSet<String>,
}

fn union(a: Option<Bounds>, b: Bounds) -> Option<Bounds> {
    Some(match a {
        Some(a) => [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ],
        None => b,
    })
}

impl Layers {
    pub fn new(scene: &Scene, canvas_css: &str) -> Self {
        let mut layers = Self {
            prepared: HashMap::new(),
            images: Images::new(),
            decoded: HashMap::new(),
            cropping: None,
            chunks: Vec::new(),
            chunk_of: HashMap::new(),
            canvas_css: canvas_css.to_owned(),
            dimmed: Default::default(),
        };
        for e in scene.visible() {
            layers.prepare(scene, &e.id);
        }
        layers.partition(scene);
        layers
    }

    fn prepare(&mut self, scene: &Scene, id: &str) {
        match scene.by_id(id).filter(|e| !e.is_deleted) {
            Some(e) => {
                let mut p = render::prepare(e, scene, &self.canvas_css);
                if self.dimmed.contains(id) {
                    p.opacity *= 0.2;
                }
                if let Some(image) = e.image.as_ref().filter(|i| self.decoded.get(id) != Some(i)) {
                    let kept = self.cropping.as_ref().filter(|(c, _)| c == id).map(|(_, whole)| whole.clone());
                    match kept.or_else(|| crate::images::whole(scene, e)).map(|whole| crate::images::shown(image, whole)) {
                        Some(h) => {
                            self.images.insert(id.to_owned(), h);
                            self.decoded.insert(id.to_owned(), image.clone());
                        }
                        None => {
                            self.images.remove(id);
                            self.decoded.remove(id);
                        }
                    }
                }
                if p.items.is_empty() {
                    self.prepared.remove(id);
                } else {
                    self.prepared.insert(id.to_owned(), p);
                }
            }
            None => {
                self.prepared.remove(id);
                self.images.remove(id);
                self.decoded.remove(id);
            }
        }
    }

    /// Splits the stacking order into chunks, keeping the caches of chunks
    /// whose elements are the same as before.
    fn partition(&mut self, scene: &Scene) {
        let order: Vec<String> = scene
            .visible()
            .map(|e| e.id.clone())
            .filter(|id| self.prepared.contains_key(id))
            .collect();
        let mut old: HashMap<Vec<String>, Cache> =
            self.chunks.drain(..).map(|c| (c.ids, c.cache)).collect();
        self.chunk_of.clear();
        for (i, ids) in order.chunks(CHUNK).enumerate() {
            let ids = ids.to_vec();
            for id in &ids {
                self.chunk_of.insert(id.clone(), i);
            }
            let cache = old.remove(&ids).unwrap_or_default();
            let bounds = ids
                .iter()
                .filter_map(|id| self.prepared.get(id))
                .fold(None, |b, p| union(b, p.bounds));
            self.chunks.push(Chunk { ids, cache, bounds });
        }
    }

    /// Brings everything up to date with what the editor changed.
    pub fn apply(&mut self, scene: &Scene, changes: Changes) {
        if changes.ids.is_empty() && !changes.order {
            return;
        }
        let mut dirty = std::collections::HashSet::new();
        for id in &changes.ids {
            if let Some(&c) = self.chunk_of.get(id) {
                dirty.insert(c);
            }
            self.prepare(scene, id);
        }
        // Anything appearing, disappearing or restacking reshapes the chunks.
        let order_changed = changes.order
            || changes
                .ids
                .iter()
                .any(|id| self.prepared.contains_key(id) != self.chunk_of.contains_key(id));
        if order_changed {
            self.partition(scene);
        }
        for id in &changes.ids {
            if let Some(&c) = self.chunk_of.get(id) {
                dirty.insert(c);
            }
        }
        for c in dirty {
            if let Some(chunk) = self.chunks.get_mut(c) {
                chunk.cache.clear();
                chunk.bounds = chunk
                    .ids
                    .iter()
                    .filter_map(|id| self.prepared.get(id))
                    .fold(None, |b, p| union(b, p.bounds));
            }
        }
    }

    /// The canvas has another colour: what is filled with it is, too.
    pub fn set_canvas(&mut self, scene: &Scene, css: &str) {
        if self.canvas_css == css {
            return;
        }
        css.clone_into(&mut self.canvas_css);
        let hollow = |head: &Option<String>| head.as_ref().is_some_and(|h| h.ends_with("_outline") || h.starts_with("cardinality_zero"));
        let ids = scene.visible().filter(|e| e.linear.as_ref().is_some_and(|l| hollow(&l.start_arrowhead) || hollow(&l.end_arrowhead)));
        let ids = ids.map(|e| e.id.clone()).collect();
        self.apply(scene, Changes { ids, order: false });
    }

    /// The zoom bucket changed: every chunk is tessellated again.
    pub fn clear_caches(&self) {
        for c in &self.chunks {
            c.cache.clear();
        }
    }

    pub fn bounds(&self) -> Option<Bounds> {
        self.chunks.iter().filter_map(|c| c.bounds).reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
    }

    pub fn draw_chunk(
        &self,
        frame: &mut iced::widget::canvas::Frame<paint::Renderer>,
        chunk: &Chunk,
        zoom: f32,
    ) {
        let shown = || chunk.ids.iter().filter_map(|id| Some((id, self.prepared.get(id)?)));
        let clipped = |p: &Prepared| p.clip.is_some() || p.cut.is_some();
        let all: Vec<(&String, &Prepared)> = shown().collect();
        // iced puts what is drawn clipped under all that is not, whichever
        // is drawn first. Where there is some of it, the rest is drawn
        // clipped too, to more than its bounds, so that the order holds.
        let around = chunk.bounds.filter(|_| all.iter().any(|(_, p)| clipped(p))).map(|[x0, y0, x1, y1]| {
            let more = 100.0;
            iced::Rectangle::new(
                iced::Point::new(x0 as f32 * zoom - more, y0 as f32 * zoom - more),
                iced::Size::new((x1 - x0) as f32 * zoom + 2.0 * more, (y1 - y0) as f32 * zoom + 2.0 * more),
            )
        });
        for run in all.chunk_by(|a, b| clipped(a.1) == clipped(b.1)) {
            let draw = |f: &mut iced::widget::canvas::Frame<paint::Renderer>| {
                for (id, p) in run {
                    paint::element(f, id, p, &self.images, zoom);
                }
            };
            match around {
                Some(region) if !clipped(run[0].1) => frame.with_clip(region, draw),
                _ => draw(frame),
            }
        }
    }
}
