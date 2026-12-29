//! Classes, entities and states read and laid out as Mermaid itself does
//! (`other-js.json`, made by `gen-mermaid-js.mjs`), given its sizes.

use mermaid::{read, Body, Chart, Diagram, Direction, Head, Line, Outline, Shape, Sizes};
use serde_json::Value;

fn numbers(v: &Value) -> Vec<f64> {
    v.as_array().map_or(&[][..], Vec::as_slice).iter().map(|x| x.as_f64().unwrap()).collect()
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn words(s: &str) -> String {
    s.replace("<br>", " ").replace("&lt;", "<").replace("&gt;", ">").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn direction(v: &Value) -> Direction {
    match v.as_str().unwrap() {
        "LR" => Direction::Right,
        "RL" => Direction::Left,
        "BT" => Direction::Up,
        _ => Direction::Down,
    }
}

fn head(v: &Value) -> Head {
    match v.as_str().unwrap_or("none") {
        "none" | "" => Head::None,
        "extension" => Head::TriangleOutline,
        "composition" => Head::Diamond,
        "aggregation" => Head::DiamondOutline,
        "dependency" => Head::Arrow,
        "lollipop" => Head::Circle,
        "arrow_barb" => Head::Triangle,
        "only_one" => Head::One,
        "zero_or_one" => Head::ZeroOrOne,
        "zero_or_more" => Head::ZeroOrMany,
        "one_or_more" => Head::OneOrMany,
        other => panic!("{other}"),
    }
}

/// An entity's id has its name in it.
fn name(id: &str) -> &str {
    id.strip_prefix("entity-").map_or(id, |id| id.rsplit_once('-').unwrap().0)
}

fn check(chart: &Chart, js: &Value) -> Vec<String> {
    let mut wrong = Vec::new();
    let (nodes, edges) = (list(&js["nodes"]), list(&js["edges"]));
    let ids: Vec<&str> = chart.nodes.iter().map(|n| n.id.as_str()).collect();
    let theirs: Vec<&str> = nodes.iter().map(|n| name(n["id"].as_str().unwrap())).collect();
    if (ids.len(), chart.edges.len()) != (nodes.len(), edges.len()) {
        return vec![format!("{ids:?} and {} edges, not {theirs:?} and {}", chart.edges.len(), edges.len())];
    }
    let mut sizes = Sizes { apart: if chart.kind == mermaid::Kind::Entities { [140.0, 80.0] } else { [50.0, 50.0] }, ..Sizes::default() };
    for (n, v) in chart.nodes.iter().zip(nodes) {
        let theirs = name(v["id"].as_str().unwrap());
        // Those of notes and parts are made up.
        if n.id != theirs && !theirs.contains("----note") && !theirs.contains("id-") {
            wrong.push(format!("{}, not {theirs}", n.id));
        }
        let shape = v["shape"].as_str().unwrap();
        let ok = match &n.body {
            Body::Class { .. } => shape == "classBox",
            Body::Entity(_) => shape == "erBox",
            Body::Described(_) => shape == "rectWithTitle",
            Body::Note => shape == "note",
            Body::Start => shape == "stateStart",
            Body::End => shape == "stateEnd",
            Body::Bar => matches!(shape, "fork" | "join"),
            Body::Hidden => shape == "noteGroup",
            Body::Part => shape == "divider",
            Body::Plain if n.shape == Shape::Diamond => shape == "choice",
            Body::Plain | Body::Bare => matches!(shape, "rect" | "roundedWithTitle"),
        };
        if !ok {
            wrong.push(format!("{} is {:?}, not {shape}", n.id, n.body));
        }
        let text = v["label"].as_str().unwrap_or("");
        if !matches!(n.body, Body::Start | Body::End | Body::Bar | Body::Hidden | Body::Part) && n.shape != Shape::Diamond && words(&n.text) != words(text) {
            // An entity's own title is its alias, and is not in the label.
            if !matches!(n.body, Body::Entity(_)) && !text.is_empty() {
                wrong.push(format!("{:?}, not {text:?}", n.text));
            }
        }
        let parent = n.parent.map(|p| nodes[p]["id"].as_str().unwrap());
        if parent != v["parent"].as_str() {
            wrong.push(format!("{} is in {parent:?}, not {}", n.id, v["parent"]));
        }
        match &n.body {
            Body::Class { annotations, members, methods } => {
                let is = |ours: &[String], theirs: &Value| ours.iter().map(|m| words(m)).eq(list(theirs).iter().map(|m| words(m["displayText"].as_str().unwrap())));
                if !is(members, &v["members"]) || !is(methods, &v["methods"]) || !annotations.iter().eq(list(&v["annotations"]).iter().map(|a| a.as_str().unwrap())) {
                    wrong.push(format!("{:?}, not {} {} {}", n.body, v["annotations"], v["members"], v["methods"]));
                }
            }
            Body::Entity(rows) => {
                let theirs = list(&v["attributes"]).iter().map(|a| [a["type"].as_str().unwrap().replacen('~', "<", 1).replacen('~', ">", 1), a["name"].as_str().unwrap().into(), list(&a["keys"]).iter().map(|k| k.as_str().unwrap()).collect::<Vec<_>>().join(","), a["comment"].as_str().unwrap().into()]);
                if !rows.iter().cloned().eq(theirs) {
                    wrong.push(format!("{rows:?}, not {}", v["attributes"]));
                }
            }
            Body::Described(more) => assert_eq!(words(more), words(v["description"][0].as_str().unwrap())),
            _ => {}
        }
        let b = numbers(&v["box"]);
        let size = if n.subgraph { numbers(&v["size"]) } else { b[2..].to_vec() };
        sizes.nodes.push([size[0], size[1]]);
        sizes.outlines.push(match () {
            () if n.shape == Shape::Diamond => Outline::Diamond,
            () if matches!(n.body, Body::Start | Body::End) => Outline::Ellipse,
            () => Outline::Box,
        });
    }
    for (e, v) in chart.edges.iter().zip(edges) {
        let ends = [e.from, e.to];
        let theirs = ["start", "end"].map(|k| nodes.iter().position(|n| n["id"] == v[k]).unwrap());
        let line = if matches!(v["pattern"].as_str(), Some("dotted" | "dashed")) { Line::Dotted } else { Line::Solid };
        if (ends, e.line, e.start, e.end) != (theirs, line, head(&v["from"]), head(&v["to"])) {
            wrong.push(format!("{e:?}, not {v}"));
        }
        let of = |k: &str| words(v[k].as_str().unwrap_or(""));
        if [&e.text, &e.ends[0], &e.ends[1]].map(|t| words(t)) != ["label", "near", "far"].map(of) {
            wrong.push(format!("{e:?} says {} {} {}", v["label"], v["near"], v["far"]));
        }
        let size = numbers(&v["size"]);
        sizes.edges.push([size[0], size[1]]);
    }
    let plan = chart.layout(&sizes);
    let boxes: Vec<Vec<f64>> = nodes.iter().map(|v| numbers(&v["box"])).collect();
    let by = [boxes[0][0] - plan.nodes[0][0], boxes[0][1] - plan.nodes[0][1]];
    for (i, (a, b)) in plan.nodes.iter().zip(&boxes).enumerate() {
        let a = [a[0] + by[0], a[1] + by[1], a[2], a[3]];
        if a.iter().zip(b).any(|(a, b)| (a - b).abs() > 1.0) {
            wrong.push(format!("{} at {a:.1?}, not {b:?}", ids[i]));
        }
    }
    wrong
}

#[test]
fn same_as_mermaid() {
    let all: Value = serde_json::from_str(include_str!("other-js.json")).unwrap();
    let mut wrong = Vec::new();
    for (name, js) in all.as_object().unwrap() {
        assert!(js["error"].is_null(), "{name}: {}", js["error"]);
        match read(js["text"].as_str().unwrap(), &|_| false) {
            Ok(Diagram::Chart(c)) => {
                let theirs = js["direction"].as_str().map(|_| direction(&js["direction"]));
                if theirs.is_some_and(|d| d != c.direction) {
                    wrong.push(format!("{name}: goes {:?}", c.direction));
                }
                wrong.extend(check(&c, js).into_iter().map(|w| format!("{name}: {w}")));
            }
            other => wrong.push(format!("{name}: {other:?}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
