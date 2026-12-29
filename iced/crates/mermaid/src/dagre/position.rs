//! Where the nodes of each rank go (`position/`), after Brandes and Köpf,
//! "Fast and Simple Horizontal Coordinate Assignment": four ways to line
//! nodes up with their neighbours, and the middle of them.

use super::{Dummy, Layout, EDGE_SEP};
use crate::graph::{Graph, Id};
use std::collections::{HashMap, HashSet};

/// Pairs of nodes joined by an edge not to be kept straight.
type Conflicts = HashSet<(usize, usize)>;
type Xs = HashMap<Id, f64>;

fn pair(v: Id, w: Id) -> (usize, usize) {
    (v.i.min(w.i), v.i.max(w.i))
}

impl Layout {
    pub(super) fn position(&mut self) {
        // Without the groups, which their edges stand for.
        let layers = self.layers();
        let mut y = 0.0;
        for layer in &layers {
            let height = layer.iter().map(|v| self.node(*v).h).fold(f64::NEG_INFINITY, f64::max).max(0.0);
            for v in layer {
                self.nodes[v.i].y = y + height / 2.0;
            }
            y += height + self.rank_sep;
        }
        for (v, x) in self.xs(&layers) {
            self.nodes[v.i].x = x;
        }
    }

    fn xs(&self, layers: &[Vec<Id>]) -> Xs {
        let mut conflicts = Conflicts::new();
        for w in layers.windows(2) {
            self.crossing_inner(&w[0], &w[1], &mut conflicts);
            self.crossing_groups(&w[0], &w[1], &mut conflicts);
        }
        let mut all: Vec<Xs> = Vec::new();
        for up in [true, false] {
            for left in [true, false] {
                let mut layers: Vec<Vec<Id>> = layers.to_vec();
                if !up {
                    layers.reverse();
                }
                if !left {
                    layers.iter_mut().for_each(|l| l.reverse());
                }
                let (root, align) = self.align(&layers, &conflicts, up);
                let mut xs = self.compact(&layers, &root, &align, !left);
                if !left {
                    xs.values_mut().for_each(|x| *x = -*x);
                }
                all.push(xs);
            }
        }
        // `findSmallestWidthAlignment`, and the others moved to its edges.
        let width = |xs: &Xs| {
            let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
            for (v, x) in xs {
                let half = self.node(*v).w / 2.0;
                (low, high) = (low.min(x - half), high.max(x + half));
            }
            high - low
        };
        let mut narrowest = 0;
        for i in 1..all.len() {
            if width(&all[i]) < width(&all[narrowest]) {
                narrowest = i;
            }
        }
        let ends = |xs: &Xs| xs.values().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), x| (l.min(*x), h.max(*x)));
        let to = ends(&all[narrowest]);
        for (i, xs) in all.iter_mut().enumerate() {
            if i != narrowest {
                let from = ends(xs);
                let by = if i % 2 == 0 { to.0 - from.0 } else { to.1 - from.1 };
                xs.values_mut().for_each(|x| *x += by);
            }
        }
        // `balance`.
        all[0]
            .keys()
            .map(|v| {
                let mut four = [0, 1, 2, 3].map(|i| all[i][v]);
                four.sort_by(f64::total_cmp);
                (*v, (four[1] + four[2]) / 2.0)
            })
            .collect()
    }

    fn is_dummy(&self, v: Id) -> bool {
        self.node(v).dummy.is_some()
    }

    /// `findType1Conflicts`: an edge crossing the inside of a long one.
    fn crossing_inner(&self, north: &[Id], south: &[Id], conflicts: &mut Conflicts) {
        let (mut from, mut scanned) = (0, 0);
        for (i, v) in south.iter().enumerate() {
            let inner = self.is_dummy(*v).then(|| self.g.before(*v).into_iter().find(|u| self.is_dummy(*u))).flatten();
            if inner.is_none() && i + 1 != south.len() {
                continue;
            }
            let to = inner.map_or(north.len(), |w| self.order[w.i]);
            for w in &south[scanned..=i] {
                for u in self.g.before(*w) {
                    let at = self.order[u.i];
                    if (at < from || to < at) && !(self.is_dummy(u) && self.is_dummy(*w)) {
                        conflicts.insert(pair(u, *w));
                    }
                }
            }
            (scanned, from) = (i + 1, to);
        }
    }

    /// `findType2Conflicts`: a long edge crossing the edge of a group.
    fn crossing_groups(&self, north: &[Id], south: &[Id], conflicts: &mut Conflicts) {
        let mut scan = |part: &[Id], low: f64, high: f64| {
            for v in part.iter().filter(|v| self.is_dummy(**v)) {
                for u in self.g.before(*v) {
                    let at = self.order[u.i] as f64;
                    if self.is_dummy(u) && (at < low || at > high) {
                        conflicts.insert(pair(u, *v));
                    }
                }
            }
        };
        // Not known yet, nothing is beyond it.
        let (mut before, mut next, mut from) = (-1.0, f64::NAN, 0);
        for (i, v) in south.iter().enumerate() {
            if self.node(*v).dummy == Some(Dummy::Border) {
                if let Some(u) = self.g.before(*v).first() {
                    next = self.order[u.i] as f64;
                    scan(&south[from..i], before, next);
                    (from, before) = (i, next);
                }
            }
            scan(&south[from..], next, north.len() as f64);
        }
    }

    /// `verticalAlignment`: nodes in blocks, each under its neighbours'
    /// middle one. The first of each node's block, and the next in it.
    fn align(&self, layers: &[Vec<Id>], conflicts: &Conflicts, up: bool) -> (HashMap<Id, Id>, HashMap<Id, Id>) {
        let all = || layers.iter().flatten().map(|v| (*v, *v));
        let (mut root, mut align): (HashMap<Id, Id>, HashMap<Id, Id>) = (all().collect(), all().collect());
        let at: HashMap<Id, i64> = layers.iter().flat_map(|l| l.iter().enumerate().map(|(i, v)| (*v, i as i64))).collect();
        for layer in layers {
            let mut last = -1;
            for v in layer {
                let mut near = if up { self.g.before(*v) } else { self.g.after(*v) };
                if near.is_empty() {
                    continue;
                }
                near.sort_by_key(|w| at[w]);
                for w in near[(near.len() - 1) / 2..=near.len() / 2].iter().copied() {
                    if align[v] == *v && last < at[&w] && !conflicts.contains(&pair(*v, w)) {
                        align.insert(w, *v);
                        let r = root[&w];
                        root.insert(*v, r);
                        align.insert(*v, r);
                        last = at[&w];
                    }
                }
            }
        }
        (root, align)
    }

    /// `horizontalCompaction`: the blocks as close together as they may be.
    fn compact(&self, layers: &[Vec<Id>], root: &HashMap<Id, Id>, align: &HashMap<Id, Id>, reversed: bool) -> Xs {
        let mut blocks: Graph<f64> = Graph::default();
        for layer in layers {
            for v in layer {
                blocks.add(root[v]);
            }
            for w in layer.windows(2) {
                let e = (root[&w[0]], root[&w[1]], 0);
                let had = blocks.edge(e).copied().unwrap_or(0.0);
                blocks.set_edge(e, self.apart(w[1], w[0]).max(had));
            }
        }
        let mut xs = Xs::new();
        for v in after_all(&blocks, |v| blocks.before(v)) {
            let x = blocks.coming(v).into_iter().map(|e| xs.get(&e.0).copied().unwrap_or(0.0) + blocks.edge(e).copied().unwrap_or(0.0)).fold(0.0, f64::max);
            xs.insert(v, x);
        }
        for v in after_all(&blocks, |v| blocks.after(v)) {
            let least = blocks.going(v).into_iter().map(|e| xs[&e.1] - blocks.edge(e).copied().unwrap_or(0.0)).fold(f64::INFINITY, f64::min);
            // Not the far edge of a group: it would widen it.
            if least != f64::INFINITY && self.node(v).side != Some(reversed) {
                let x = xs[&v].max(least);
                xs.insert(v, x);
            }
        }
        align.keys().map(|v| (*v, xs[&root[v]])).collect()
    }

    /// `sep`: how far apart the middles of two neighbours are.
    fn apart(&self, v: Id, w: Id) -> f64 {
        let half = |v: Id| self.node(v).w / 2.0 + if self.is_dummy(v) { EDGE_SEP } else { self.node_sep } / 2.0;
        half(v) + half(w)
    }
}

/// The nodes, each after all that `first` says come before it.
fn after_all(g: &Graph<f64>, first: impl Fn(Id) -> Vec<Id>) -> Vec<Id> {
    let mut stack: Vec<Id> = g.nodes();
    let (mut seen, mut out) = (HashSet::new(), Vec::new());
    while let Some(v) = stack.pop() {
        if seen.insert(v) {
            stack.push(v);
            stack.extend(first(v));
        } else {
            out.push(v);
        }
    }
    out
}
