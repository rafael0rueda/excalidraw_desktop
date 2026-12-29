//! What is in the box of a class, an entity or a state besides its name: a
//! class's members, an entity's attributes, a state's description.

use crate::diagram::{Label, Maker};
use crate::text::BOUND_TEXT_PADDING;
use mermaid::Body;
use rough::Point;
use scene::edit::Style;

/// Beside a text, and above and below it.
const PAD: Point = [12.0, 8.0];
/// The least a box may be.
const LEAST: Point = [100.0, 40.0];
const DESCRIPTION_WRAP: f64 = 200.0;

/// Texts and lines, from the top left corner of the box.
#[derive(Clone, Debug, Default)]
pub struct Inside {
    /// Each with where its top is and its left side, or its middle.
    texts: Vec<(Label, Point, &'static str)>,
    lines: Vec<[Point; 2]>,
}

impl Inside {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The name, the size of the box, and the rest, if there is any.
    pub fn of(body: &Body, name: &str, label: &dyn Fn(&str, f64) -> Label) -> Option<(Label, Point, Inside)> {
        let free = f64::INFINITY;
        match body {
            Body::Class { annotations, members, methods } => {
                let name: Vec<String> = annotations.iter().map(|a| format!("«{a}»")).chain([name.to_owned()]).collect();
                let name = label(&name.join("\n"), free);
                let mut parts = vec![label(&members.join("\n"), free)];
                // One that has methods and nothing else shows that it has not.
                if !methods.is_empty() {
                    parts.push(label(&methods.join("\n"), free));
                }
                let w = parts.iter().chain([&name]).map(|l| l.size[0]).fold(0.0, f64::max).ceil() + PAD[0] * 2.0;
                let w = w.max(LEAST[0]);
                if members.is_empty() && methods.is_empty() {
                    let h = (name.size[1] + PAD[1] * 2.0).max(LEAST[1]);
                    return Some((name, [w, h], Inside::default()));
                }
                let mut inside = Inside::default();
                let mut y = head(&name);
                for l in parts {
                    inside.lines.push([[0.0, y], [w, y]]);
                    let h = l.size[1];
                    inside.texts.push((l, [PAD[0], y + PAD[1]], "left"));
                    y += h + PAD[1] * 2.0;
                }
                Some((name, [w, y], inside))
            }
            Body::Entity(rows) => {
                let name = label(name, free);
                if rows.is_empty() {
                    let size = [name.size[0].ceil() + PAD[0] * 2.0, name.size[1] + PAD[1] * 2.0];
                    return Some((name, [size[0].max(LEAST[0]), size[1].max(LEAST[1])], Inside::default()));
                }
                // The types, the names, the keys and the comments.
                let columns: Vec<Label> = (0..4)
                    .filter(|k| rows.iter().any(|r| !r[*k].is_empty()))
                    .map(|k| label(&rows.iter().map(|r| r[k].replace('\n', " ")).collect::<Vec<_>>().join("\n"), free))
                    .collect();
                let top = head(&name);
                let wide: f64 = columns.iter().map(|c| c.size[0].ceil() + PAD[0] * 2.0).sum();
                let w = wide.max(name.size[0].ceil() + PAD[0] * 2.0);
                let h = top + columns.iter().map(|c| c.size[1]).fold(0.0, f64::max) + PAD[1] * 2.0;
                let more = (w - wide) / columns.len() as f64;
                let mut inside = Inside { lines: vec![[[0.0, top], [w, top]]], ..Inside::default() };
                let mut x = 0.0;
                for c in columns {
                    if x > 0.0 {
                        inside.lines.push([[x, top], [x, h]]);
                    }
                    let wide = c.size[0].ceil() + PAD[0] * 2.0 + more;
                    inside.texts.push((c, [x + PAD[0], top + PAD[1]], "left"));
                    x += wide;
                }
                Some((name, [w, h], inside))
            }
            Body::Described(more) => {
                let (name, more) = (label(name, DESCRIPTION_WRAP), label(more, DESCRIPTION_WRAP));
                let w = name.size[0].max(more.size[0]).ceil() + PAD[0] * 2.0;
                let top = head(&name);
                let h = top + more.size[1] + PAD[1] * 2.0;
                Some((name, [w, h], Inside { lines: vec![[[0.0, top], [w, top]]], texts: vec![(more, [w / 2.0, top + PAD[1]], "center")] }))
            }
            _ => None,
        }
    }

    pub fn draw(&self, maker: &mut Maker, [x, y, w, h]: [f64; 4], style: &Style, color: &str, groups: &[String]) {
        let corner = [x - w / 2.0, y - h / 2.0];
        let at = |p: Point| [corner[0] + p[0], corner[1] + p[1]];
        let line = Style { round: false, background_color: "transparent".into(), ..style.clone() };
        for l in &self.lines {
            maker.put(Maker::line("line", &l.map(at), &line), &Label::default(), color, ["center", "middle"], groups);
        }
        for (l, p, align) in &self.texts {
            let [x, y] = at(*p);
            maker.text(l, x, y, align, color, groups);
        }
    }
}

/// How high the part with the name is. The name is bound to the box, so it
/// is as far from the top as that puts it.
fn head(name: &Label) -> f64 {
    name.size[1] + BOUND_TEXT_PADDING * 2.0
}

#[cfg(test)]
mod tests {
    use crate::Editor;
    use scene::Scene;
    use serde_json::{json, Value};

