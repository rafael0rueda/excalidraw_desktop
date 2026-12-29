//! Mermaid sequence diagrams as shapes: whoever takes part above and below,
//! with a line between, and an arrow for each message with its text on it.

use crate::diagram::{labels, readable, Label, Maker, CROSS_GAP};
use crate::text::{Measure, BOUND_TEXT_PADDING};
use mermaid::sequence::{ActorPlace, Bounds, Event, Message, Place, SequencePlan, LABEL, LOOP, LOOP_DOWN, PERSON};
use mermaid::Head;
use rough::Point;
use scene::edit::{random_id, Style};
use serde_json::Value;
use std::collections::HashMap;

/// As in `elementSkeleton.js`.
const SIZE: f64 = 16.0;
const NUMBER_SIZE: f64 = 14.0;
/// Frames are of this colour, and what is on them on that one.
const FRAME: &str = "#adb5bd";
const PLATE: &str = "#e9ecef";
pub const NOTE: &str = "#fff3bf";
/// How much of an arrow's length its label may take: more is wrapped when
/// the arrow is changed.
const LABEL_FRACTION: f64 = 0.7;
/// Lines down, where some of them are over colours: it shows on any.
const LIFE: &str = "#868e96";
/// From the top of a person's head to the name.
const NAME: f64 = 62.0;
const DOT: f64 = 10.0;

#[derive(Clone, Debug)]
pub struct Sequence {
    plan: SequencePlan,
    of: mermaid::sequence::Sequence,
    actors: Vec<Label>,
    groups: Vec<Label>,
    /// By event: a message's or note's text, or a frame's.
    events: Vec<Label>,
    /// By event: a message's number, or what kind a frame is.
    marks: Vec<Label>,
}

impl Sequence {
    pub fn new(of: mermaid::sequence::Sequence, measure: &dyn Measure) -> Self {
        let label = labels(measure, SIZE);
        let small = labels(measure, NUMBER_SIZE);
        let plan = of.layout(&|t, max| label(t, max).size, LABEL_FRACTION);
        let free = f64::INFINITY;
        let actors = of.actors.iter().zip(&plan.actors).map(|(a, p)| label(&a.text, if a.wrap { p.w - 2.0 * BOUND_TEXT_PADDING } else { free })).collect();
        let groups = of.groups.iter().map(|g| label(&g.text, free)).collect();
        let mut events: Vec<Label> = Vec::new();
        let mut marks: Vec<Label> = Vec::new();
        for (e, p) in of.events.iter().zip(&plan.events) {
            let (text, mark) = match (e, p) {
                (Event::Message(m), Place::Message { number, wrap, .. }) => (label(&m.text, *wrap), small(&number.map(|n| n.to_string()).unwrap_or_default(), free)),
                (Event::Note { text, .. }, Place::Note(b)) => (label(text, b[2] - b[0] - 2.0 * BOUND_TEXT_PADDING), Label::default()),
                (Event::Open { kind, .. }, _) => (Label::default(), label(if *kind == "rect" { "" } else { kind }, free)),
                _ => Default::default(),
            };
            events.push(text);
            marks.push(mark);
        }
        // What a frame says is known with the frame, at its end.
        for p in &plan.events {
            let Place::Frame { open, sections, wrap, .. } = p else { continue };
            for k in std::iter::once(open).chain(sections.iter().map(|s| &s.0)) {
                if let Event::Open { kind: _, text } | Event::Section(text) = &of.events[*k] {
                    if marks[*open].typed.is_empty() || text.is_empty() {
                        continue;
                    }
                    events[*k] = label(&format!("[{text}]"), *wrap);
                }
            }
        }
        Self { plan, of, actors, groups, events, marks }
    }

    /// How much above where Mermaid has it an arrow goes, for its text to be
    /// on it and not over it.
    fn lift(&self, event: usize) -> f64 {
        self.events[event].size[1] / 2.0
    }

