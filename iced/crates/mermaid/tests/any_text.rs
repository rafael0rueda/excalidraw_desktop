//! Whatever is pasted: charts at random, and the samples with letters lost,
//! doubled and swapped. Read or refused, never a panic or an arrow missing.

use mermaid::{parse, Error, Outline, Sizes};

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }
}

fn check(text: &str) -> bool {
    let Ok(c) = parse(text) else { return false };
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

#[test]
fn samples_spoilt() {
    let samples: serde_json::Value = serde_json::from_str(include_str!("samples.json")).unwrap();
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
