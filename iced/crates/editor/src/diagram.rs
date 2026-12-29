//! Mermaid diagrams as shapes, as `@excalidraw/mermaid-to-excalidraw` makes
//! them. Here, flowcharts, and what is laid out like them: classes, entities
//! and states. Subgraphs are groups in a rectangle with a title, the odder
//! shapes rectangles, and arrows are bound to what they join. `inside.rs` has
//! what is in a class or an entity, `sequence.rs` sequence diagrams.

use crate::binding::focus_and_gap;
use crate::inside::Inside;
use crate::sequence::{Sequence, NOTE};
use crate::text::{self, Font};
use crate::{normalize_link, Editor};
use mermaid::{Body, Direction, Head, Line, Outline, Shape, Sizes};
use rough::Point;
use scene::edit::{new_element, new_text_element, num, random_id, update_points, Style};
use scene::{Kind, Scene};
use serde_json::{json, Map, Value};

/// `DEFAULT_FONT_FAMILY` (Excalifont) and `DEFAULT_FONT_SIZE`.
const FAMILY: f64 = 5.0;
const SIZE: f64 = 20.0;
/// For diagrams with more to read in them.
const SMALL: f64 = 16.0;
/// Mermaid's `wrappingWidth`; half as much again would make a diamond huge.
const WRAP: f64 = 200.0;
const DIAMOND_WRAP: f64 = 140.0;
/// Around the text of a shape, on both sides together.
const PAD: Point = [60.0, 30.0];
/// Between the two circles of a double one.
const RING: f64 = 5.0;
const THICK: f64 = 4.0;
pub const CROSS_GAP: f64 = 6.0;
/// Between shapes when there are subgraphs, whose titles are half as far from
/// the shapes in them. Mermaid's 50 has titles on top of those.
const APART: Point = [50.0, 70.0];
/// Mermaid's for entities: more, for what is at the ends of arrows.
const ENTITIES_APART: Point = [140.0, 80.0];
/// Where states start and end, where they part, and the bars they fork at.
const START: f64 = 16.0;
const END: f64 = 22.0;
const CHOICE: f64 = 36.0;
const BAR: Point = [70.0, 10.0];
/// From the end of an arrow to what is said of it there, along and across.
const NEAR_END: Point = [22.0, 8.0];
/// Room for the circle at the end of an arrow to a name, half on each side.
const CIRCLE: f64 = 24.0;

/// A text as it will be shown.
#[derive(Clone, Debug, Default)]
pub struct Label {
    pub typed: String,
    pub shown: String,
    pub size: [f64; 2],
    font: f64,
}

/// Measures and wraps texts of one size.
pub fn labels(measure: &dyn text::Measure, size: f64) -> impl Fn(&str, f64) -> Label + '_ {
    let font = Font { family: FAMILY, size, line_height: scene::default_line_height(FAMILY) };
    move |s: &str, max: f64| {
        let typed = text::normalize(s);
        let shown = text::wrap(&typed, font, max, measure);
        let (w, h) = text::measure(&shown, font, measure);
        // An empty text would still be a line.
        let extent = if typed.is_empty() { [0.0; 2] } else { [w, h] };
        Label { typed, shown, size: extent, font: size }
    }
}

/// A diagram measured, ready to be laid out and drawn on any thread.
#[derive(Clone, Debug)]
pub enum Diagram {
    Chart(Flowchart),
    Sequence(Sequence),
}