    pub fn draw(&self, stroke: &str) -> Vec<Value> {
        let mut maker = Maker { stroke, made: Vec::new() };
        // Colours behind, for what is on them to show.
        let mut behind: Vec<(Bounds, String)> = Vec::new();
        let named: Vec<String> = self.of.groups.iter().map(|_| random_id()).collect();
        for (i, (g, place)) in self.of.groups.iter().zip(&self.plan.groups).enumerate() {
            let Some(b) = place else { continue };
            let fill = g.fill.clone().unwrap_or_else(|| "transparent".into());
            let style = Style { stroke_color: stroke.to_owned(), background_color: fill.clone(), ..sharp() };
            maker.put(Maker::shape("rectangle", middle(*b), &style), &self.groups[i], &readable(&fill, stroke), ["center", "top"], &named[i..=i]);
            behind.push((*b, fill));
        }
        let mut colored: Vec<(Bounds, &String)> = Vec::new();
        for p in &self.plan.events {
            if let Place::Frame { bounds, open, .. } = p {
                if let Event::Open { kind: "rect", text } = &self.of.events[*open] {
                    colored.push((*bounds, text));
                }
            }
        }
        // Those within others end first, and go over them.
        for (b, fill) in colored.into_iter().rev() {
            let fill = if render::color::is_color(fill) { fill.clone() } else { "#80808033".into() };
            let style = Style { background_color: fill.clone(), stroke_color: "transparent".into(), ..sharp() };
            maker.put(Maker::shape("rectangle", middle(b), &style), &Label::default(), stroke, ["center", "middle"], &[]);
            behind.push((b, fill));
        }
        let on = |p: Point| {
            let fill = behind.iter().rev().find(|(b, _)| p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3]);
            fill.map_or_else(|| stroke.to_owned(), |(_, f)| readable(f, stroke))
        };
        // What is at a message's height goes up with it.
        let key = |y: f64| (y * 8.0).round() as i64;
        let mut lifts: HashMap<i64, f64> = HashMap::new();
        for (k, p) in self.plan.events.iter().enumerate() {
            if let Place::Message { y, .. } = p {
                lifts.insert(key(*y), self.lift(k));
            }
        }
        let lift = |y: f64| lifts.get(&key(y)).copied().unwrap_or(0.0);
        let places: Vec<ActorPlace> = self
            .plan
            .actors
            .iter()
            .zip(&self.of.actors)
            .map(|(p, a)| ActorPlace {
                top: p.top - if a.created.is_some() { lift(p.top + p.h / 2.0) } else { 0.0 },
                bottom: p.bottom - if a.destroyed.is_some() { lift(p.bottom + p.h / 2.0) } else { 0.0 },
                ..p.clone()
            })
            .collect();
        for (i, (a, p)) in self.of.actors.iter().zip(&places).enumerate() {
            let x = p.x + p.w / 2.0;
            let from = if a.person { p.top + NAME + self.actors[i].size[1] + 3.0 } else { p.top + p.h };
            let to = if a.person { p.bottom - 5.0 } else { p.bottom };
            let groups: Vec<String> = a.group.map(|g| named[g].clone()).into_iter().collect();
            let color = on([x, p.top]);
            if to > from {
                let line = if behind.is_empty() { color.clone() } else { LIFE.into() };
                let style = Style { stroke_color: line, stroke_width: 1.0, ..sharp() };
                maker.put(Maker::line("line", &[[x, from], [x, to]], &style), &Label::default(), &color, ["center", "middle"], &groups);
            }
            for y in [p.top, p.bottom] {
                if a.person {
                    person(&mut maker, [x, y], &self.actors[i], &color, &groups);
                } else {
                    let style = Style { stroke_color: color.clone(), round: true, ..Style::default() };
                    maker.put(Maker::shape("rectangle", [x, y + p.h / 2.0, p.w, p.h], &style), &self.actors[i], &color, ["center", "middle"], &groups);
                }
            }
        }
        for p in &self.plan.events {
            let Place::Bar([x1, y1, x2, y2]) = *p else { continue };
            let up = lift(y2);
            // Starting on a line, or as little above where it ends as it can.
            let top = [y1, y1 - 2.0].into_iter().find(|y| lift(*y) > 0.0).map_or(y1 - if y2 - y1 < 19.0 { lift(y1 + 6.0) } else { 0.0 }, |y| y1 - lift(y));
            let style = Style { stroke_color: on([x1, y1]), background_color: PLATE.into(), ..sharp() };
            maker.put(Maker::shape("rectangle", middle([x1, top, x2, (y2 - up).max(top + 8.0)]), &style), &Label::default(), stroke, ["center", "middle"], &[]);
        }
        for (k, p) in self.plan.events.iter().enumerate() {
            match (p, &self.of.events[k]) {
                (Place::Note(b), _) => {
                    let color = readable(NOTE, stroke);
                    let style = Style { stroke_color: color.clone(), background_color: NOTE.into(), stroke_width: 1.0, ..sharp() };
                    maker.put(Maker::shape("rectangle", middle(*b), &style), &self.events[k], &color, ["center", "middle"], &[]);
                }
                (Place::Frame { bounds, open, sections, .. }, _) if !self.marks[*open].typed.is_empty() => self.frame(&mut maker, *bounds, *open, sections, &on),
                (Place::Message { from, to, y, .. }, Event::Message(m)) => self.message(&mut maker, k, m, [*from, *to, *y], &places, &on),
                _ => {}
            }
        }
        maker.made.into_iter().map(Value::Object).collect()
    }

    fn message(&self, maker: &mut Maker, k: usize, m: &Message, [from, to, y]: [f64; 3], places: &[ActorPlace], on: &dyn Fn(Point) -> String) {
        let label = &self.events[k];
        let y = y - self.lift(k);
        let color = on([(from + to) / 2.0, y]);
        let mut style = Style { stroke_color: color.clone(), ..sharp() };
        if m.dotted {
            style.stroke_style = "dotted".into();
        }
        let head = |h: Head| match h {
            Head::None => None,
            Head::Cross => Some("bar".to_owned()),
            _ => Some("arrow".to_owned()),
        };
        (style.start_arrowhead, style.end_arrowhead) = (head(m.start), head(m.end));
        let points = if m.from == m.to {
            // Around its text, at the right.
            let far = from + if label.typed.is_empty() { 40.0 } else { label.size[0] / 2.0 + LOOP };
            let h = LOOP_DOWN;
            vec![[from, y], [from + (far - from) * 0.8, y], [far, y + h / 2.0], [from + (far - from) * 0.8, y + h], [from, y + h]]
        } else {
            // A bar at the line could not be told from it.
            let to = if m.end == Head::Cross { to - (to - from).signum() * CROSS_GAP } else { to };
            vec![[from, y], [to, y]]
        };
        maker.put(Maker::line("arrow", &points, &style), label, &color, ["center", "middle"], &[]);
        for (at, _) in [(m.from, m.dots[0]), (m.to, m.dots[1])].into_iter().filter(|d| d.1) {
            let style = Style { stroke_color: color.clone(), background_color: color.clone(), ..sharp() };
            maker.put(Maker::shape("ellipse", [places[at].x + places[at].w / 2.0, y, DOT, DOT], &style), &Label::default(), &color, ["center", "middle"], &[]);
        }
        let number = &self.marks[k];
        if !number.typed.is_empty() {
            let text = readable(PLATE, &color);
            let style = Style { stroke_color: text.clone(), background_color: PLATE.into(), stroke_width: 1.0, round: true, ..Style::default() };
            let [w, h] = number.size.map(|d| d.ceil() + 2.0 * BOUND_TEXT_PADDING);
            maker.put(Maker::shape("rectangle", [from, y, w.max(h), h], &style), number, &text, ["center", "middle"], &[]);
        }
    }

    /// `loop`, `alt` and the like: a dotted box with its parts and what they
    /// are.
    fn frame(&self, maker: &mut Maker, b: Bounds, open: usize, sections: &[(usize, f64)], on: &dyn Fn(Point) -> String) {
        let group = [random_id()];
        let style = Style { stroke_color: FRAME.into(), stroke_style: "dotted".into(), ..sharp() };
        maker.put(Maker::shape("rectangle", middle(b), &style), &Label::default(), FRAME, ["center", "middle"], &group);
        for (k, y) in sections {
            maker.put(Maker::line("line", &[[b[0], *y], [b[2], *y]], &style), &Label::default(), FRAME, ["center", "middle"], &group);
            let color = on([b[0], *y]);
            maker.text(&self.events[*k], (b[0] + b[2]) / 2.0, y + BOUND_TEXT_PADDING, "center", &color, &group);
        }
        let kind = &self.marks[open];
        let w = LABEL[0].max(kind.size[0].ceil() + 2.0 * BOUND_TEXT_PADDING);
        let color = on([b[0], b[1]]);
        maker.text(&self.events[open], (b[0] + w + b[2]) / 2.0, b[1] + BOUND_TEXT_PADDING, "center", &color, &group);
        let h = LABEL[1].max(kind.size[1].ceil() + 4.0);
        let style = Style { stroke_color: FRAME.into(), background_color: PLATE.into(), ..sharp() };
        maker.put(Maker::shape("rectangle", middle([b[0], b[1], b[0] + w, b[1] + h]), &style), kind, &readable(PLATE, maker.stroke), ["center", "middle"], &group);
    }
}

