//! Whatever is pasted: charts at random, and the samples with letters lost,
//! doubled and swapped. Read or refused, never a panic or an arrow missing.

use mermaid::sequence::{self, Place};
use mermaid::{parse, read, Body, Chart, Diagram, Error, Outline, Sizes};

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }
}

fn check(text: &str) -> bool {
    parse(text).is_ok_and(|c| lay_out(&c, text))
}

fn check_other(text: &str) -> bool {
    match read(text, &|_| false) {
        Ok(Diagram::Chart(c)) => lay_out(&c, text),
        _ => false,
    }
}

fn lay_out(c: &Chart, text: &str) -> bool {
    let sizes = Sizes {
        nodes: vec![[100.0, 60.0]; c.nodes.len()],
        outlines: vec![Outline::Box; c.nodes.len()],
        edges: c.edges.iter().map(|e| if e.text.is_empty() { [0.0; 2] } else { [40.0, 24.0] }).collect(),
        ..Sizes::default()
    };
    let plan = c.layout(&sizes);
    assert_eq!((plan.nodes.len(), plan.edges.len()), (c.nodes.len(), c.edges.len()), "{text}");
    assert!(plan.nodes.iter().flatten().all(|x| x.is_finite()), "{text}");
    assert!(plan.edges.iter().all(|e| e.points.len() >= 2 && e.points.iter().flatten().all(|x| x.is_finite())), "{text}");
    true
}

#[test]
fn charts_at_random() {
    let mut r = Random(7);
    for _ in 0..600 {
        let mut s = format!("graph {}\n", ["TD", "LR", "BT", "RL"][r.below(4)]);
        let nodes = 2 + r.below(12);
        let (mut open, mut groups) = (0, 0);
        for _ in 0..r.below(30) {
            match r.below(7) {
                0 if open < 4 => {
                    s += &format!("subgraph s{groups}\n{}", ["", "direction LR\n"][r.below(2)]);
                    groups += 1;
                    open += 1;
                }
                1 if open > 0 => {
                    s += "end\n";
                    open -= 1;
                }
                2 if groups > 0 => s += &format!("s{}-->|t|a{}\n", r.below(groups), r.below(nodes)),
                3 if groups > 0 => s += &format!("s{}-->s{}\n", r.below(groups), r.below(groups)),
                _ => s += &format!("a{}{}a{}\n", r.below(nodes), ["-->", "--->", "-->|x|"][r.below(3)], r.below(nodes)),
            }
        }
        s += &"end\n".repeat(open);
        assert!(check(&s), "{s}");
    }
}

fn check_sequence(text: &str) -> bool {
    let Ok(s) = sequence::parse(text, &|c| c == "Purple") else { return false };
    let plan = s.layout(&|t, max| [(t.len() as f64 * 8.0).min(max), if t.is_empty() { 0.0 } else { 20.0 }], 0.7);
    assert_eq!((plan.actors.len(), plan.events.len(), plan.groups.len()), (s.actors.len(), s.events.len(), s.groups.len()), "{text}");
    assert!(plan.actors.iter().all(|a| [a.x, a.w, a.h, a.top, a.bottom].iter().all(|x| x.is_finite())), "{text}");
    for p in &plan.events {
        let ok = match p {
            Place::None => true,
            Place::Message { from, to, y, .. } => [from, to, y].iter().all(|x| x.is_finite()),
            Place::Note(b) | Place::Bar(b) | Place::Frame { bounds: b, .. } => b.iter().all(|x| x.is_finite()) && b[0] <= b[2] && b[1] <= b[3],
        };
        assert!(ok, "{p:?} {text}");
    }
    true
}

#[test]
fn samples_spoilt() {
    spoil(include_str!("samples.json"), check);
    spoil(include_str!("sequences.json"), check_sequence);
    spoil(include_str!("others.json"), check_other);
}

