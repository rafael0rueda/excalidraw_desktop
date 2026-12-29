//! The scene widget: the drawing's chunks, tessellated once and drawn under
//! the view transform, with the editor's overlay on top.
//!
//! iced's own `Canvas` cannot do this: its cached geometry is drawn where it
//! was built, so every pan would re-tessellate every element. This widget
//! draws the caches under `renderer.with_transformation`, and they are only
//! rebuilt when the zoom leaves the power-of-two bucket they were built at
//! (so curves stay smooth) or when an edit touches them (plan, W1).

use crate::caret::Marks;
use crate::laser;
use crate::layers::Layers;
use crate::paint::Renderer;
use editor::{Cursor, Editor, Handle};
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::mouse::{self, ScrollDelta};
use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::{
    keyboard, Color, Element, Event, Length, Point, Rectangle, Size, Transformation, Vector,
};
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// The caret's width, in pixels.
const CARET: f32 = 1.5;

/// Where the drawing is on screen: scene point `p` lands at `p * zoom + pan`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub pan: Vector,
    pub zoom: f32,
}

impl View {
    pub const MIN_ZOOM: f32 = 0.1;
    pub const MAX_ZOOM: f32 = 30.0;

    /// Zooms by `factor`, keeping the screen point `anchor` still.
    pub fn zoomed(self, factor: f32, anchor: Point) -> Self {
        let zoom = (self.zoom * factor).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        let f = zoom / self.zoom;
        let pan = Vector::new(
            anchor.x - (anchor.x - self.pan.x) * f,
            anchor.y - (anchor.y - self.pan.y) * f,
        );
        Self { pan, zoom }
    }

    /// Zooms to `zoom` (`getNormalizedZoom`: six decimals, 10% to 3000%),
    /// keeping the screen point `anchor` still.
    pub fn zoom_to(self, zoom: f32, anchor: Point) -> Self {
        let zoom = ((zoom * 1e6).round() / 1e6).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        self.zoomed(zoom / self.zoom, anchor)
    }

    /// The zoom the geometry is built at: the power of two nearest `zoom`.
    pub fn build_zoom(self) -> f32 {
        2f32.powi(self.zoom.log2().round() as i32)
    }

    pub fn to_scene(self, p: Point) -> [f64; 2] {
        [
            f64::from((p.x - self.pan.x) / self.zoom),
            f64::from((p.y - self.pan.y) / self.zoom),
        ]
    }

    pub fn to_screen(self, p: [f64; 2]) -> Point {
        Point::new(
            p[0] as f32 * self.zoom + self.pan.x,
            p[1] as f32 * self.zoom + self.pan.y,
        )
    }
}

/// What the widget reports: pointer events in scene coordinates, or a new view.
#[derive(Debug, Clone)]
pub enum Input {
    Down([f64; 2], editor::Modifiers),
    Move([f64; 2], editor::Modifiers),
    Up([f64; 2], editor::Modifiers),
    DoubleClick([f64; 2]),
    /// The right button: where in the drawing, and where in the widget.
    Context([f64; 2], Point),
    View(View),
    /// View mode: pressed and let go without panning.
    Click([f64; 2]),
}

/// Time spent drawing, for the benchmark: (rebuilding caches, total).
#[derive(Default)]
pub struct Timings {
    pub frames: Vec<(Duration, Duration)>,
}

pub struct SceneView<'a, Message> {
    /// Which tab this is: a laser trail stays in the drawing it is on.
    pub tab: &'a str,
    pub layers: &'a Layers,
    pub editor: &'a Editor,
    pub built_at: &'a RefCell<Option<f32>>,
    pub view: View,
    pub background: Color,
    /// Selection outlines and handles: the theme's accent (Excalidraw's
    /// `--color-selection`).
    pub selection: Color,
    /// The grid's lines: the theme's text colour, faint.
    pub grid: Color,
    /// The caret and selection of the text being typed, and whether the
    /// caret is on just now.
    pub marks: Marks,
    pub caret_on: bool,
    /// The whole picture of the image being cropped.
    pub crop_ghost: Option<&'a iced::widget::image::Handle>,
    /// What a search found, marked, and the one gone to.
    pub found: &'a [editor::Match],
    pub found_at: Option<usize>,
    /// Dragging pans instead of editing: the Hand tool, or Space held.
    pub panning: bool,
    /// View mode: no handles, and a press that does not pan is a click.
    pub view_only: bool,
    /// Zen mode: snap lines are only their crosses, larger.
    pub zen: bool,
    pub timings: Option<&'a RefCell<Timings>>,
    pub on_input: Box<dyn Fn(Input) -> Message + 'a>,
}