impl Diagram {
    /// Lays it out and draws it, in `stroke` where it names no colour.
    pub fn draw(&self, stroke: &str) -> Vec<Value> {
        match self {
            Diagram::Chart(c) => c.draw(stroke),
            Diagram::Sequence(s) => s.draw(stroke),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Flowchart {
    chart: mermaid::Chart,
    sizes: Sizes,
    nodes: Vec<Label>,
    /// By node, what there is in it under its name.
    inside: Vec<Inside>,
    edges: Vec<Label>,
    ends: Vec<[Label; 2]>,
}

pub use mermaid::{other_kind as other_diagram, Error as DiagramError};

impl Editor {
    /// Reads a Mermaid diagram and measures its texts.
    pub fn diagram(&self, text: &str) -> Result<Diagram, DiagramError> {
        Ok(match mermaid::read(text, &render::color::is_color)? {
            mermaid::Diagram::Chart(c) => Diagram::Chart(self.flowchart_of(c)),
            mermaid::Diagram::Sequence(s) => Diagram::Sequence(Sequence::new(s, self.measure.as_ref())),
        })
    }

    fn flowchart_of(&self, chart: mermaid::Chart) -> Flowchart {
        let label = labels(self.measure.as_ref(), if chart.kind == mermaid::Kind::Flowchart { SIZE } else { SMALL });
        let mut sizes = Sizes::default();
        if chart.kind == mermaid::Kind::Entities {
            sizes.apart = ENTITIES_APART;
        }
        if chart.nodes.iter().any(|n| n.subgraph && n.body != Body::Hidden) {
            sizes.apart = [0, 1].map(|k| sizes.apart[k].max(APART[k]));
        }
        let mut nodes = Vec::new();
        let mut insides = Vec::new();
        for n in &chart.nodes {
            let mut inside = Inside::default();
            let (label, size, outline) = match &n.body {
                Body::Hidden | Body::Part => (Label::default(), [0.0; 2], Outline::Box),
                _ if n.subgraph => {
                    // The title is on one line: that is all the room there is.
                    let l = label(&n.text.replace('\n', " "), f64::INFINITY);
                    let size = [l.size[0] + text::BOUND_TEXT_PADDING * 2.0, l.size[1]];
                    (l, size, Outline::Box)
                }
                Body::Start => (Label::default(), [START; 2], Outline::Ellipse),
                Body::End => (Label::default(), [END; 2], Outline::Ellipse),
                Body::Bar => {
                    // Across the way things go.
                    let way = n.parent.map_or(chart.direction, |p| chart.nodes[p].direction.unwrap_or(chart.direction));
                    let across = matches!(way, Direction::Right | Direction::Left);
                    (Label::default(), if across { [BAR[1], BAR[0]] } else { BAR }, Outline::Box)
                }
                Body::Bare => {
                    let l = label(&n.text, WRAP);
                    let size = l.size.map(|d| d + CIRCLE);
                    (l, size, Outline::Box)
                }
                _ if n.shape == Shape::Diamond && n.text.is_empty() => (Label::default(), [CHOICE; 2], Outline::Diamond),
                body => match Inside::of(body, &n.text, &label) {
                    Some((l, size, parts)) => {
                        inside = parts;
                        (l, size, Outline::Box)
                    }
                    None => {
                        let mut l = label(&n.text, if n.shape == Shape::Diamond { DIAMOND_WRAP } else { WRAP });
                        let ([w, h], outline) = extent(n.shape, l.size);
                        // As it would be wrapped again when the shape is touched.
                        let max = inner_width(n.shape, w);
                        if max > l.size[0] {
                            l = label(&n.text, max);
                        }
                        (l, [w, h], outline)
                    }
                },
            };
            nodes.push(label);
            insides.push(inside);
            sizes.nodes.push(size);
            sizes.outlines.push(outline);
        }
        let edges: Vec<Label> = chart.edges.iter().map(|e| label(&e.text, WRAP)).collect();
        let ends = chart.edges.iter().map(|e| e.ends.each_ref().map(|t| label(t, WRAP))).collect();
        sizes.edges = edges.iter().map(|l| l.size).collect();
        Flowchart { chart, sizes, nodes, inside: insides, edges, ends }
    }
}

/// How large a shape is for a text of this size, and what its outline is.
fn extent(shape: Shape, [w, h]: [f64; 2]) -> ([f64; 2], Outline) {
    let (w, h) = (w.max(SIZE / 2.0).ceil(), h.max(SIZE).ceil());
    match shape {
        Shape::Diamond => {
            let w = text::container_dimension(w, Kind::Diamond);
            ([w, text::container_dimension(h, Kind::Diamond).max(w / 2.0)], Outline::Diamond)
        }
        Shape::Circle | Shape::DoubleCircle => {
            // One more, for the text area is rounded.
            let d = text::container_dimension(w.max(h) + 1.0, Kind::Ellipse) + if shape == Shape::DoubleCircle { RING * 2.0 } else { 0.0 };
            ([d, d], Outline::Ellipse)
        }
        Shape::Ellipse => ([w + 1.0, h + 1.0].map(|d| text::container_dimension(d, Kind::Ellipse)), Outline::Ellipse),
        _ => ([w + PAD[0], h + PAD[1]], Outline::Box),
    }
}

/// `text::max_width` before there is a shape.
fn inner_width(shape: Shape, w: f64) -> f64 {
    let area = match shape {
        Shape::Diamond => rough::jsmath::round(w / 2.0),
        Shape::Circle | Shape::DoubleCircle | Shape::Ellipse => {
            let w = if shape == Shape::DoubleCircle { w - RING * 2.0 } else { w };
            rough::jsmath::round(w / 2.0 * 2f64.sqrt())
        }
        _ => w,
    };
    area - text::BOUND_TEXT_PADDING * 2.0
}

/// A colour a canvas can read, not a CSS variable or `inherit`.
fn color(css: Option<&String>) -> Option<String> {
    css.filter(|c| !c.contains("var(") && !matches!(c.as_str(), "inherit" | "currentColor" | "none")).cloned()
}

/// The text colour that shows on `fill`: `usual`, or near black or white.
pub fn readable(fill: &str, usual: &str) -> String {
    let light = |css: &str| {
        let c = render::color::parse(css);
        (0.299 * c.r + 0.587 * c.g + 0.114 * c.b, c.a)
    };
    let (f, a) = light(fill);
    if a < 0.5 || (f - light(usual).0).abs() > 0.4 {
        return usual.to_owned();
    }
    if f > 0.5 { "#1e1e1e" } else { "#ffffff" }.to_owned()
}

/// Elements being made, with the label each one has.
pub struct Maker<'a> {
    pub stroke: &'a str,
    pub made: Vec<Map<String, Value>>,
}

fn bind(raw: &mut Map<String, Value>, kind: &str, id: &str) {
    let bound = raw.entry("boundElements").or_insert(Value::Null);
    if bound.is_null() {
        *bound = json!([]);
    }
    if let Some(all) = bound.as_array_mut() {
        all.push(json!({ "type": kind, "id": id }));
    }
}

impl Maker<'_> {
    pub fn style(&self) -> Style {
        Style { stroke_color: self.stroke.to_owned(), ..Style::default() }
    }

    /// Puts it in, with its label. Its id.
    pub fn put(&mut self, mut raw: Map<String, Value>, label: &Label, color: &str, [align, valign]: [&str; 2], groups: &[String]) -> String {
        let id = random_id();
        raw.insert("id".into(), json!(id));
        raw.insert("groupIds".into(), json!(groups));
        if label.typed.is_empty() {
            self.made.push(raw);
            return id;
        }
        let text_id = random_id();
        bind(&mut raw, "text", &text_id);
        let [w, h] = label.size;
        let at = Scene::parse(&json!({ "type": "excalidraw", "elements": [raw.clone()] }).to_string()).ok().and_then(|s| {
            let e = s.elements.first()?;
            if e.kind == Kind::Arrow {
                return crate::geometry::arrow_label_center(e).map(|c| (c[0] - w / 2.0, c[1] - h / 2.0));
            }
            Some(text::bound_position(e, align, valign, w, h))
        });
        let (x, y) = at.unwrap_or_default();
        let style = Style { stroke_color: color.to_owned(), ..self.style() };
        let mut t = new_text_element(x, y, &style, FAMILY, label.font, align, valign, Some(&id));
        t.insert("id".into(), json!(text_id));
        t.insert("groupIds".into(), json!(groups));
        t.insert("text".into(), json!(label.shown));
        t.insert("originalText".into(), json!(label.typed));
        t.insert("width".into(), num(w));
        t.insert("height".into(), num(h));
        self.made.push(raw);
        self.made.push(t);
        id
    }

    /// A text of its own, `x` being its left side, middle or right side.
    pub fn text(&mut self, label: &Label, x: f64, y: f64, align: &str, color: &str, groups: &[String]) -> String {
        if label.typed.is_empty() {
            return String::new();
        }
        let [w, h] = label.size;
        let x = match align {
            "center" => x - w / 2.0,
            "right" => x - w,
            _ => x,
        };
        let style = Style { stroke_color: color.to_owned(), ..self.style() };
        let mut t = new_text_element(x, y, &style, FAMILY, label.font, align, "top", None);
        let id = random_id();
        t.insert("id".into(), json!(id));
        t.insert("groupIds".into(), json!(groups));
        t.insert("text".into(), json!(label.shown));
        t.insert("originalText".into(), json!(label.shown));
        t.insert("width".into(), num(w));
        t.insert("height".into(), num(h));
        self.made.push(t);
        id
    }

    /// A line or an arrow through these points, not yet put in.
    pub fn line(kind: &str, points: &[Point], style: &Style) -> Map<String, Value> {
        let from = points[0];
        let mut raw = new_element(kind, from[0], from[1], style);
        let local: Vec<Point> = points.iter().map(|p| [p[0] - from[0], p[1] - from[1]]).collect();
        raw.insert("points".into(), update_points(&local).1);
        for (k, name) in ["width", "height"].into_iter().enumerate() {
            let of = local.iter().map(|p| p[k]);
            raw.insert(name.into(), num(of.clone().fold(f64::MIN, f64::max) - of.fold(f64::MAX, f64::min)));
        }
        raw
    }

    pub fn shape(kind: &str, [x, y, w, h]: [f64; 4], style: &Style) -> Map<String, Value> {
        let mut raw = new_element(kind, x - w / 2.0, y - h / 2.0, style);
        raw.insert("width".into(), num(w));
        raw.insert("height".into(), num(h));
        raw
    }
}

impl Flowchart {
    fn draw(&self, stroke: &str) -> Vec<Value> {
        let plan = self.chart.layout(&self.sizes);
        let nodes = &self.chart.nodes;
        let mut maker = Maker { stroke, made: Vec::new() };
        let groups: Vec<String> = nodes.iter().map(|_| random_id()).collect();
        // The subgraphs around `i`, the nearest first, as `groupIds` go.
        let around = |i: usize| {
            let mut out = Vec::new();
            let mut at = nodes[i].parent;
            while let Some(p) = at {
                out.push(p);
                at = nodes[p].parent;
            }
            out
        };
        let named = |of: &[usize]| of.iter().filter(|g| nodes[**g].body != Body::Hidden).map(|g| groups[*g].clone()).collect::<Vec<_>>();
        // The colour of the nearest of these that has one: what is drawn in
        // them has to show on it.
        let ground = |of: &[usize]| of.iter().find_map(|g| color(nodes[*g].style.fill.as_ref())).unwrap_or_else(|| "transparent".into());
        let mut order: Vec<usize> = (0..nodes.len()).collect();
        // What is around goes under.
        order.sort_by_key(|i| if nodes[*i].subgraph { around(*i).len() } else { usize::MAX });
        let mut ids = vec![String::new(); nodes.len()];
        for i in order {
            let n = &nodes[i];
            if n.body == Body::Hidden {
                continue;
            }
            let place = plan.nodes[i];
            let mut own = around(i);
            let on = ground(&own);
            let stroke = readable(&on, stroke);
            let mut style = maker.style();
            style.stroke_color.clone_from(&stroke);
            style.round = matches!(n.shape, Shape::Round | Shape::Stadium);
            match n.body {
                Body::Note => {
                    style.background_color = NOTE.into();
                    style.stroke_color = readable(NOTE, &stroke);
                    style.stroke_width = 1.0;
                }
                Body::Start | Body::Bar => style.background_color.clone_from(&stroke),
                Body::Part => style.stroke_style = "dashed".into(),
                _ => {}
            }
            if let Some(c) = color(n.style.stroke.as_ref()) {
                style.stroke_color = c;
            }
            if let Some(c) = color(n.style.fill.as_ref()) {
                style.background_color = c;
            }
            if let Some(w) = n.style.stroke_width {
                style.stroke_width = w.clamp(1.0, 20.0);
            }
            if n.style.dashed {
                style.stroke_style = "dashed".into();
            }
            let text = color(n.style.color.as_ref()).unwrap_or_else(|| readable(&style.background_color, &stroke));
            if n.subgraph {
                own.insert(0, i);
            }
            let mut own = named(&own);
            let kind = match n.shape {
                _ if matches!(n.body, Body::Start | Body::End) => "ellipse",
                Shape::Diamond => "diamond",
                Shape::Circle | Shape::DoubleCircle | Shape::Ellipse => "ellipse",
                _ => "rectangle",
            };
            let mut raw = Maker::shape(kind, place, &style);
            if let Some(link) = &n.link {
                let link = normalize_link(link);
                if !link.is_empty() {
                    raw.insert("link".into(), json!(link));
                }
            }
            // A title goes to a side if an arrow comes in through it.
            let [w, h] = self.nodes[i].size;
            let crossed = |align: &str| {
                let room = (place[2] - w) / 2.0 - text::BOUND_TEXT_PADDING;
                let (x, y) = (place[0] + if align == "left" { -room } else if align == "right" { room } else { 0.0 }, place[1] - place[3] / 2.0);
                let title = [x - w / 2.0, y, x + w / 2.0, y + h + text::BOUND_TEXT_PADDING];
                plan.edges.iter().zip(&self.chart.edges).any(|(r, e)| e.line != Line::Invisible && crosses(&r.points, title))
            };
            let align = match n.subgraph {
                true if !crossed("center") => ["center", "top"],
                true if crossed("left") && !crossed("right") => ["right", "top"],
                true => ["left", "top"],
                false if !self.inside[i].is_empty() => ["center", "top"],
                false => ["center", "middle"],
            };
            if n.body == Body::Bare {
                ids[i] = maker.text(&self.nodes[i], place[0], place[1] - h / 2.0, "center", &text, &own);
                continue;
            }
            if !self.inside[i].is_empty() {
                own.insert(0, random_id());
                ids[i] = maker.put(raw, &self.nodes[i], &text, align, &own);
                self.inside[i].draw(&mut maker, place, &style, &text, &own);
                continue;
            }
            if n.body == Body::End {
                own.insert(0, random_id());
                ids[i] = maker.put(raw, &Label::default(), &text, align, &own);
                let filled = Style { background_color: style.stroke_color.clone(), ..style.clone() };
                maker.put(Maker::shape(kind, [place[0], place[1], END / 2.0, END / 2.0], &filled), &Label::default(), &text, align, &own);
                continue;
            }
            if n.shape == Shape::DoubleCircle {
                own.insert(0, random_id());
                ids[i] = maker.put(raw, &Label::default(), &text, align, &own);
                let [x, y, w, h] = place;
                let inner = Maker::shape(kind, [x, y, w - RING * 2.0, h - RING * 2.0], &style);
                maker.put(inner, &self.nodes[i], &text, align, &own);
            } else {
                ids[i] = maker.put(raw, &self.nodes[i], &text, align, &own);
            }
        }
        for (i, e) in self.chart.edges.iter().enumerate() {
            let route = &plan.edges[i];
            if e.line == Line::Invisible || route.points.len() < 2 {
                continue;
            }
            let mut points = tidy(&route.points, route.label);
            // A bar on an outline could not be told from it.
            let last = points.len() - 1;
            for (head, end, next) in [(e.start, 0, 1), (e.end, last, last - 1)] {
                let l = (points[end][0] - points[next][0]).hypot(points[end][1] - points[next][1]);
                if head == Head::Cross && l > CROSS_GAP * 2.0 {
                    points[end] = between(points[end], points[next], CROSS_GAP / l);
                }
            }
            let head = |h: Head| match h {
                Head::Arrow => Some("arrow".to_owned()),
                Head::Circle if self.chart.kind == mermaid::Kind::Class => Some("circle_outline".to_owned()),
                Head::Circle => Some("circle".to_owned()),
                Head::Cross => Some("bar".to_owned()),
                Head::Triangle => Some("triangle".to_owned()),
                Head::TriangleOutline => Some("triangle_outline".to_owned()),
                Head::Diamond => Some("diamond".to_owned()),
                Head::DiamondOutline => Some("diamond_outline".to_owned()),
                Head::One => Some("cardinality_exactly_one".to_owned()),
                Head::OneOrMany => Some("cardinality_one_or_many".to_owned()),
                Head::ZeroOrOne => Some("cardinality_zero_or_one".to_owned()),
                Head::ZeroOrMany => Some("cardinality_zero_or_many".to_owned()),
                Head::None => None,
            };
            // It goes along with the subgraphs that hold both its ends.
            let other = around(e.to);
            let shared: Vec<usize> = around(e.from).into_iter().filter(|g| other.contains(g)).collect();
            let stroke = readable(&ground(&shared), stroke);
            let mut style = maker.style();
            style.stroke_color.clone_from(&stroke);
            (style.start_arrowhead, style.end_arrowhead) = (head(e.start), head(e.end));
            match e.line {
                Line::Thick => style.stroke_width = THICK,
                Line::Dotted => style.stroke_style = "dashed".into(),
                _ => {}
            }
            let mut raw = Maker::line("arrow", &points, &style);
            for (key, start, v) in [("startBinding", true, e.from), ("endBinding", false, e.to)] {
                let Some(target) = maker.made.iter().find(|m| m["id"] == json!(ids[v])) else { continue };
                let both = Scene::parse(&json!({ "type": "excalidraw", "elements": [raw.clone(), target.clone()] }).to_string());
                let Some((focus, gap)) = both.ok().and_then(|s| focus_and_gap(s.elements.first()?, start, s.elements.get(1)?)) else { continue };
                raw.insert(key.into(), json!({ "elementId": ids[v], "focus": num(focus), "gap": num(gap) }));
            }
            let id = maker.put(raw, &self.edges[i], &stroke, ["center", "middle"], &named(&shared));
            for (l, at, next) in [(&self.ends[i][0], points[0], points[1]), (&self.ends[i][1], points[last], points[last - 1])] {
                // At the right of it, or under.
                let d = [next[0] - at[0], next[1] - at[1]];
                let long = d[0].hypot(d[1]).max(1.0);
                let along = [d[0] / long, d[1] / long];
                let mut side = [-along[1], along[0]];
                if side[0] + side[1] < 0.0 {
                    side = [-side[0], -side[1]];
                }
                let away = NEAR_END[1] + (side[0] * l.size[0] / 2.0).abs() + (side[1] * l.size[1] / 2.0).abs();
                let middle = [0, 1].map(|k| at[k] + along[k] * NEAR_END[0] + side[k] * away);
                maker.text(l, middle[0], middle[1] - l.size[1] / 2.0, "center", &stroke, &named(&shared));
            }
            let mut ends = vec![e.from, e.to];
            ends.dedup();
            for v in ends {
                if let Some(target) = maker.made.iter_mut().find(|m| m["id"] == json!(ids[v])) {
                    bind(target, "arrow", &id);
                }
            }
        }
        maker.made.into_iter().map(Value::Object).collect()
    }
}

fn between(a: Point, b: Point, t: f64) -> Point {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// How far along `a`–`b` (0 to 1) it comes nearest `p`, and how near.
fn nearest(a: Point, b: Point, p: Point) -> (f64, f64) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0] * d[0] + d[1] * d[1];
    let t = if l > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 };
    let q = between(a, b, t);
    (t, (q[0] - p[0]).hypot(q[1] - p[1]))
}

