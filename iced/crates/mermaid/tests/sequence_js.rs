//! Sequence diagrams read and laid out as Mermaid itself does
//! (`sequence-js.json`, made by `gen-mermaid-js.mjs`), every letter being 4
//! wide and every line 20 high.

use mermaid::sequence::{parse, Event, Place, Sequence};
use mermaid::Head;
use serde_json::Value;

fn measure(text: &str, max: f64) -> [f64; 2] {
    if text.is_empty() {
        return [0.0; 2];
    }
    let widths: Vec<f64> = text.lines().map(|l| l.chars().count() as f64 * 4.0).collect();
    let lines: f64 = widths.iter().map(|w| (w / max).ceil().max(1.0)).sum();
    [widths.into_iter().fold(0.0, f64::max).min(max), lines * 20.0]
}

fn numbers(v: &Value) -> Vec<Vec<f64>> {
    v.as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()).collect()
}

fn color(c: &str) -> bool {
    matches!(c, "Purple" | "Aqua") || c.starts_with("rgb(")
}

/// Mermaid's number for what an arrow is.
fn arrow(dotted: bool, start: Head, end: Head) -> &'static [u64] {
    match (dotted, start, end) {
        (false, Head::None, Head::None) => &[5],
        (true, Head::None, Head::None) => &[6],
        (false, Head::None, Head::Cross) => &[3],
        (true, Head::None, Head::Cross) => &[4],
        (false, Head::None, _) => &[0, 24, 41, 42, 43, 44],
        (true, Head::None, _) => &[1, 25, 51, 52, 53, 54],
        (false, _, Head::None) => &[45, 46, 47, 48],
        (true, _, Head::None) => &[55, 56, 57, 58],
        (false, ..) => &[33],
        (true, ..) => &[34],
    }
}

fn check(name: &str, js: &Value, s: &Sequence, wrong: &mut Vec<String>) {
    let mut bad = |what: String| wrong.push(format!("{name}: {what}"));
    let actors = js["actors"].as_array().unwrap();
    let ids: Vec<&str> = s.actors.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, actors.iter().map(|a| a["id"].as_str().unwrap()).collect::<Vec<_>>(), "{name}");
    let plan = s.layout(&measure, 1.0);
    let near = |a: &[f64], b: &[f64]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.01);
    for ((a, p), v) in s.actors.iter().zip(&plan.actors).zip(actors) {
        let person = v["type"] == "actor";
        if a.person != person || name != "words" && a.text != v["text"].as_str().unwrap() {
            bad(format!("{a:?} for {v}"));
        }
        // What is below goes after the higher of those above, which people
        // are drawn a little higher than laid out.
        let line = &numbers(&Value::Array(vec![v["line"].clone()]))[0];
        if !near(&[p.x + p.w / 2.0, p.bottom], &[line[0], line[2]]) {
            bad(format!("{} at {p:?}, not {line:?}", a.id));
        }
        if !v["top"].is_null() {
            let top = &numbers(&Value::Array(vec![v["top"].clone()]))[0];
            if !near(&[p.x, p.top, p.w, p.h], top) {
                bad(format!("{} at {p:?}, not {top:?}", a.id));
            }
        }
    }
    let given: Vec<&Value> = js["messages"].as_array().unwrap().iter().collect();
    let mut arrows = Vec::new();
    let (mut notes, mut bars, mut frames, mut behind, mut shown) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let rect = |b: [f64; 4]| vec![b[0], b[1], b[2] - b[0], b[3] - b[1]];
    // Dots are of their own there.
    let given: Vec<&&Value> = given.iter().filter(|m| !matches!(m["type"].as_u64(), Some(59 | 60))).collect();
    assert_eq!(s.events.len(), given.len(), "{name}");
    for ((e, p), v) in s.events.iter().zip(&plan.events).zip(given) {
        let kind = v["type"].as_u64().unwrap();
        let text = v["text"].as_str().unwrap_or("").replace("<br/>", "\n");
        match (e, p) {
            (Event::Message(m), Place::Message { from, to, y, number, .. }) => {
                if !arrow(m.dotted, m.start, m.end).contains(&kind) || name != "words" && m.text != text {
                    bad(format!("{m:?} for {v}"));
                }
                arrows.push((vec![*from, *y, *to, *y], number.is_some()));
                shown.extend(number.map(|n| n.to_string()));
            }
            (Event::Note { text: t, .. }, Place::Note(b)) => {
                if kind != 2 || *t != text {
                    bad(format!("{t:?} for {v}"));
                }
                notes.push(rect(*b));
            }
            (_, Place::Bar(b)) => bars.push(rect(*b)),
            (_, Place::Frame { bounds: b, open, sections, .. }) => {
                if matches!(s.events[*open], Event::Open { kind: "rect", .. }) {
                    behind.push(rect(*b));
                    continue;
                }
                let [x1, y1, x2, y2] = *b;
                frames.extend([vec![x1, y1, x2, y1], vec![x2, y1, x2, y2], vec![x1, y2, x2, y2], vec![x1, y1, x1, y2]]);
                frames.extend(sections.iter().map(|(_, y)| vec![x1, *y, x2, *y]));
            }
            _ => {}
        }
    }
    let lines = numbers(&js["lines"]);
    assert_eq!(arrows.len(), lines.len(), "{name}");
    for ((a, numbered), b) in arrows.iter().zip(&lines) {
        // Out of the way of the number.
        let ok = match b.len() {
            4 if *numbered => near(&a[1..], &b[1..]),
            4 => near(a, b),
            _ => near(&[a[0], a[1], a[0], a[1] + 20.0], &[b[0], b[1], b[6], b[7]]),
        };
        if !ok {
            bad(format!("arrow {a:?}, not {b:?}"));
        }
    }
    for (what, ours, theirs) in [("notes", notes, &js["notes"]), ("bars", bars, &js["bars"]), ("frames", frames, &js["frames"]), ("behind", behind, &js["behind"])] {
        let mut theirs = numbers(theirs);
        let mut ours = ours;
        if what == "bars" || what == "behind" {
            // There in the order they start in, or in that they are drawn in.
            ours.sort_by(|a, b| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
            theirs.sort_by(|a, b| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
        }
        if ours.len() != theirs.len() || ours.iter().zip(&theirs).any(|(a, b)| !near(a, b)) {
            bad(format!("{what} {ours:.0?}, not {theirs:.0?}"));
        }
    }
    let theirs: Vec<&str> = js["numbers"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
    if shown != theirs {
        bad(format!("numbers {shown:?}, not {theirs:?}"));
    }
    let mut boxes = numbers(&js["boxes"]);
    boxes.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let ours: Vec<Vec<f64>> = plan.groups.iter().flatten().map(|b| rect(*b)).collect();
    if ours.len() != boxes.len() || ours.iter().zip(&boxes).any(|(a, b)| !near(a, b)) {
        bad(format!("boxes {ours:.0?}, not {boxes:.0?}"));
    }
}

#[test]
fn same_as_mermaid() {
    let all: Value = serde_json::from_str(include_str!("sequence-js.json")).unwrap();
    let mut wrong = Vec::new();
    for (name, js) in all.as_object().unwrap() {
        match parse(js["text"].as_str().unwrap(), &color) {
            Ok(s) => check(name, js, &s, &mut wrong),
            Err(e) => wrong.push(format!("{name}: {e:?}, not {}", js["error"])),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
