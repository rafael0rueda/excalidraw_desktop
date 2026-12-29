//! Read and laid out as Mermaid itself does (`mermaid-js.json`, made by
//! `gen-mermaid-js.mjs`), given the sizes it measured its texts to have.

use mermaid::{parse, Direction, Head, Line, Outline, Point, Shape, Sizes};
use serde_json::Value;

fn pair(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

/// How far `p` is from the line through `points`.
fn off(p: Point, points: &[Point]) -> f64 {
    let to = |a: Point, b: Point| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0] * d[0] + d[1] * d[1];
        let t = if l > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 };
        (a[0] + d[0] * t - p[0]).hypot(a[1] + d[1] * t - p[1])
    };
    points.windows(2).map(|w| to(w[0], w[1])).fold(f64::INFINITY, f64::min)
}

fn squeezed(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn same_as_mermaid() {
    let all: Value = serde_json::from_str(include_str!("mermaid-js.json")).unwrap();
    let mut wrong = Vec::new();
    for (name, js) in all.as_object().unwrap() {
        let mut bad = |what: String| wrong.push(format!("{name}: {what}"));
        let chart = match parse(js["text"].as_str().unwrap()) {
            Ok(c) => c,
            Err(e) => {
                bad(format!("{e:?}"));
                continue;
            }
        };
        let direction = match js["direction"].as_str().unwrap() {
            "LR" => Direction::Right,
            "RL" => Direction::Left,
            "BT" => Direction::Up,
            _ => Direction::Down,
        };
        assert_eq!(chart.direction, direction, "{name}");
        let (vertices, groups, edges) = (list(&js["vertices"]), list(&js["subgraphs"]), list(&js["edges"]));
        let vertices: Vec<&Value> = vertices.iter().filter(|v| !v["box"].is_null()).collect();
        let ids: Vec<&str> = chart.nodes.iter().map(|n| n.id.as_str()).collect();
        let given: Vec<&str> = vertices.iter().copied().chain(groups).map(|v| v["id"].as_str().unwrap()).collect();
        assert_eq!(ids, given, "{name}");
        assert_eq!(chart.edges.len(), edges.len(), "{name}");
        let mut sizes = Sizes::default();
        for (n, v) in chart.nodes.iter().zip(vertices.iter().copied().chain(groups)) {
            if n.subgraph {
                assert_eq!(n.text, v["title"].as_str().unwrap(), "{name}");
                sizes.nodes.push(pair(&v["label"]));
                sizes.outlines.push(Outline::Box);
                continue;
            }
            let shape = match v["type"].as_str() {
                Some("round" | "rounded") => Shape::Round,
                Some("stadium") => Shape::Stadium,
                Some("subroutine") => Shape::Subroutine,
                Some("cylinder" | "cyl") => Shape::Cylinder,
                Some("circle") => Shape::Circle,
                Some("odd") => Shape::Odd,
                Some("diamond") => Shape::Diamond,
                Some("hexagon") => Shape::Hexagon,
                Some("lean_right") => Shape::LeanRight,
                Some("lean_left") => Shape::LeanLeft,
                Some("trapezoid") => Shape::Trapezoid,
                Some("inv_trapezoid") => Shape::InvertedTrapezoid,
                Some("doublecircle" | "dbl-circ") => Shape::DoubleCircle,
                None | Some("square") => Shape::Box,
                Some(other) => panic!("{other}"),
            };
            if n.shape != shape {
                bad(format!("{} is {:?}, not {shape:?}", n.id, n.shape));
            }
            // Its marks are left for the drawing of it to read.
            if !name.ends_with("words") && squeezed(&n.text) != squeezed(v["text"].as_str().unwrap()) {
                bad(format!("{:?} for {}", n.text, v["text"]));
            }
            sizes.nodes.push([v["box"][2].as_f64().unwrap(), v["box"][3].as_f64().unwrap()]);
            sizes.outlines.push(match shape {
                Shape::Diamond => Outline::Diamond,
                Shape::Circle | Shape::DoubleCircle => Outline::Ellipse,
                _ => Outline::Box,
            });
        }
        for (e, v) in chart.edges.iter().zip(edges) {
            let ends = (chart.nodes[e.from].id.as_str(), chart.nodes[e.to].id.as_str());
            assert_eq!(ends, (v["start"].as_str().unwrap(), v["end"].as_str().unwrap()), "{name}");
            let line = match v["stroke"].as_str().unwrap() {
                "thick" => Line::Thick,
                "dotted" => Line::Dotted,
                "invisible" => Line::Invisible,
                _ => Line::Solid,
            };
            let kind = v["type"].as_str().unwrap();
            let head = match kind.trim_start_matches("double_") {
                "arrow_point" => Head::Arrow,
                "arrow_circle" => Head::Circle,
                "arrow_cross" => Head::Cross,
                _ => Head::None,
            };
            let start = if kind.starts_with("double_") { head } else { Head::None };
            let read = (e.line, e.start, e.end, e.length as u64, e.text.as_str());
            let is = (line, start, head, v["length"].as_u64().unwrap(), v["text"].as_str().unwrap());
            if read != is {
                bad(format!("{ends:?} {read:?}, not {is:?}"));
            }
            sizes.edges.push(pair(&v["label"]));
        }
        let plan = chart.layout(&sizes);
        let boxes: Vec<Vec<f64>> = vertices.iter().copied().chain(groups).map(|v| list(&v["box"]).iter().map(|x| x.as_f64().unwrap()).collect()).collect();
        // Mermaid moves it all to leave a margin.
        let by = [boxes[0][0] - plan.nodes[0][0], boxes[0][1] - plan.nodes[0][1]];
        for (i, (a, b)) in plan.nodes.iter().zip(&boxes).enumerate() {
            let a = [a[0] + by[0], a[1] + by[1], a[2], a[3]];
            if a.iter().zip(b).any(|(a, b)| (a - b).abs() > 1.0) {
                bad(format!("{} at {a:.1?}, not {b:?}", ids[i]));
            }
        }
        for (i, r) in plan.edges.iter().enumerate() {
            let e = &chart.edges[i];
            // Cut at a subgraph's side only as drawn, where arrows are left
            // room for their heads.
            let to_group = chart.nodes[e.from].subgraph || chart.nodes[e.to].subgraph;
            let points: Vec<Point> = list(&edges[i][if to_group { "drawn" } else { "points" }]).iter().map(pair).collect();
            let ours: Vec<Point> = r.points.iter().map(|p| [p[0] + by[0], p[1] + by[1]]).collect();
            // The outlines of the odder shapes are not boxes.
            // Where Mermaid cuts a slanted line is not quite on it.
            let near = if e.from == e.to && !e.text.is_empty() {
                // Drawn around its label.
                20.0
            } else if to_group {
                12.0
            } else if [e.from, e.to].iter().any(|v| !matches!(chart.nodes[*v].shape, Shape::Box | Shape::Round | Shape::Subroutine)) {
                20.0
            } else {
                1.5
            };
            let far = ours.iter().map(|p| off(*p, &points)).chain(points.iter().map(|p| off(*p, &ours))).fold(0.0, f64::max);
            if far > near {
                bad(format!("edge {i} {}-{} is {far:.1} off: {ours:.1?}, not {points:?}", ids[e.from], ids[e.to]));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