/// Whether a route comes through this box.
fn crosses(points: &[Point], [x1, y1, x2, y2]: [f64; 4]) -> bool {
    points.windows(2).any(|p| {
        let (mut from, mut to) = (0.0f64, 1.0f64);
        for (k, low, high) in [(0, x1, x2), (1, y1, y2)] {
            let (a, d) = (p[0][k], p[1][k] - p[0][k]);
            if d == 0.0 {
                if a <= low || a >= high {
                    return false;
                }
                continue;
            }
            let (s, t) = ((low - a) / d, (high - a) / d);
            from = from.max(s.min(t));
            to = to.min(s.max(t));
        }
        to - from > 1e-6
    })
}

/// The points of a route without those that do nothing: on a straight line,
/// or on the last one. An arrow's label is drawn at its middle point, so
/// there are as many on each side of where it goes.
fn tidy(route: &[Point], label: Option<Point>) -> Vec<Point> {
    let mut points = route.to_vec();
    points.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.5);
    if points.len() < 2 {
        points = vec![route[0], route[route.len() - 1]];
    }
    let mut keep = None;
    if let Some(at) = label {
        // Where on the route it is; the route may have been cut short of it.
        let near = (0..points.len() - 1).map(|i| (i, nearest(points[i], points[i + 1], at))).min_by(|a, b| a.1 .1.total_cmp(&b.1 .1));
        if let Some((i, (t, _))) = near {
            let on = between(points[i], points[i + 1], t.clamp(0.1, 0.9));
            let k = if t < 1e-3 && i > 0 {
                i
            } else if t > 1.0 - 1e-3 && i + 2 < points.len() {
                i + 1
            } else {
                points.insert(i + 1, on);
                i + 1
            };
            keep = Some(points[k]);
        }
    }
    let mut out: Vec<Point> = vec![points[0]];
    for i in 1..points.len() - 1 {
        let p = points[i];
        if keep == Some(p) || nearest(out[out.len() - 1], points[i + 1], p).1 > 0.5 {
            out.push(p);
        }
    }
    out.push(points[points.len() - 1]);
    let mut out = steadied(&out);
    let Some(mut k) = keep.and_then(|p| out.iter().position(|q| *q == p)) else { return out };
    while 2 * k + 1 != out.len() {
        let before = 2 * k + 1 < out.len();
        // One more in the longest part of the side with fewer.
        let side = if before { 0..k } else { k..out.len() - 1 };
        let long = |i: &usize| (out[*i][0] - out[i + 1][0]).hypot(out[*i][1] - out[i + 1][1]);
        let Some(i) = side.max_by(|a, b| long(a).total_cmp(&long(b))) else { break };
        out.insert(i + 1, between(out[i], out[i + 1], 0.5));
        k += usize::from(before);
    }
    out
}

