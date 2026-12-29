//! A port of dagre (dagre-d3-es 7.0.14, MIT, see LICENSE-dagre.md), the
//! layout Mermaid uses: nodes in ranks, the ranks ordered so that few edges
//! cross, and every edge a line through the ranks between its ends.
//!
//! Function by function as there, with its passes in the same order, so that
//! a diagram comes out where Mermaid puts it. Left out: edge labels beside
//! the line (Mermaid's are on it), and the options Mermaid does not use.

use crate::graph::{EdgeId, Graph, Id};
use crate::{Direction, Point};
use std::collections::{BTreeMap, HashMap, HashSet};

mod order;
mod position;
mod simplex;

/// What is asked of an edge: how many ranks it spans at least, and the size
/// of its label.
#[derive(Clone, Copy, Debug, Default)]
pub struct Span {
    pub ranks: f64,
    pub label: [f64; 2],
}

/// Middle and size.
pub type Place = [f64; 4];

pub struct Laid {
    /// By node: groups are as large as what they hold.
    pub nodes: HashMap<usize, Place>,
    /// By edge label.
    /// And the middle of its label, if it has one.
    pub edges: HashMap<usize, (Vec<Point>, Option<Point>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dummy {
    Root,
    Proxy,
    Border,
    Edge,
    Label,
    SelfEdge,
}

#[derive(Clone, Debug, Default)]
struct Node {
    w: f64,
    h: f64,
    x: f64,
    y: f64,
    /// Between two ranks for the stand-in of a label, now and then.
    rank: Option<f64>,
    dummy: Option<Dummy>,
    /// A group's: its first and last ranks, and the nodes marking its edges.
    span: Option<(i64, i64)>,
    top: Option<Id>,
    bottom: Option<Id>,
    left: BTreeMap<i64, Id>,
    right: BTreeMap<i64, Id>,
    /// Marks the left (or else the right) edge of a group.
    side: Option<bool>,
    /// The edge a dummy node is of, and its label.
    edge: Option<(EdgeId, usize)>,
    selves: Vec<(EdgeId, usize)>,
}

#[derive(Clone, Debug, Default)]
struct Edge {
    weight: f64,
    ranks: f64,
    w: f64,
    h: f64,
    label_rank: Option<f64>,
    reversed: bool,
    nesting: bool,
    points: Vec<Point>,
    /// The middle of its label.
    at: Option<Point>,
}

const EDGE_SEP: f64 = 20.0;

struct Layout {
    g: Graph<usize>,
    nodes: Vec<Node>,
    /// Each node's place in its rank.
    order: Vec<usize>,
    edges: Vec<Edge>,
    rank_sep: f64,
    node_sep: f64,
    direction: Direction,
    /// How many ranks nesting made of one.
    factor: i64,
    chains: Vec<Id>,
}

/// Lays `input` out: its edges' labels are places in `spans`, its nodes ones
/// in `sizes`.
pub fn layout(input: &Graph<usize>, sizes: &[[f64; 2]], spans: &[Span], direction: Direction, node_sep: f64, rank_sep: f64) -> Laid {
    let mut l = Layout {
        g: Graph::default(),
        nodes: sizes.iter().map(|s| Node { w: s[0], h: s[1], ..Node::default() }).collect(),
        order: vec![0; sizes.len()],
        // `makeSpaceForEdgeLabels`: twice the ranks, half as far apart, so
        // that a label has one of its own.
        edges: spans.iter().map(|s| Edge { weight: 1.0, ranks: s.ranks * 2.0, w: s.label[0], h: s.label[1], ..Edge::default() }).collect(),
        rank_sep: rank_sep / 2.0,
        node_sep,
        direction,
        factor: 1,
        chains: Vec::new(),
    };
    for v in input.nodes() {
        l.g.add(v);
        l.g.set_parent(v, input.parent(v));
    }
    for e in input.edges() {
        l.g.set_edge(e, input.edge(e).copied().unwrap_or(0));
    }
    if l.g.count() > 0 {
        l.run();
    }
    let at = |v: &Id| [l.nodes[v.i].x, l.nodes[v.i].y, l.nodes[v.i].w, l.nodes[v.i].h];
    Laid {
        nodes: input.nodes().iter().map(|v| (v.i, at(v))).collect(),
        edges: input.edges().into_iter().filter_map(|e| input.edge(e)).map(|i| (*i, (std::mem::take(&mut l.edges[*i].points), l.edges[*i].at))).collect(),
    }
}

impl Layout {
    fn run(&mut self) {
        self.remove_self_edges();
        self.make_acyclic();
        let root = self.nest();
        self.rank();
        self.add_proxies();
        self.remove_empty_ranks();
        self.unnest(root);
        self.normalize_ranks();
        self.span_groups();
        self.remove_proxies();
        self.split_edges();
        self.parent_chains();
        self.add_sides();
        self.order();
        self.insert_self_edges();
        let sideways = matches!(self.direction, Direction::Right | Direction::Left);
        if sideways {
            self.turn();
        }
        self.position();
        self.position_self_edges();
        self.remove_borders();
        self.join_edges();
        if matches!(self.direction, Direction::Up | Direction::Left) {
            self.each_point(|p| p[1] = -p[1]);
        }
        if sideways {
            self.each_point(|p| p.swap(0, 1));
            self.turn();
        }
        self.translate();
        self.meet_nodes();
        for e in &mut self.edges {
            if e.reversed {
                e.points.reverse();
            }
        }
    }

    fn node(&self, v: Id) -> &Node {
        &self.nodes[v.i]
    }

    fn rank_of(&self, v: Id) -> f64 {
        self.nodes[v.i].rank.unwrap_or(0.0)
    }

    /// `addDummyNode`.
    fn dummy(&mut self, kind: Dummy, node: Node) -> Id {
        let v = Id::unnamed(self.nodes.len());
        self.nodes.push(Node { dummy: Some(kind), ..node });
        self.order.push(0);
        self.g.add(v);
        v
    }

    fn connect(&mut self, v: Id, w: Id, edge: Edge) {
        // A number of its own keeps it apart from the edges asked for.
        let i = self.edges.len();
        self.edges.push(edge);
        self.g.set_edge((v, w, i), i);
    }

    fn label(&self, e: EdgeId) -> usize {
        self.g.edge(e).copied().unwrap_or(0)
    }

    fn remove_self_edges(&mut self) {
        for e in self.g.edges() {
            if e.0 == e.1 {
                let label = self.label(e);
                self.nodes[e.0.i].selves.push((e, label));
                self.g.remove_edge(e);
            }
        }
    }

    /// `acyclic.run`, by depth-first search: an edge back is turned round.
    fn make_acyclic(&mut self) {
        fn dfs(g: &Graph<usize>, v: Id, seen: &mut HashSet<Id>, stack: &mut HashSet<Id>, back: &mut Vec<EdgeId>) {
            if !seen.insert(v) {
                return;
            }
            stack.insert(v);
            for e in g.going(v) {
                if stack.contains(&e.1) {
                    back.push(e);
                } else {
                    dfs(g, e.1, seen, stack, back);
                }
            }
            stack.remove(&v);
        }
        let (mut seen, mut stack, mut back) = (HashSet::new(), HashSet::new(), Vec::new());
        for v in self.g.nodes() {
            dfs(&self.g, v, &mut seen, &mut stack, &mut back);
        }
        for e in back {
            if let Some(label) = self.g.remove_edge(e) {
                self.edges[label].reversed = true;
                // Its name stays its own: no other edge has this label.
                self.g.set_edge((e.1, e.0, usize::MAX - label), label);
            }
        }
    }

    /// `nestingGraph.run`: a top and a bottom for every group, held apart
    /// from what is within it, and all held together by a root.
    fn nest(&mut self) -> Id {
        fn depths(g: &Graph<usize>, v: Id, depth: i64, out: &mut HashMap<Id, i64>) {
            for c in g.children(v) {
                depths(g, c, depth + 1, out);
            }
            out.insert(v, depth);
        }
        let root = self.dummy(Dummy::Root, Node::default());
        let mut depth = HashMap::new();
        for v in self.g.top() {
            depths(&self.g, v, 1, &mut depth);
        }
        let height = depth.values().max().copied().unwrap_or(1) - 1;
        self.factor = 2 * height + 1;
        let mut weight = 1.0;
        for e in self.g.edges() {
            let label = self.label(e);
            self.edges[label].ranks *= self.factor as f64;
            weight += self.edges[label].weight;
        }
        for v in self.g.top() {
            self.nest_in(root, weight, height, &depth, v);
        }
        root
    }

    fn nest_in(&mut self, root: Id, weight: f64, height: i64, depth: &HashMap<Id, i64>, v: Id) {
        let children = self.g.children(v);
        if children.is_empty() {
            if v != root {
                self.connect(root, v, Edge { ranks: self.factor as f64, ..Edge::default() });
            }
            return;
        }
        let top = self.dummy(Dummy::Border, Node::default());
        let bottom = self.dummy(Dummy::Border, Node::default());
        self.g.set_parent(top, Some(v));
        self.nodes[v.i].top = Some(top);
        self.g.set_parent(bottom, Some(v));
        self.nodes[v.i].bottom = Some(bottom);
        let deep = depth.get(&v).copied().unwrap_or(0);
        for c in children {
            self.nest_in(root, weight, height, depth, c);
            let (first, last) = (self.node(c).top.unwrap_or(c), self.node(c).bottom.unwrap_or(c));
            let weight = if self.node(c).top.is_some() { weight } else { 2.0 * weight };
            let ranks = if first == last { height - deep + 1 } else { 1 } as f64;
            self.connect(top, first, Edge { weight, ranks, nesting: true, ..Edge::default() });
            self.connect(last, bottom, Edge { weight, ranks, nesting: true, ..Edge::default() });
        }
        if self.g.parent(v).is_none() {
            self.connect(root, top, Edge { ranks: (height + deep) as f64, ..Edge::default() });
        }
    }

    fn unnest(&mut self, root: Id) {
        self.g.remove(root);
        for e in self.g.edges() {
            if self.edges[self.label(e)].nesting {
                self.g.remove_edge(e);
            }
        }
    }

    /// The groups left out, and what is known of an edge.
    fn flat(&self) -> Graph<usize> {
        let mut flat = Graph::default();
        for v in self.g.nodes() {
            if !self.g.is_group(v) {
                flat.add(v);
            }
        }
        for e in self.g.edges() {
            flat.set_edge(e, self.label(e));
        }
        flat
    }

    fn rank(&mut self) {
        // `simplify`: one edge between two nodes, as heavy as all of them.
        let flat = self.flat();
        let mut g: Graph<Tie> = Graph::default();
        for v in flat.nodes() {
            g.add(v);
        }
        for e in flat.edges() {
            let Edge { weight, ranks, .. } = self.edges[self.label(e)];
            let e = (e.0, e.1, 0);
            let had = g.edge(e).copied().unwrap_or(Tie { weight: 0.0, ranks: 1.0 });
            g.set_edge(e, Tie { weight: had.weight + weight, ranks: had.ranks.max(ranks) });
        }
        for (v, rank) in simplex::ranks(&g) {
            self.nodes[v].rank = Some(rank);
        }
    }

    /// A stand-in for each edge label, for its rank not to be taken away.
    fn add_proxies(&mut self) {
        for e in self.g.edges() {
            let label = self.label(e);
            if self.edges[label].w != 0.0 && self.edges[label].h != 0.0 {
                let (v, w) = (self.rank_of(e.0), self.rank_of(e.1));
                self.dummy(Dummy::Proxy, Node { rank: Some((w - v) / 2.0 + v), edge: Some((e, label)), ..Node::default() });
            }
        }
    }

    fn remove_proxies(&mut self) {
        for v in self.g.nodes() {
            if let Node { dummy: Some(Dummy::Proxy), rank, edge: Some((_, label)), .. } = self.nodes[v.i] {
                self.edges[label].label_rank = rank;
                self.g.remove(v);
            }
        }
    }

    fn lowest(&self) -> f64 {
        self.g.nodes().iter().filter_map(|v| self.node(*v).rank).fold(f64::INFINITY, f64::min)
    }

    /// The ranks nesting added and nothing used.
    fn remove_empty_ranks(&mut self) {
        let low = self.lowest();
        let mut layers: BTreeMap<i64, Vec<Id>> = BTreeMap::new();
        for v in self.g.nodes() {
            // One between two ranks is on none.
            if let Some(r) = self.node(v).rank.map(|r| r - low).filter(|r| r.fract() == 0.0) {
                layers.entry(r as i64).or_default().push(v);
            }
        }
        let mut shift = 0.0;
        for i in 0..=layers.keys().last().copied().unwrap_or(0) {
            match layers.get(&i) {
                None if i % self.factor != 0 => shift -= 1.0,
                None => {}
                Some(layer) => {
                    for v in layer {
                        if let Some(r) = &mut self.nodes[v.i].rank {
                            *r += shift;
                        }
                    }
                }
            }
        }
    }

    fn normalize_ranks(&mut self) {
        let low = self.lowest();
        for v in self.g.nodes() {
            if let Some(r) = &mut self.nodes[v.i].rank {
                *r -= low;
            }
        }
    }

    fn span_groups(&mut self) {
        for v in self.g.nodes() {
            if let (Some(top), Some(bottom)) = (self.node(v).top, self.node(v).bottom) {
                self.nodes[v.i].span = Some((self.rank_of(top) as i64, self.rank_of(bottom) as i64));
            }
        }
    }

    /// `normalize.run`: an edge over several ranks is a chain of short ones.
    fn split_edges(&mut self) {
        for e in self.g.edges() {
            let (from, to) = (self.rank_of(e.0), self.rank_of(e.1));
            if to == from + 1.0 {
                continue;
            }
            let Some(label) = self.g.remove_edge(e) else { continue };
            let Edge { weight, label_rank, w, h, .. } = self.edges[label];
            let mut v = e.0;
            let mut rank = from + 1.0;
            while rank < to {
                let on = label_rank == Some(rank);
                let (kind, w, h) = if on { (Dummy::Label, w, h) } else { (Dummy::Edge, 0.0, 0.0) };
                let d = self.dummy(kind, Node { w, h, rank: Some(rank), edge: Some((e, label)), ..Node::default() });
                self.connect(v, d, Edge { weight, ..Edge::default() });
                if v == e.0 {
                    self.chains.push(d);
                }
                v = d;
                rank += 1.0;
            }
            self.connect(v, e.1, Edge { weight, ..Edge::default() });
        }
    }

    /// `normalize.undo`: the chain is the edge's points.
    fn join_edges(&mut self) {
        for mut v in std::mem::take(&mut self.chains) {
            let Some((e, label)) = self.node(v).edge else { continue };
            self.g.set_edge(e, label);
            while self.node(v).dummy.is_some() {
                let next = self.g.after(v).first().copied();
                self.g.remove(v);
                let p = [self.node(v).x, self.node(v).y];
                self.edges[label].points.push(p);
                if self.node(v).dummy == Some(Dummy::Label) {
                    self.edges[label].at = Some(p);
                }
                let Some(next) = next else { break };
                v = next;
            }
        }
    }

    /// `parentDummyChains`: an edge's dummy nodes belong to the groups it
    /// passes through.
    fn parent_chains(&mut self) {
        fn dfs(g: &Graph<usize>, v: Id, next: &mut usize, out: &mut HashMap<Id, (usize, usize)>) {
            let low = *next;
            for c in g.children(v) {
                dfs(g, c, next, out);
            }
            out.insert(v, (low, *next));
            *next += 1;
        }
        let (mut next, mut order) = (0, HashMap::new());
        for v in self.g.top() {
            dfs(&self.g, v, &mut next, &mut order);
        }
        for mut v in self.chains.clone() {
            let Some(((from, to, _), _)) = self.node(v).edge else { continue };
            let (path, shared) = self.path(&order, from, to);
            let mut i = 0;
            let mut up = true;
            while v != to {
                let rank = self.rank_of(v);
                let span = |p: Option<Id>| p.and_then(|p| self.node(p).span).unwrap_or((0, 0));
                if up {
                    while path[i] != shared && (span(path[i]).1 as f64) < rank {
                        i += 1;
                    }
                    if path[i] == shared {
                        up = false;
                    }
                }
                if !up {
                    while i + 1 < path.len() && span(path[i + 1]).0 as f64 <= rank {
                        i += 1;
                    }
                }
                self.g.set_parent(v, path[i]);
                let Some(next) = self.g.after(v).first().copied() else { break };
                v = next;
            }
        }
    }

    /// `findPath`: the groups from one node up to the one both are in, and
    /// down to the other.
    fn path(&self, order: &HashMap<Id, (usize, usize)>, v: Id, w: Id) -> (Vec<Option<Id>>, Option<Id>) {
        let at = |v: Id| order.get(&v).copied().unwrap_or((0, 0));
        let (low, high) = (at(v).0.min(at(w).0), at(v).1.max(at(w).1));
        let mut path = Vec::new();
        let mut parent = Some(v);
        loop {
            parent = parent.and_then(|p| self.g.parent(p));
            path.push(parent);
            match parent {
                Some(p) if at(p).0 > low || high > at(p).1 => {}
                _ => break,
            }
        }
        let shared = parent;
        let mut down = Vec::new();
        let mut parent = self.g.parent(w);
        while parent != shared && parent.is_some() {
            down.push(parent);
            parent = parent.and_then(|p| self.g.parent(p));
        }
        down.reverse();
        path.extend(down);
        (path, shared)
    }

    /// `addBorderSegments`: a group's left and right edges, on every rank.
    fn add_sides(&mut self) {
        fn dfs(l: &mut Layout, v: Id) {
            for c in l.g.children(v) {
                dfs(l, c);
            }
            let Some((first, last)) = l.node(v).span else { return };
            for rank in first..=last {
                for left in [true, false] {
                    let d = l.dummy(Dummy::Border, Node { rank: Some(rank as f64), side: Some(left), ..Node::default() });
                    let side = if left { &mut l.nodes[v.i].left } else { &mut l.nodes[v.i].right };
                    let above = side.get(&(rank - 1)).copied();
                    side.insert(rank, d);
                    l.g.set_parent(d, Some(v));
                    if let Some(above) = above {
                        l.connect(above, d, Edge { weight: 1.0, ..Edge::default() });
                    }
                }
            }
        }
        for v in self.g.top() {
            dfs(self, v);
        }
    }

    /// `buildLayerMatrix`: the ranks, each in its order.
    fn layers(&self) -> Vec<Vec<Id>> {
        let mut layers: Vec<Vec<(usize, Id)>> = Vec::new();
        for v in self.g.nodes() {
            if let Some(r) = self.node(v).rank {
                let r = r as usize;
                if layers.len() <= r {
                    layers.resize(r + 1, Vec::new());
                }
                layers[r].push((self.order[v.i], v));
            }
        }
        layers
            .into_iter()
            .map(|mut l| {
                l.sort_by_key(|(o, _)| *o);
                l.into_iter().map(|(_, v)| v).collect()
            })
            .collect()
    }

    /// Room for self-edges, to the right of their nodes.
    fn insert_self_edges(&mut self) {
        for layer in self.layers() {
            let mut shift = 0;
            for (i, v) in layer.into_iter().enumerate() {
                self.order[v.i] = i + shift;
                for (e, label) in std::mem::take(&mut self.nodes[v.i].selves) {
                    let Edge { w, h, .. } = self.edges[label];
                    let rank = self.node(v).rank;
                    let d = self.dummy(Dummy::SelfEdge, Node { w, h, rank, edge: Some((e, label)), ..Node::default() });
                    shift += 1;
                    self.order[d.i] = i + shift;
                }
            }
        }
    }

    fn position_self_edges(&mut self) {
        for v in self.g.nodes() {
            if let Node { dummy: Some(Dummy::SelfEdge), edge: Some((e, label)), x: to, y: at, .. } = self.nodes[v.i] {
                let n = self.node(e.0);
                let (x, y, dy) = (n.x + n.w / 2.0, n.y, n.h / 2.0);
                let dx = to - x;
                self.g.set_edge(e, label);
                self.g.remove(v);
                let edge = &mut self.edges[label];
                edge.points = [(2.0 / 3.0, -dy), (5.0 / 6.0, -dy), (1.0, 0.0), (5.0 / 6.0, dy), (2.0 / 3.0, dy)].iter().map(|(t, dy)| [x + t * dx, y + dy]).collect();
                edge.at = Some([to, at]);
            }
        }
    }

    /// `removeBorderNodes`: a group is as large as its edges are apart.
    fn remove_borders(&mut self) {
        for v in self.g.nodes() {
            let n = self.node(v);
            let (Some(t), Some(b), Some((_, l)), Some((_, r))) = (n.top, n.bottom, n.left.last_key_value(), n.right.last_key_value()) else { continue };
            let (top, bottom, left, right) = (self.node(t).y, self.node(b).y, self.node(*l).x, self.node(*r).x);
            let (w, h) = ((right - left).abs(), (bottom - top).abs());
            let n = &mut self.nodes[v.i];
            (n.w, n.h, n.x, n.y) = (w, h, left + w / 2.0, top + h / 2.0);
        }
        for v in self.g.nodes() {
            if self.node(v).dummy == Some(Dummy::Border) {
                self.g.remove(v);
            }
        }
    }

    /// Widths for heights: the ranks go across.
    fn turn(&mut self) {
        for n in &mut self.nodes {
            std::mem::swap(&mut n.w, &mut n.h);
        }
        for e in &mut self.edges {
            std::mem::swap(&mut e.w, &mut e.h);
        }
    }

    fn each_point(&mut self, change: impl Fn(&mut Point)) {
        for n in &mut self.nodes {
            let mut p = [n.x, n.y];
            change(&mut p);
            [n.x, n.y] = p;
        }
        for e in &mut self.edges {
            e.points.iter_mut().chain(&mut e.at).for_each(&change);
        }
    }

    /// `translateGraph`: from the origin on.
    fn translate(&mut self) {
        let mut low = [f64::INFINITY; 2];
        let mut reach = |p: Point, w: f64, h: f64| low = [low[0].min(p[0] - w / 2.0), low[1].min(p[1] - h / 2.0)];
        for v in self.g.nodes() {
            let n = self.node(v);
            reach([n.x, n.y], n.w, n.h);
        }
        for e in self.g.edges() {
            let e = &self.edges[self.label(e)];
            if let Some(at) = e.at {
                reach(at, e.w, e.h);
            }
        }
        self.each_point(|p| *p = [p[0] - low[0], p[1] - low[1]]);
    }

    /// `assignNodeIntersects`: an edge starts and ends on its nodes' boxes.
    fn meet_nodes(&mut self) {
        for e in self.g.edges() {
            let label = self.label(e);
            let place = |v: Id| [self.node(v).x, self.node(v).y, self.node(v).w, self.node(v).h];
            let (from, to) = (place(e.0), place(e.1));
            let points = &mut self.edges[label].points;
            let first = points.first().copied().unwrap_or([to[0], to[1]]);
            let last = points.last().copied().unwrap_or([from[0], from[1]]);
            points.insert(0, meet_box(from, first));
            points.push(meet_box(to, last));
        }
    }
}

/// `intersectRect`: where the line from the middle of a box to `p` leaves it.
pub fn meet_box(b: Place, p: Point) -> Point {
    let [x, y, w, h] = b;
    let (dx, dy, w, h) = (p[0] - x, p[1] - y, w / 2.0, h / 2.0);
    if dx == 0.0 && dy == 0.0 {
        return [x, y];
    }
    if dy.abs() * w > dx.abs() * h {
        let h = if dy < 0.0 { -h } else { h };
        [x + h * dx / dy, y + h]
    } else {
        let w = if dx < 0.0 { -w } else { w };
        [x + w, y + w * dy / dx]
    }
}

#[derive(Clone, Copy, Debug)]
struct Tie {
    weight: f64,
    ranks: f64,
}
