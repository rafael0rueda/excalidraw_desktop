//! The elbow arrow router against Excalidraw 0.18.1's own routes
//! (`elbow.json`, from `gen-elbow.mjs`).
//!
//! Unbound arrows and arrows bound to rectangles at the binding distance
//! must match exactly: they exercise the grid, the A* search and its
//! tie-breaking, the boxes and the dongles. Ellipses, diamonds, rotated
//! shapes and arrows being drawn go through outline geometry this crate
//! approximates (square corners, 64-sided ellipses), so they must take the
//! same path, within a unit.

use editor::elbow::{route, End};
use editor::elbow_fixed::{Route, Segment};
use scene::{Element, Scene};
use serde_json::{json, Value};

fn elements(v: &Value) -> Vec<Element> {
    let scene = Scene::parse(&json!({ "type": "excalidraw", "elements": v }).to_string()).unwrap();
    scene.elements
}

fn fixed(b: &Value) -> [f64; 2] {
    [b["fixedPoint"][0].as_f64().unwrap(), b["fixedPoint"][1].as_f64().unwrap()]
}

#[test]
fn routes_match_excalidraw() {
    let data: Value = serde_json::from_str(include_str!("elbow.json")).unwrap();
    let mut worst: Vec<(String, usize, f64)> = Vec::new();
    for (i, c) in data["cases"].as_array().unwrap().iter().enumerate() {
        let kind = c["kind"].as_str().unwrap();
        let els = elements(&c["elements"]);
        let arrow = &elements(&json!([c["arrow"].clone()]))[0];
        let pts = &arrow.linear.as_ref().unwrap().points;
        let (first, last) = (pts[0], pts[pts.len() - 1]);
        let by_id = |id: &Value| id.as_str().and_then(|id| els.iter().find(|e| e.id == id));
        let start = End {
            point: [arrow.x + first[0], arrow.y + first[1]],
            bound: by_id(&c["start"]["elementId"]).map(|e| (e, fixed(&c["start"]))),
            hovered: by_id(&c["hoveredStart"]),
            arrowhead: !c["arrow"]["startArrowhead"].is_null(),
        };
        let end = End {
            point: [arrow.x + last[0], arrow.y + last[1]],
            bound: by_id(&c["end"]["elementId"]).map(|e| (e, fixed(&c["end"]))),
            hovered: by_id(&c["hoveredEnd"]),
            arrowhead: !c["arrow"]["endArrowhead"].is_null(),
        };
        let (x, y, got) = route(&start, &end, c["dragging"].as_bool().unwrap()).expect("a route");
        let want: Vec<[f64; 2]> = c["result"]["points"].as_array().unwrap().iter().map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]).collect();
        let (wx, wy) = (c["result"]["x"].as_f64().unwrap(), c["result"]["y"].as_f64().unwrap());
        assert_eq!(got.len(), want.len(), "case {i} ({kind}): {} points, Excalidraw {}: {got:?} vs {want:?}", got.len(), want.len());
        let err = got.iter().zip(&want).map(|(g, w)| (g[0] + x - w[0] - wx).abs().max((g[1] + y - w[1] - wy).abs())).fold(0.0, f64::max);
        match kind {
            "free" | "bound" => assert!(err < 1e-9, "case {i} ({kind}): off by {err}: {:?} vs {:?}", (x, y, &got), (wx, wy, &want)),
            _ => assert!(err < 1.0, "case {i} ({kind}): off by {err}: {:?} vs {:?}", (x, y, &got), (wx, wy, &want)),
        }
        worst.push((kind.to_owned(), i, err));
    }
    worst.sort_by(|a, b| b.2.total_cmp(&a.2));
    eprintln!("largest differences: {:?}", &worst[..5]);
}

fn point(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn read(v: &Value) -> Route {
    Route {
        at: [v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap()],
        points: v["points"].as_array().unwrap().iter().map(point).collect(),
        fixed: v["fixedSegments"].as_array().into_iter().flatten().map(|s| Segment { index: s["index"].as_u64().unwrap() as usize, start: point(&s["start"]), end: point(&s["end"]) }).collect(),
        start_special: v["startIsSpecial"].as_bool(),
        end_special: v["endIsSpecial"].as_bool(),
    }
}

/// Segments dragged, let go of, ends moved and drags ended: each step from
/// where Excalidraw's last one left the arrow.
#[test]
fn fixed_segments_match_excalidraw() {
    let data: Value = serde_json::from_str(include_str!("elbow.json")).unwrap();
    let mut done = 0;
    for (i, run) in data["steps"].as_array().unwrap().iter().enumerate() {
        let mut els = elements(&run["elements"]);
        let mut now = read(&run["arrow"]);
        for (k, step) in run["steps"].as_array().unwrap().iter().enumerate() {
            if !step["elements"].is_null() {
                els = elements(&step["elements"]);
            }
            let (mut first, mut last) = (now.points[0], now.points[now.points.len() - 1]);
            if !step["points"].is_null() {
                (first, last) = (point(&step["points"][0]), point(&step["points"][1]));
            }
            let end_at = |p: [f64; 2], key: &str, arrowhead: bool| {
                let b = &run["arrow"][key];
                let shape = b["elementId"].as_str().and_then(|id| els.iter().find(|e| e.id == id));
                End { point: [now.at[0] + p[0], now.at[1] + p[1]], bound: shape.map(|e| (e, fixed(b))), hovered: None, arrowhead }
            };
            let (start, end) = (end_at(first, "startBinding", false), end_at(last, "endBinding", true));
            let index = step["index"].as_u64().unwrap_or(0) as usize;
            let got = match step["op"].as_str().unwrap() {
                "move" => now.move_segment(index, point(&step["to"]), &start, &end).map(|r| r.0),
                "release" => now.release(index, &start, &end),
                "tidy" => now.renormalized(&start, &end),
                _ => now.with_ends(&start, &end, false),
            };
            let want = read(&step["result"]);
            let what = format!("run {i} step {k} {step}\nfrom {now:?}\ngot  {got:?}\nwant {want:?}");
            let got = got.expect(&what);
            let near = |a: &[[f64; 2]], b: &[[f64; 2]]| a.len() == b.len() && a.iter().zip(b).all(|(p, q)| (p[0] - q[0]).abs() < 1e-6 && (p[1] - q[1]).abs() < 1e-6);
            assert!(near(&[got.at], &[want.at]) && near(&got.points, &want.points), "{what}");
            let ends = |r: &Route| r.fixed.iter().flat_map(|s| [s.start, s.end]).collect::<Vec<_>>();
            let indices = |r: &Route| r.fixed.iter().map(|s| s.index).collect::<Vec<_>>();
            assert!(indices(&got) == indices(&want) && near(&ends(&got), &ends(&want)), "{what}");
            assert_eq!((got.start_special == Some(true), got.end_special == Some(true)), (want.start_special == Some(true), want.end_special == Some(true)), "{what}");
            now = want;
            done += 1;
        }
    }
    assert!(done > 200, "only {done} steps");
}