/// The curve through the points leaves each in the direction from the one
/// before to the one after, the further the longer those parts are: after a
/// long part, it would swing wide of a short one. One more point on the long
/// one, near the corner, keeps it in.
fn steadied(points: &[Point]) -> Vec<Point> {
    let long = |i: usize| (points[i][0] - points[i + 1][0]).hypot(points[i][1] - points[i + 1][1]);
    // How far from a corner the point on a part `l` long goes.
    let near = |l: f64, other: f64| (l > other * 2.0).then(|| (l / 4.0).clamp(other, other * 4.0) / l);
    let last = points.len() - 1;
    let mut out = vec![points[0]];
    for i in 0..last {
        let l = long(i);
        let start = if i > 0 { near(l, long(i - 1)) } else { None };
        let end = if i + 1 < last { near(l, long(i + 1)) } else { None };
        let (a, b) = (points[i], points[i + 1]);
        out.extend(start.map(|t| between(a, b, t)));
        out.extend(end.map(|t| between(b, a, t)));
        out.push(b);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor() -> Editor {
        Editor::new(Scene::parse(r#"{"type":"excalidraw","elements":[]}"#).unwrap())
    }

    fn made(text: &str) -> Vec<Value> {
        editor().diagram(text).unwrap().draw("#123456")
    }

    fn holding<'a>(made: &'a [Value], text: &str) -> &'a Value {
        let t = made.iter().find(|e| e["originalText"] == text).unwrap_or_else(|| panic!("no {text}"));
        made.iter().find(|e| e["id"] == t["containerId"]).unwrap()
    }

    fn arrows(made: &[Value]) -> Vec<&Value> {
        made.iter().filter(|e| e["type"] == "arrow").collect()
    }

    #[test]
    fn shapes_and_arrows() {
        let made = made("graph TD\n A[Box] -->|yes| B(Round)\n A ==> C{Which?}\n C -.- D((O))\n C --x E(((Stop)))\n A ~~~ E\n click B \"https://example.com\"");
        let kind = |t: &str| holding(&made, t)["type"].as_str().unwrap().to_owned();
        assert_eq!(["Box", "Round", "Which?", "O", "Stop", "yes"].map(kind), ["rectangle", "rectangle", "diamond", "ellipse", "ellipse", "arrow"]);
        assert!(holding(&made, "Box")["roundness"].is_null() && !holding(&made, "Round")["roundness"].is_null());
        assert_eq!(holding(&made, "Round")["link"], "https://example.com");
        assert_eq!(made.iter().filter(|e| e["type"] == "ellipse").count(), 3, "a double circle is two");
        let a = arrows(&made);
        assert_eq!(a.len(), 4, "the invisible one is not drawn");
        let looks: Vec<_> = a.iter().map(|a| (a["strokeWidth"].as_f64().unwrap(), a["strokeStyle"].as_str().unwrap(), a["endArrowhead"].as_str())).collect();
        assert_eq!(looks, [(2.0, "solid", Some("arrow")), (4.0, "solid", Some("arrow")), (2.0, "dashed", None), (2.0, "solid", Some("bar"))]);
        // Bound at both ends, and known to what they join.
        for a in a {
            for end in ["startBinding", "endBinding"] {
                let to = made.iter().find(|e| e["id"] == a[end]["elementId"]).unwrap();
                assert!(to["boundElements"].as_array().unwrap().iter().any(|b| b["id"] == a["id"]));
            }
        }
        assert!(made.iter().all(|e| e["strokeColor"] == "#123456"));
    }

    #[test]
    fn a_label_is_where_there_is_room_for_it() {
        let ed = editor();
        for text in ["graph TD\n A -->|one| B\n A -->|two| B\n A -->|three| C\n B --> C", "graph LR\n A -->|one| B\n B -->|back| A\n B -->|again| B"] {
            let Diagram::Chart(d) = ed.diagram(text).unwrap() else { panic!() };
            let plan = d.chart.layout(&d.sizes);
            let made = d.draw("#000");
            for (e, r) in d.chart.edges.iter().zip(&plan.edges).filter(|(e, _)| !e.text.is_empty()) {
                let t = made.iter().find(|m| m["originalText"] == e.text.as_str()).unwrap();
                let c = ["x", "y"].map(|k| t[k].as_f64().unwrap());
                let c = [c[0] + t["width"].as_f64().unwrap() / 2.0, c[1] + t["height"].as_f64().unwrap() / 2.0];
                let at = r.label.unwrap();
                assert!((c[0] - at[0]).hypot(c[1] - at[1]) < 1.0, "{} at {c:?}, not {at:?}", e.text);
            }
        }
    }

    #[test]
    fn subgraphs_are_groups() {
        let made = made("graph TD\n subgraph one [First]\n subgraph two\n a --> b\n end\n c --> a\n end\n b --> d");
        let groups = |t: &str| holding(&made, t)["groupIds"].as_array().unwrap().clone();
        assert_eq!(["First", "two", "a", "c", "d"].map(|t| groups(t).len()), [1, 2, 2, 1, 0]);
        assert_eq!((groups("a"), groups("a")[1].clone()), (groups("two"), groups("First")[0].clone()));
        assert_eq!(arrows(&made).iter().map(|a| a["groupIds"].as_array().unwrap().len()).collect::<Vec<_>>(), [2, 1, 0]);
        let title = |made: &[Value], t: &str| made.iter().find(|e| e["originalText"] == t).map(|e| (e["textAlign"].clone(), e["verticalAlign"].clone())).unwrap();
        assert_eq!(title(&made, "First"), (json!("center"), json!("top")));
        // The outer one is under the inner.
        let place = |t: &str| made.iter().position(|e| e["id"] == holding(&made, t)["id"]).unwrap();
        assert!(place("First") < place("two") && place("two") < place("a"));
        // Out of an arrow's way.
        let made = super::tests::made("graph TD\n subgraph First\n a\n end\n d --> a");
        assert_eq!(title(&made, "First"), (json!("left"), json!("top")));
    }

    #[test]
    fn styles_and_a_text_that_can_be_read() {
        let made = made("graph TD\n A:::hot --> B --> C\n classDef hot fill:#f9f,stroke:#333,stroke-width:4px,color:#00f\n style B fill:#223,stroke-dasharray: 5 5\n style C fill:var(--x)");
        let (a, b, c) = (holding(&made, "A"), holding(&made, "B"), holding(&made, "C"));
        assert_eq!((&a["backgroundColor"], &a["strokeColor"], &a["strokeWidth"]), (&json!("#f9f"), &json!("#333"), &json!(4)));
        assert_eq!((&b["strokeStyle"], &c["backgroundColor"]), (&json!("dashed"), &json!("transparent")));
        let text = |t: &str| made.iter().find(|e| e["originalText"] == t).unwrap()["strokeColor"].clone();
        assert_eq!((text("A"), text("B"), text("C")), (json!("#00f"), json!("#ffffff"), json!("#123456")));
    }

    #[test]
    fn what_is_on_a_filled_subgraph_shows() {
        let ed = editor();
        let made = ed.diagram("graph TD\n subgraph s\n a -->|x| b\n end\n b --> c\n style s fill:#eee").unwrap().draw("#dcd7ba");
        let color = |t: &str| holding(&made, t)["strokeColor"].as_str().unwrap().to_owned();
        assert_eq!(["a", "x", "c", "s"].map(color), ["#1e1e1e", "#1e1e1e", "#dcd7ba", "#dcd7ba"]);
    }

    #[test]
    fn a_curve_has_a_point_near_a_sharp_corner() {
        assert_eq!(tidy(&[[0.0, 0.0], [0.0, 10.0], [0.0, 20.0], [200.0, 20.0]], None), [[0.0, 0.0], [0.0, 20.0], [50.0, 20.0], [200.0, 20.0]]);
        // As many points on each side of the label.
        let p = tidy(&[[0.0, 0.0], [0.0, 50.0], [60.0, 100.0], [60.0, 150.0], [60.0, 200.0]], Some([0.0, 50.0]));
        assert_eq!((p.len() % 2, p[p.len() / 2]), (1, [0.0, 50.0]));
    }

    #[test]
    fn it_goes_in_as_one_step_and_stays_as_it_was_made() {
        let mut ed = editor();
        let made = ed.diagram("graph LR\n A[a longer label that is wrapped into lines] -->|yes| B{Is it all right?}\n B --> C((round))").unwrap().draw("#000");
        assert!(ed.insert_chart(&made, [500.0, 300.0]));
        assert_eq!(ed.scene.visible().count(), made.len());
        // Its texts fit: laid out again, they do not change.
        let of = |ed: &Editor| -> Vec<(String, f64, f64)> { ed.scene.visible().map(|e| (e.text.as_ref().map(|t| t.text.clone()).unwrap_or_default(), e.width, e.height)).collect() };
        let was = of(&ed);
        let ids: Vec<String> = ed.scene.visible().filter(|e| e.text.is_none() && e.linear.is_none()).map(|e| e.id.clone()).collect();
        for id in ids {
            ed.sync_label(&id, true);
        }
        assert_eq!(of(&ed), was);
        ed.undo();
        assert_eq!(ed.scene.visible().count(), 0);
    }
}