fn sharp() -> Style {
    Style { round: false, ..Style::default() }
}

/// `x`, `y`, width and height, from the middle, as shapes are made.
pub fn middle([x1, y1, x2, y2]: Bounds) -> [f64; 4] {
    [(x1 + x2) / 2.0, (y1 + y2) / 2.0, x2 - x1, y2 - y1]
}

/// A stick figure, its name under it: `drawActorTypeActor`.
fn person(maker: &mut Maker, [x, y]: Point, name: &Label, color: &str, around: &[String]) {
    let mut groups = vec![random_id()];
    groups.extend_from_slice(around);
    let style = Style { stroke_color: color.to_owned(), ..sharp() };
    let arm = PERSON / 2.0;
    maker.put(Maker::shape("ellipse", [x, y + 10.0, 30.0, 30.0], &style), &Label::default(), color, ["center", "middle"], &groups);
    for line in [&[[x, y + 25.0], [x, y + 45.0]][..], &[[x - arm, y + 33.0], [x + arm, y + 33.0]], &[[x - arm, y + 60.0], [x, y + 45.0], [x + arm, y + 60.0]]] {
        maker.put(Maker::line("line", line, &style), &Label::default(), color, ["center", "middle"], &groups);
    }
    maker.text(name, x, y + NAME, "center", color, &groups);
}