#[derive(Default)]
struct State {
    /// A pan in progress: where it started, and the pan then.
    pan: Option<(Point, Vector)>,
    /// The left button went down on the drawing, for the editor.
    editing: bool,
    /// The last click, to tell a double click.
    last_click: Option<iced::advanced::mouse::Click>,
    /// Where the pointer last was, in the window.
    last: Option<Point>,
    modifiers: keyboard::Modifiers,
    /// The laser pointer's trails, and the tab they are on.
    laser: laser::Trails,
    laser_tab: String,
}

/// Whether a quick second press is a double click. With a tool that draws or
/// erases it is a stroke of its own; the text tool's second press is left to
/// the editor, which ignores it rather than ending the text just started.
fn takes_double_click(tool: editor::Tool) -> bool {
    matches!(tool, editor::Tool::Selection | editor::Tool::Text)
}

fn modifiers(m: keyboard::Modifiers) -> editor::Modifiers {
    editor::Modifiers {
        shift: m.shift(),
        alt: m.alt(),
        ctrl: m.command(),
    }
}


fn outline(points: &[Point]) -> Path {
    Path::new(|b| {
        b.move_to(points[0]);
        for p in &points[1..] {
            b.line_to(*p);
        }
        b.close();
    })
}

impl<Message> SceneView<'_, Message> {
    /// The laser pointer is out, and a drag would not pan.
    fn lasing(&self) -> bool {
        self.editor.tool == editor::Tool::Laser && !self.panning
    }

    /// `strokeGrid`: a line every `size`, bold every `gridStep`; the thin
    /// ones dashed, and left out when closer than 10 pixels.
    fn grid(&self, frame: &mut Frame<Renderer>, size: f64, area: Size) {
        let step = self.editor.grid_step();
        let px = (size * f64::from(self.view.zoom)) as f32;
        let regular = Stroke::default().with_width(1.0).with_color(Color { a: self.grid.a * 0.55, ..self.grid });
        let regular = Stroke { line_dash: canvas::LineDash { segments: &[3.0, 3.0], offset: 0 }, ..regular };
        let bold = Stroke::default().with_width(1.0).with_color(self.grid);
        let tl = self.view.to_scene(Point::ORIGIN);
        for (axis, start) in tl.into_iter().enumerate() {
            let first = (start / size).floor() as i64;
            let extent = if axis == 0 { area.width } else { area.height };
            let count = (extent / px).ceil() as i64 + 2;
            for i in first..first + count {
                let major = step > 1.0 && (i as f64).rem_euclid(step) == 0.0;
                if !major && px < 10.0 {
                    continue;
                }
                let at = self.view.to_screen(if axis == 0 { [i as f64 * size, 0.0] } else { [0.0, i as f64 * size] });
                let path = if axis == 0 {
                    Path::line(Point::new(at.x.round() + 0.5, 0.0), Point::new(at.x.round() + 0.5, area.height))
                } else {
                    Path::line(Point::new(0.0, at.y.round() + 0.5), Point::new(area.width, at.y.round() + 0.5))
                };
                frame.stroke(&path, if major { bold } else { regular });
            }
        }
    }

    /// The image being cropped: all of its picture, faint, and its corners
    /// marked (`renderCropHandles`).
    fn crop_marks(&self, frame: &mut Frame<Renderer>, e: &scene::Element) {
        let z = self.view.zoom;
        if let (Some(ghost), Some((centre, [w, h]))) = (self.crop_ghost, self.editor.uncropped()) {
            let size = Size::new(w as f32 * z, h as f32 * z);
            let c = self.view.to_screen(centre);
            let at = Point::new(c.x - size.width / 2.0, c.y - size.height / 2.0);
            frame.draw_image(Rectangle::new(at, size), canvas::Image::new(ghost.clone()).rotation(e.angle as f32).opacity(0.1f32));
        }
        let wide = Stroke::default().with_width(3.0).with_color(self.selection);
        let corners = editor::geometry::corners(e).map(|p| self.view.to_screen(p));
        for i in 0..4 {
            let (before, at, after) = (corners[(i + 3) % 4], corners[i], corners[(i + 1) % 4]);
            let along = |to: Point| {
                let v = to - at;
                let len = v.x.hypot(v.y);
                at + v * (if len > 0.0 { 20f32.min(len / 2.0) / len } else { 0.0 })
            };
            let mark = Path::new(|b| {
                b.move_to(along(before));
                b.line_to(at);
                b.line_to(along(after));
            });
            frame.stroke(&mark, wide);
        }
    }

    /// What the gesture under way is lined up with (`renderSnaps`).
    fn snap_lines(&self, frame: &mut Frame<Renderer>) {
        // `SNAP_COLOR_LIGHT`, `SNAP_COLOR_DARK`.
        let dark = self.background.relative_luminance() < 0.5;
        let color = if dark && !self.zen { Color::from_rgb8(0xff, 0, 0) } else { Color::from_rgb8(0xff, 0x6b, 0x6b) };
        // Zen mode: half as large again, and without the long lines.
        let (size, lines) = if self.zen { (1.5, false) } else { (1.0, true) };
        let line = Stroke::default().with_width(size).with_color(color);
        let to = |p: [f64; 2]| self.view.to_screen(p);
        let path = Path::new(|b| {
            let mut draw = |from: Point, to: Point| {
                b.move_to(from);
                b.line_to(to);
            };
            for snap in &self.editor.snap_lines {
                let crosses = match snap {
                    editor::SnapLine::Points(points) => {
                        if let (Some(first), Some(last), true) = (points.first(), points.last(), lines) {
                            draw(to(*first), to(*last));
                        }
                        points.as_slice()
                    }
                    editor::SnapLine::Pointer(at, pointer) => {
                        if lines {
                            draw(to(*at), to(*pointer));
                        }
                        std::slice::from_ref(at)
                    }
                    editor::SnapLine::Gap { from, to: end, horizontal } => {
                        let (from, end) = (to(*from), to(*end));
                        // Bars at both ends, and two short ones in the middle.
                        let (across, along) = if *horizontal { (Vector::new(0.0, 8.0), Vector::new(2.0, 0.0)) } else { (Vector::new(8.0, 0.0), Vector::new(0.0, 2.0)) };
                        let middle = from + (end - from) * 0.5;
                        if lines {
                            draw(from, end);
                            draw(from - across, from + across);
                            draw(end - across, end + across);
                        }
                        for at in [middle - along, middle + along] {
                            draw(at - across * 0.5, at + across * 0.5);
                        }
                        &[]
                    }
                };
                for p in crosses.iter().map(|p| to(*p)) {
                    let half = 2.0 * size;
                    draw(p - Vector::new(half, half), p + Vector::new(half, half));
                    draw(p - Vector::new(-half, half), p + Vector::new(-half, half));
                }
            }
        });
        frame.stroke(&path, line);
    }

    /// Selection outlines, handles and the rubber band, in screen pixels.
    fn overlay(&self, frame: &mut Frame<Renderer>) {
        let to = |p: [f64; 2]| self.view.to_screen(p);
        let selection = self.selection;
        let line = Stroke::default().with_width(1.0).with_color(selection);
        let ed = self.editor;
        let selected: Vec<_> = ed
            .selection
            .iter()
            .filter_map(|id| ed.scene.by_id(id))
            .filter(|e| !e.is_deleted)
            .collect();
        if selected.len() > 1 {
            for e in &selected {
                frame.stroke(&outline(&editor::geometry::corners(e).map(to)), line);
            }
        }
        if let Some(h) = ed.handles() {
            let cropping = ed.cropping();
            if let Some(e) = cropping {
                self.crop_marks(frame, e);
            } else {
                frame.stroke(&outline(&h.corners.map(to)), line);
            }
            let size = 8.0;
            for (handle, at) in h.handles.iter().filter(|_| cropping.is_none() && !self.view_only) {
                let p = to(*at);
                let shape = if *handle == Handle::Rotation {
                    Path::circle(p, size / 2.0)
                } else {
                    Path::rectangle(
                        Point::new(p.x - size / 2.0, p.y - size / 2.0),
                        Size::new(size, size),
                    )
                };
                frame.fill(&shape, Color::WHITE);
                frame.stroke(&shape, line);
            }
        }
        // The line editor: a circle on every point, a fainter one in the
        // middle of each segment to add a point there.
        for handle in if self.view_only { Vec::new() } else { ed.point_handles() } {
            match handle {
                editor::PointHandle::Point(i, at) => {
                    let dot = Path::circle(to(at), 5.0);
                    let picked = ed.selected_point == Some(i);
                    frame.fill(&dot, if picked { selection } else { Color::WHITE });
                    frame.stroke(&dot, line);
                }
                editor::PointHandle::Fixed(_, at) => {
                    let dot = Path::circle(to(at), 4.0);
                    frame.fill(&dot, Color::WHITE);
                    frame.stroke(&dot, line);
                }
                editor::PointHandle::Mid(_, at) => {
                    let dot = Path::circle(to(at), 4.0);
                    // Solid, to be seen on the line it is on.
                    frame.fill(&dot, Color::WHITE);
                    frame.fill(
                        &dot,
                        Color {
                            a: 0.5,
                            ..selection
                        },
                    );
                }
            }
        }
        // The shape an arrow being drawn would bind to, as Excalidraw
        // highlights it.
        if let Some(e) = ed.binding_hint.as_ref().and_then(|id| ed.scene.by_id(id)) {
            let wide = Stroke::default().with_width(6.0).with_color(Color {
                a: 0.35,
                ..selection
            });
            frame.stroke(&outline(&editor::geometry::corners(e).map(to)), wide);
        }
        if !ed.snap_lines.is_empty() {
            self.snap_lines(frame);
        }
        // What a search found, over the text (`searchMatches`).
        let dark = self.background.relative_luminance() < 0.5;
        for (i, m) in self.found.iter().enumerate() {
            let Some(e) = ed.scene.by_id(&m.id) else { continue };
            let [r, g, b] = match (dark, self.found_at == Some(i)) {
                (false, true) => [255, 124, 0],
                (false, false) => [255, 226, 0],
                (true, true) => [229, 82, 0],
                (true, false) => [99, 52, 0],
            };
            for b2 in &m.boxes {
                let corners = [[b2[0], b2[1]], [b2[2], b2[1]], [b2[2], b2[3]], [b2[0], b2[3]]].map(|p| to(editor::geometry::to_scene(e, p)));
                frame.fill(&outline(&corners), Color::from_rgba8(r, g, b, 0.4));
            }
        }
        // Link icons, top right of linked elements not selected
        // (`renderLinkIcon`), in Excalidraw's blue on a white tile.
        let blue = Color::from_rgb8(0x19, 0x71, 0xc2);
        let size = editor::LINK_SIZE as f32;
        for e in ed.linked().filter(|e| !ed.selection.contains(&e.id)) {
            let [x, y, _, _] = editor::link_handle(e, f64::from(self.view.zoom));
            let at = to([x, y]);
            if at.x < -size || at.y < -size {
                continue;
            }
            let tile = Path::rounded_rectangle(at, Size::new(size, size), 3.0.into());
            frame.fill(&tile, Color { a: 0.85, ..Color::WHITE });
            let k = size / 24.0;
            let p = |x: f32, y: f32| Point::new(at.x + x * k, at.y + y * k);
            let glyph = Path::new(|b| {
                // feather's external-link: a box open at the top right, an arrow out.
                b.move_to(p(18.0, 13.0));
                b.line_to(p(18.0, 21.0));
                b.line_to(p(3.0, 21.0));
                b.line_to(p(3.0, 6.0));
                b.line_to(p(11.0, 6.0));
                b.move_to(p(15.0, 3.0));
                b.line_to(p(21.0, 3.0));
                b.line_to(p(21.0, 9.0));
                b.move_to(p(10.0, 14.0));
                b.line_to(p(21.0, 3.0));
            });
            frame.stroke(&glyph, Stroke::default().with_width(1.5).with_color(blue));
        }
        // The group being worked in: dashed, a little outside it.
        if let Some(b) = ed.editing_group_bounds() {
            let (a, z) = (to([b[0], b[1]]), to([b[2], b[3]]));
            let rect = Path::rectangle(Point::new(a.x - 4.0, a.y - 4.0), Size::new(z.x - a.x + 8.0, z.y - a.y + 8.0));
            frame.stroke(&rect, Stroke { line_dash: canvas::LineDash { segments: &[4.0, 4.0], offset: 0 }, ..line });
        }
        // The caret and selection of the text being typed, in its colour.
        if let Some((e, _)) = ed.editing_text() {
            let c = render::color::parse(&e.stroke_color);
            let color = Color::from_rgba(c.r, c.g, c.b, c.a);
            let z = self.view.zoom;
            for [x, y, w, h] in &self.marks.selection {
                frame.fill_rectangle(to([*x, *y]), Size::new(*w as f32 * z, *h as f32 * z), Color { a: 0.25, ..color });
            }
            if let Some([x, y, _, h]) = self.marks.caret.filter(|_| self.caret_on) {
                let at = to([x, y]);
                frame.fill_rectangle(Point::new(at.x.round(), at.y), Size::new(CARET, h as f32 * z), color);
            }
        }
        // The frame a drag would drop into (`frameToHighlight`).
        if let Some(f) = ed.frame_hint.as_ref().and_then(|id| ed.scene.by_id(id)) {
            let wide = Stroke::default().with_width(2.0).with_color(selection);
            frame.stroke(&outline(&editor::geometry::corners(f).map(to)), wide);
        }
        if let Some(m) = ed.marquee {
            let (a, b) = (to([m[0], m[1]]), to([m[2], m[3]]));
            let rect = Path::rectangle(a, Size::new(b.x - a.x, b.y - a.y));
            frame.fill(
                &rect,
                Color {
                    a: 0.08,
                    ..selection
                },
            );
            frame.stroke(&rect, line);
        }
    }
}

