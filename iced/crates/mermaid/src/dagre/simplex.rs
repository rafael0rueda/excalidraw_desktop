//! Ranks: the network simplex method (`rank/network-simplex.js`,
//! `rank/feasible-tree.js`, `rank/util.js`), after Gansner et al., "A
//! Technique for Drawing Directed Graphs".

use super::Tie;
use crate::graph::{EdgeId, Graph, Id};
use std::collections::{HashMap, HashSet};

type Ties = Graph<Tie>;

#[derive(Clone, Copy, Default)]
struct Leaf {
    low: usize,
    lim: usize,
}

struct Tree {
    /// Its edges have no direction; the label is the cut value.
    t: Graph<f64>,
    leaves: HashMap<Id, Leaf>,
}

/// The rank of every node.
pub fn ranks(g: &Ties) -> HashMap<usize, f64> {
    let mut ranks = longest_path(g);
    let mut tree = feasible_tree(g, &mut ranks);
    tree.number();
    tree.cut(g);
    // It ends by itself; the limit is against a tie going round for ever.
    for _ in 0..10_000 {
        let Some(e) = tree.t.edges().into_iter().find(|e| tree.t.edge(*e).is_some_and(|cut| *cut < 0.0)) else { break };
        let Some(f) = tree.enter(g, &ranks, e) else { break };
        tree.t.remove_edge(e);
        tree.t.set_edge((f.0, f.1, 0), 0.0);
        tree.number();
        tree.cut(g);
        tree.rank(g, &mut ranks);
    }
    ranks.into_iter().map(|(v, r)| (v.i, r)).collect()
}

fn longest_path(g: &Ties) -> HashMap<Id, f64> {
    fn dfs(g: &Ties, v: Id, ranks: &mut HashMap<Id, f64>) -> f64 {
        if let Some(r) = ranks.get(&v) {
            return *r;
        }
        let mut rank = f64::INFINITY;
        for e in g.going(v) {
            rank = rank.min(dfs(g, e.1, ranks) - ties(g, e).ranks);
        }
        let rank = if rank == f64::INFINITY { 0.0 } else { rank };
        ranks.insert(v, rank);
        rank
    }
    let mut ranks = HashMap::new();
    for v in g.nodes() {
        if g.coming(v).is_empty() {
            dfs(g, v, &mut ranks);
        }
    }
    ranks
}

fn ties(g: &Ties, e: EdgeId) -> Tie {
    g.edge(e).copied().unwrap_or(Tie { weight: 0.0, ranks: 1.0 })
}

/// How much longer an edge is than it must be.
fn slack(g: &Ties, ranks: &HashMap<Id, f64>, e: EdgeId) -> f64 {
    ranks[&e.1] - ranks[&e.0] - ties(g, e).ranks
}

/// The first of those with the least slack.
fn tightest(g: &Ties, ranks: &HashMap<Id, f64>, among: impl Iterator<Item = EdgeId>) -> Option<EdgeId> {
    let mut best: Option<(f64, EdgeId)> = None;
    for e in among {
        let s = slack(g, ranks, e);
        if best.is_none_or(|(least, _)| s < least) {
            best = Some((s, e));
        }
    }
    best.map(|(_, e)| e)
}

/// A tree of edges as short as they can be, ranks moved until it holds all
/// the nodes.
fn feasible_tree(g: &Ties, ranks: &mut HashMap<Id, f64>) -> Tree {
    fn dfs(g: &Ties, ranks: &HashMap<Id, f64>, t: &mut Graph<f64>, v: Id) {
        for e in g.around(v) {
            let w = if e.0 == v { e.1 } else { e.0 };
            if !t.has(w) && slack(g, ranks, e) == 0.0 {
                t.set_edge((v, w, 0), 0.0);
                dfs(g, ranks, t, w);
            }
        }
    }
    let mut t = Graph::default();
    if let Some(first) = g.nodes().first() {
        t.add(*first);
    }
    loop {
        for v in t.nodes() {
            dfs(g, ranks, &mut t, v);
        }
        if t.count() >= g.count() {
            break;
        }
        let Some(e) = tightest(g, ranks, g.edges().into_iter().filter(|e| t.has(e.0) != t.has(e.1))) else { break };
        let by = if t.has(e.0) { slack(g, ranks, e) } else { -slack(g, ranks, e) };
        for v in t.nodes() {
            *ranks.get_mut(&v).expect("every node has a rank") += by;
        }
    }
    Tree { t, leaves: HashMap::new() }
}