    fn made(text: &str) -> Vec<Value> {
        Editor::new(Scene::parse(r#"{"type":"excalidraw","elements":[]}"#).unwrap()).diagram(text).unwrap().draw("#dcd7ba")
    }

    fn text<'a>(made: &'a [Value], text: &str) -> &'a Value {
        made.iter().find(|e| e["text"] == text).unwrap_or_else(|| panic!("no {text}"))
    }

    fn holding<'a>(made: &'a [Value], name: &str) -> &'a Value {
        made.iter().find(|e| e["id"] == text(made, name)["containerId"]).unwrap()
    }

    fn within(inner: &Value, outer: &Value) -> bool {
        [("x", "width"), ("y", "height")].iter().all(|(at, long)| {
            let of = |e: &Value| (e[at].as_f64().unwrap(), e[at].as_f64().unwrap() + e[long].as_f64().unwrap());
            of(inner).0 >= of(outer).0 - 0.5 && of(inner).1 <= of(outer).1 + 0.5
        })
    }

    fn heads(made: &[Value]) -> Vec<[Option<&str>; 2]> {
        made.iter().filter(|e| e["type"] == "arrow").map(|a| ["startArrowhead", "endArrowhead"].map(|k| a[k].as_str())).collect()
    }

    #[test]
    fn a_class_is_a_box_with_its_members() {
        let made = made("classDiagram\nclass A {\n <<interface>>\n +int x\n +go() void\n}\nA <|-- B\nA \"1\" *-- \"many\" C : has\nD ()-- C\nnote for B \"say\"");
        let a = holding(&made, "«interface»\nA");
        for t in ["+int x", "+go() : void"] {
            let t = text(&made, t);
            assert!(t["groupIds"] == a["groupIds"] && within(t, a), "{t}");
        }
        assert_eq!(made.iter().filter(|e| e["type"] == "line" && within(e, a)).count(), 2);
        assert_eq!(heads(&made), [[None, None], [Some("triangle_outline"), None], [Some("diamond"), None], [Some("circle_outline"), None]]);
        assert!(text(&made, "1")["containerId"].is_null() && text(&made, "many")["containerId"].is_null());
        // A name with nothing around it, and an arrow bound to it.
        let d = text(&made, "D");
        assert!(d["containerId"].is_null() && d["boundElements"].as_array().is_some_and(|b| b.len() == 1));
        assert_eq!(holding(&made, "say")["backgroundColor"], crate::sequence::NOTE);
        assert_eq!(text(&made, "say")["strokeColor"], "#1e1e1e");
    }

    #[test]
    fn an_entity_has_columns() {
        let made = made("erDiagram\nA ||--o{ B : has\nA {\n int id PK\n string name \"as called\"\n}\nB }|..o| A : \"\"");
        let a = holding(&made, "A");
        for column in ["int\nstring", "id\nname", "PK\n", "\nas called"] {
            assert!(within(text(&made, column), a), "{column}");
        }
        // Under the name, and between the columns.
        assert_eq!(made.iter().filter(|e| e["type"] == "line").count(), 4);
        assert_eq!(heads(&made), [[Some("cardinality_exactly_one"), Some("cardinality_zero_or_many")], [Some("cardinality_one_or_many"), Some("cardinality_zero_or_one")]]);
        assert_eq!(made.iter().filter(|e| e["type"] == "arrow").map(|a| a["strokeStyle"].as_str().unwrap()).collect::<Vec<_>>(), ["solid", "dashed"]);
    }

    #[test]
    fn states() {
        let made = made("stateDiagram-v2\n[*] --> a\na : one\na : two\na --> [*]\nstate f <<fork>>\na --> f\nstate c {\n x --> y\n --\n z\n}\nnote left of a : say");
        let of = |kind: &str| made.iter().filter(|e| e["type"] == kind).collect::<Vec<_>>();
        // A start, and an end of two.
        assert_eq!(of("ellipse").iter().map(|e| e["width"].as_f64().unwrap()).collect::<Vec<_>>(), [16.0, 22.0, 11.0]);
        assert!(within(text(&made, "two"), holding(&made, "one")));
        assert!(made.iter().any(|e| (&e["width"], &e["height"]) == (&json!(70), &json!(10)) && e["backgroundColor"] == "#dcd7ba"));
        let parts: Vec<_> = of("rectangle").into_iter().filter(|e| e["strokeStyle"] == "dashed").collect();
        assert_eq!(parts.len(), 2);
        assert!(within(holding(&made, "x"), parts[0]) && within(parts[0], holding(&made, "c")));
        assert_eq!(heads(&made).iter().filter(|h| **h == [None, Some("triangle")]).count(), 4, "all but the note's");
        // The note's own group is nobody's.
        assert_eq!(holding(&made, "say")["groupIds"], json!([]));
    }
}