impl<Message, Theme> Widget<Message, Theme, Renderer> for SceneView<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let started = Instant::now();
        let bounds = layout.bounds();
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                ..renderer::Quad::default()
            },
            self.background,
        );

        let build_zoom = self.view.build_zoom();
        if *self.built_at.borrow() != Some(build_zoom) {
            self.layers.clear_caches();
            *self.built_at.borrow_mut() = Some(build_zoom);
        }
        // What part of the scene is on screen: chunks off it are skipped.
        let tl = self.view.to_scene(Point::ORIGIN);
        let br = self.view.to_scene(Point::new(bounds.width, bounds.height));
        let mut rebuilt = Duration::ZERO;
        let scale = self.view.zoom / build_zoom;
        let transform =
            Transformation::translate(bounds.x + self.view.pan.x, bounds.y + self.view.pan.y)
                * Transformation::scale(scale);
        renderer.with_layer(bounds, |renderer| {
            if let Some(size) = self.editor.grid_size() {
                let mut frame = Frame::new(renderer, bounds.size());
                self.grid(&mut frame, size, bounds.size());
                renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| renderer.draw_geometry(frame.into_geometry()));
            }
            for chunk in &self.layers.chunks {
                let Some(b) = chunk.bounds else { continue };
                if b[2] < tl[0] || b[0] > br[0] || b[3] < tl[1] || b[1] > br[1] {
                    continue;
                }
                let rect = Rectangle::new(
                    Point::new(b[0] as f32 * build_zoom, b[1] as f32 * build_zoom),
                    Size::new(
                        ((b[2] - b[0]) as f32 * build_zoom).max(1.0),
                        ((b[3] - b[1]) as f32 * build_zoom).max(1.0),
                    ),
                );
                let geometry = chunk.cache.draw_with_bounds(renderer, rect, |frame| {
                    let t = Instant::now();
                    self.layers.draw_chunk(frame, chunk, build_zoom);
                    rebuilt += t.elapsed();
                });
                renderer
                    .with_transformation(transform, |renderer| renderer.draw_geometry(geometry));
            }
            let mut frame = Frame::new(renderer, bounds.size());
            self.overlay(&mut frame);
            let state = tree.state.downcast_ref::<State>();
            state.laser.draw(&mut frame, self.view, started);
            if let Some(p) = cursor.position_in(bounds).filter(|_| self.lasing() && state.pan.is_none()) {
                laser::dot(&mut frame, p);
            }
            renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
                renderer.draw_geometry(frame.into_geometry())
            });
        });
        if let Some(timings) = self.timings {
            timings
                .borrow_mut()
                .frames
                .push((rebuilt, started.elapsed()));
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let m = modifiers(state.modifiers);
        let local = |p: Point| p - Vector::new(bounds.x, bounds.y);
        if state.laser_tab != self.tab {
            state.laser.clear();
            self.tab.clone_into(&mut state.laser_tab);
        }
        match event {
            // The trails fade a frame at a time, until they are gone.
            Event::Window(iced::window::Event::RedrawRequested(now)) if !state.laser.is_empty() => {
                state.laser.fade(*now);
                shell.request_redraw();
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(mods)) => state.modifiers = *mods,
            Event::Mouse(mouse::Event::ButtonPressed(button)) => {
                let Some(p) = cursor.position_in(bounds) else {
                    return;
                };
                if *button == mouse::Button::Middle
                    || (*button == mouse::Button::Left && self.panning)
                {
                    state.pan = Some((p, self.view.pan));
                } else if *button == mouse::Button::Right {
                    shell.publish((self.on_input)(Input::Context(self.view.to_scene(p), p)));
                } else if *button == mouse::Button::Left {
                    let click = iced::advanced::mouse::Click::new(p, *button, state.last_click);
                    state.last_click = Some(click);
                    if click.kind() == iced::advanced::mouse::click::Kind::Double && takes_double_click(self.editor.tool) {
                        shell.publish((self.on_input)(Input::DoubleClick(self.view.to_scene(p))));
                        shell.capture_event();
                        return;
                    }
                    state.editing = true;
                    state.last = cursor.position();
                    if self.lasing() {
                        state.laser.start(self.view.to_scene(p), Instant::now());
                        shell.request_redraw();
                    }
                    shell.publish((self.on_input)(Input::Down(self.view.to_scene(p), m)));
                } else {
                    return;
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(button)) => {
                if let Some((start, pan)) = state.pan.take() {
                    if self.view_only && *button == mouse::Button::Left && pan == self.view.pan {
                        shell.publish((self.on_input)(Input::Click(self.view.to_scene(start))));
                    }
                    shell.capture_event();
                }
                if state.editing {
                    state.editing = false;
                    // Under a button or a panel the cursor has no position here
                    // (`Stack` levitates it), but the gesture still has to end.
                    if let Some(p) = cursor.land().position().or(state.last) {
                        shell.publish((self.on_input)(Input::Up(self.view.to_scene(local(p)), m)));
                    }
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let p = local(*position);
                state.last = Some(*position);
                if let Some((start, pan)) = state.pan {
                    shell.publish((self.on_input)(Input::View(View {
                        pan: pan + (p - start),
                        ..self.view
                    })));
                    shell.capture_event();
                } else if state.editing || bounds.contains(*position) {
                    if state.editing && self.lasing() {
                        state.laser.add(self.view.to_scene(p), Instant::now());
                        shell.request_redraw();
                    }
                    shell.publish((self.on_input)(Input::Move(self.view.to_scene(p), m)));
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let Some(p) = cursor.position_in(bounds) else {
                    return;
                };
                let (dx, dy) = match *delta {
                    ScrollDelta::Lines { x, y } => (x * 60.0, y * 60.0),
                    ScrollDelta::Pixels { x, y } => (x, y),
                };
                // As in Excalidraw: the wheel pans, with Ctrl it zooms.
                let view = if state.modifiers.command() {
                    self.view.zoomed((dy / 300.0).exp(), p)
                } else if state.modifiers.shift() {
                    View {
                        pan: self.view.pan + Vector::new(dy, 0.0),
                        ..self.view
                    }
                } else {
                    View {
                        pan: self.view.pan + Vector::new(dx, dy),
                        ..self.view
                    }
                };
                shell.publish((self.on_input)(Input::View(view)));
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if state.pan.is_some() {
            return mouse::Interaction::Grabbing;
        }
        if self.lasing() && cursor.is_over(layout.bounds()) {
            // Its dot is drawn with the drawing.
            return mouse::Interaction::Hidden;
        }
        let over = cursor.position_in(layout.bounds()).map(|p| self.view.to_scene(p));
        if self.view_only && over.is_some_and(|p| self.editor.link_at(p).is_some()) {
            return mouse::Interaction::Pointer;
        }
        if self.panning {
            return mouse::Interaction::Grab;
        }
        let Some(p) = cursor.position_in(layout.bounds()) else {
            return mouse::Interaction::None;
        };
        match self.editor.cursor_at(self.view.to_scene(p)) {
            Cursor::Default => mouse::Interaction::None,
            Cursor::Move => mouse::Interaction::Move,
            Cursor::Crosshair => mouse::Interaction::Crosshair,
            Cursor::Grab | Cursor::Resize(Handle::Rotation) => mouse::Interaction::Grab,
            Cursor::Resize(Handle::N | Handle::S) => mouse::Interaction::ResizingVertically,
            Cursor::Resize(Handle::E | Handle::W) => mouse::Interaction::ResizingHorizontally,
            Cursor::Resize(Handle::NE | Handle::SW) => mouse::Interaction::ResizingDiagonallyUp,
            Cursor::Resize(_) => mouse::Interaction::ResizingDiagonallyDown,
        }
    }
}

impl<'a, Message: 'a, Theme: 'a> From<SceneView<'a, Message>>
    for Element<'a, Message, Theme, Renderer>
{
    fn from(view: SceneView<'a, Message>) -> Self {
        Element::new(view)
    }
}