fn spoil(samples: &str, check: fn(&str) -> bool) {
    let samples: serde_json::Value = serde_json::from_str(samples).unwrap();
    let samples: Vec<Vec<char>> = samples.as_object().unwrap().values().map(|v| v.as_str().unwrap().chars().collect()).collect();
    let mut r = Random(11);
    let mut read = 0;
    for _ in 0..1500 {
        let mut s = samples[r.below(samples.len())].clone();
        for _ in 0..=r.below(3) {
            let (i, j) = (r.below(s.len()), r.below(s.len()));
            match r.below(3) {
                0 => drop(s.remove(i)),
                1 => s.insert(i, s[j]),
                _ => s.swap(i, j),
            }
        }
        read += usize::from(check(&s.into_iter().collect::<String>()));
    }
    assert!(read > 100, "{read}");
}

#[test]
fn what_is_not_a_flowchart() {
    for text in ["", "graph", "hello", "graph theory is fun", "graph of sales\n1 2", "graphs TD\nA-->B", "sequenceDiagram\n A->>B: hi", "flowchart shapes", "pie\n \"a\": 1"] {
        assert!(parse(text).is_err() || parse(text).unwrap().nodes.is_empty(), "{text:?}");
    }
    assert_eq!(parse("graph theory is fun"), Err(Error::NotAChart));
    assert_eq!(parse("---\ntitle: x\n---\n%% note\ngraph TD\n A --> B\n A --> [\n"), Err(Error::Line(7)));
    // In a code block, as copied from a README.
    assert_eq!(parse("```mermaid\ngraph TD\n A --> B\n```\n").unwrap().edges.len(), 1);
    let two = "graph TD\nsubgraph a\n subgraph b\n a --> x\n end\nend\nsubgraph b\n a\nend";
    assert!(check(two), "each in the other");
}

#[test]
fn what_is_not_as_in_mermaid() {
    let chart = |text: &str| match read(text, &|_| false) {
        Ok(Diagram::Chart(c)) => c,
        other => panic!("{other:?}"),
    };
    // There, `Map<string, List<int~>`, and a state named `;`.
    let c = chart("classDiagram\nclass A {\n Map~string, List~int~~ all\n ~close()\n}");
    let Body::Class { members, methods, .. } = &c.nodes[0].body else { panic!() };
    assert_eq!((members[0].as_str(), methods[0].as_str()), ("Map<string, List<int>> all", "~close()"));
    assert_eq!(chart("stateDiagram-v2\na --> b: x; b --> c").nodes.len(), 3);
    // Said of a class not named yet.
    assert_eq!(chart("classDiagram\n<<interface>> A").nodes.len(), 1);
    assert_eq!(read("erDiagram\nA ||--o{ B : has\nA ||-- B", &|_| false), Err(Error::Line(3)));
    // Words these start with, and nothing more.
    for text in ["classDiagrams", "erDiagrams are fun", "state diagram", "stateDiagram of a door"] {
        assert_eq!(read(text, &|_| false), Err(Error::NotAChart), "{text}");
    }
    let two = "stateDiagram-v2\nstate a {\n state b {\n  state a {\n   x\n  }\n }\n}";
    assert!(check_other(two), "each in the other");
}

#[test]
fn other_kinds_are_told_from_text() {
    let kind = mermaid::other_kind;
    assert_eq!(kind("---\nconfig:\n  mindmap:\n    colorBy: depth\n\n---\nmindmap\n  root((mindmap))"), Some("mindmap"));
    assert_eq!(kind("```mermaid\ngantt\n title A\n```"), Some("gantt"));
    assert_eq!(kind("pie title Pets\n \"Dogs\": 3"), Some("pie"));
    for text in ["", "timeline", "timeline of the project\nMay: start", "pie in the sky\nand more", "graph TD\nA-->B", "hello\nmindmap"] {
        assert_eq!(kind(text), None, "{text:?}");
    }
}