#[cfg(test)]
mod tests {
    use crate::Editor;
    use scene::Scene;
    use serde_json::{json, Value};

    fn made(text: &str) -> Vec<Value> {
        Editor::new(Scene::parse(r#"{"type":"excalidraw","elements":[]}"#).unwrap()).diagram(text).unwrap().draw("#dcd7ba")
    }

    fn of<'a>(made: &'a [Value], kind: &str) -> Vec<&'a Value> {
        made.iter().filter(|e| e["type"] == kind).collect()
    }

    fn holding<'a>(made: &'a [Value], text: &str) -> &'a Value {
        let t = made.iter().find(|e| e["originalText"] == text).unwrap_or_else(|| panic!("no {text}"));
        made.iter().find(|e| e["id"] == t["containerId"]).unwrap()
    }

    #[test]
    fn messages_between_two() {
        let made = made("sequenceDiagram\n participant A as Alice\n actor B as Bob\n A->>B: Hello\n B-->A: open\n B-xB: lost");
        assert_eq!(made.iter().filter(|e| e["originalText"] == "Alice").count(), 2, "above and below");
        // One head above and one below.
        assert_eq!(of(&made, "ellipse").len(), 2);
        let looks: Vec<_> = of(&made, "arrow").iter().map(|a| (a["strokeStyle"].as_str().unwrap().to_owned(), a["endArrowhead"].as_str().map(str::to_owned), a["points"].as_array().unwrap().len())).collect();
        assert_eq!(looks, [("solid".into(), Some("arrow".into()), 2), ("dotted".into(), None, 2), ("solid".into(), Some("bar".into()), 5)]);
        // The text is on the arrow.
        let (a, t) = (holding(&made, "Hello"), made.iter().find(|e| e["originalText"] == "Hello").unwrap());
        assert!((t["y"].as_f64().unwrap() + t["height"].as_f64().unwrap() / 2.0 - a["y"].as_f64().unwrap()).abs() < 1.0);
        assert!(made.iter().all(|e| e["strokeColor"] == "#dcd7ba"));
    }

    #[test]
    fn frames_notes_and_colours() {
        let made = made("sequenceDiagram\n autonumber\n rect rgb(200, 220, 255)\n A->>+B: on blue\n B-->>-A: back\n end\n alt yes\n A->>B: one\n else no\n Note over A,B: a note\n end");
        assert_eq!(holding(&made, "alt")["strokeColor"], "#adb5bd");
        for title in ["[yes]", "[no]"] {
            assert!(made.iter().any(|e| e["originalText"] == title && e["containerId"].is_null()), "{title}");
        }
        // Light on dark but for what is on a light colour.
        let color = |t: &str| made.iter().find(|e| e["originalText"] == t).unwrap()["strokeColor"].as_str().unwrap().to_owned();
        assert_eq!(["on blue", "one", "a note", "1", "3"].map(color), ["#1e1e1e", "#dcd7ba", "#1e1e1e", "#1e1e1e", "#1e1e1e"]);
        // The bar goes from the arrow that starts it to the one that ends it.
        let bar = made.iter().find(|e| e["type"] == "rectangle" && e["width"] == json!(10)).unwrap();
        let at = |t: &str| holding(&made, t)["y"].as_f64().unwrap();
        let (top, h) = (bar["y"].as_f64().unwrap(), bar["height"].as_f64().unwrap());
        assert!((top - at("on blue")).abs() < 3.0 && (top + h - at("back")).abs() < 3.0, "{top} {h}");
        // Parts of a frame go together.
        let group = holding(&made, "alt")["groupIds"].clone();
        assert_eq!(made.iter().filter(|e| e["groupIds"] == group).count(), 6);
    }

    #[test]
    fn boxes_and_those_that_come_and_go() {
        let made = made("sequenceDiagram\n box lightblue Team\n participant A\n participant B\n end\n A->>B: x\n create participant C\n B->>C: made\n destroy C\n C->>A: gone");
        let team = holding(&made, "Team");
        assert_eq!((&team["backgroundColor"], &team["verticalAlign"]), (&json!("lightblue"), &Value::Null));
        assert_eq!(holding(&made, "A")["groupIds"], team["groupIds"]);
        let c: Vec<f64> = made.iter().filter(|e| e["originalText"] == "C").map(|e| e["y"].as_f64().unwrap() + e["height"].as_f64().unwrap() / 2.0).collect();
        for (c, t) in c.iter().zip(["made", "gone"]) {
            assert!((c - holding(&made, t)["y"].as_f64().unwrap()).abs() < 1.5, "{t}");
        }
    }
}