impl Tree {
    fn edge(&self, v: Id, w: Id) -> Option<EdgeId> {
        [(v, w, 0), (w, v, 0)].into_iter().find(|e| self.t.edge(*e).is_some())
    }

    /// The tree walked from its first node: each with the one it was reached
    /// from, those above before those below, without calling itself, as a
    /// tree can be as deep as there are nodes.
    fn walk(&self) -> Vec<(Id, Option<Id>)> {
        let mut out = Vec::new();
        let mut stack: Vec<(Id, Option<Id>)> = self.t.nodes().first().map(|v| (*v, None)).into_iter().collect();
        while let Some((v, parent)) = stack.pop() {
            out.push((v, parent));
            let next = self.t.before(v).into_iter().chain(self.t.after(v)).filter(|w| Some(*w) != parent);
            stack.extend(next.map(|w| (w, Some(v))));
        }
        out
    }

    /// `initLowLimValues`: numbered from the leaves up, so that what is below
    /// a node has the numbers from its low to its lim.
    fn number(&mut self) {
        let walk = self.walk();
        self.leaves.clear();
        // Backwards, what is below a node comes right before it.
        let mut low: HashMap<Id, usize> = HashMap::new();
        for (i, (v, parent)) in walk.iter().rev().enumerate() {
            let lowest = low.get(v).copied().unwrap_or(i);
            self.leaves.insert(*v, Leaf { low: lowest, lim: i });
            if let Some(p) = parent {
                let l = low.entry(*p).or_insert(lowest);
                *l = (*l).min(lowest);
            }
        }
    }

    /// `initCutValues`, the leaves first.
    fn cut(&mut self, g: &Ties) {
        for (v, parent) in self.walk().into_iter().rev() {
            let Some(parent) = parent else { continue };
            // Whether the edge goes from the child to its parent.
            let (tail, tie) = match g.edge((v, parent, 0)) {
                Some(tie) => (true, *tie),
                None => (false, ties(g, (parent, v, 0))),
            };
            let mut cut = tie.weight;
            for e in g.around(v) {
                let out = e.0 == v;
                let other = if out { e.1 } else { e.0 };
                if other == parent {
                    continue;
                }
                let along = out == tail;
                let weight = ties(g, e).weight;
                cut += if along { weight } else { -weight };
                if let Some(value) = self.edge(v, other).and_then(|e| self.t.edge(e)) {
                    cut += if along { -value } else { *value };
                }
            }
            if let Some(e) = self.edge(v, parent) {
                self.t.set_edge(e, cut);
            }
        }
    }

    /// `enterEdge`: the edge to join the two halves by instead of `e`.
    fn enter(&self, g: &Ties, ranks: &HashMap<Id, f64>, e: EdgeId) -> Option<EdgeId> {
        let (v, w) = if g.edge((e.0, e.1, 0)).is_some() { (e.0, e.1) } else { (e.1, e.0) };
        let (v, w) = (self.leaves[&v], self.leaves[&w]);
        let flip = v.lim > w.lim;
        let tail = if flip { w } else { v };
        let below = |v: &Id| self.leaves.get(v).is_some_and(|l| tail.low <= l.lim && l.lim <= tail.lim);
        tightest(g, ranks, g.edges().into_iter().filter(|e| flip == below(&e.0) && flip != below(&e.1)))
    }

    /// `updateRanks`: every node as far from its parent as their edge says.
    fn rank(&self, g: &Ties, ranks: &mut HashMap<Id, f64>) {
        let mut seen = HashSet::new();
        for (v, parent) in self.walk() {
            let Some(parent) = parent.filter(|_| seen.insert(v)) else { continue };
            let by = match g.edge((v, parent, 0)) {
                Some(tie) => -tie.ranks,
                None => ties(g, (parent, v, 0)).ranks,
            };
            let at = ranks[&parent] + by;
            ranks.insert(v, at);
        }
    }
}
