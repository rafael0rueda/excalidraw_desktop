//! Subgraphs, as Mermaid lays them out (`mermaid-graphlib.js` and the dagre
//! renderer around it): one that nothing outside is joined to by its inside
//! is laid out by itself, in its own direction, and is then a box in the
//! whole; the others are laid out with the whole.

use crate::dagre::{self, meet_box, Place, Span};
use crate::graph::{EdgeId, Graph, Id};
use crate::{Chart, Direction, Kind, Outline, Plan, Point, Route, Sizes};
use std::collections::{HashMap, HashSet};

/// More, between the ranks of one laid out by itself.
const MORE_SEP: f64 = 25.0;
/// Around a subgraph's title.
const TITLE_PADDING: f64 = 8.0;

/// The part of a loop from a node to itself: there is a node on each side of
/// its label.
#[derive(Clone, Copy, Debug)]
struct Loop {
    edge: usize,
    part: usize,
}

#[derive(Clone, Debug, Default)]
struct Cluster {
    /// The node within it that edges to it are given.
    anchor: Option<Id>,
    /// Whether an edge joins what is in it to what is not.
    joined: bool,
}

struct Layout<'a> {
    chart: &'a Chart,
    sizes: &'a Sizes,
    clusters: HashMap<Id, Cluster>,
    within: HashMap<Id, HashSet<Id>>,
    /// Those laid out by themselves: what is in them.
    apart: HashMap<usize, (Graph<usize>, Direction)>,
    /// The edges as they were given: ends that are subgraphs.
    from_cluster: HashMap<usize, usize>,
    to_cluster: HashMap<usize, usize>,
    loops: HashMap<usize, Loop>,
    /// By node, those of loops included.
    places: Vec<Place>,
    routes: Vec<Route>,
    /// By edge label.
    spans: Vec<Span>,
}

impl Chart {
    /// Where everything goes, things being this large.
    pub fn layout(&self, sizes: &Sizes) -> Plan {
        let n = self.nodes.len();
        let loops: Vec<usize> = (0..self.edges.len()).filter(|i| self.edges[*i].from == self.edges[*i].to).collect();
        let ids: Vec<Id> = self.nodes.iter().enumerate().map(|(i, v)| Id::new(i, &v.id)).collect();
        let mut g: Graph<usize> = Graph::default();
        // A flowchart's subgraphs first, the last one written first of all.
        let flow = self.kind == Kind::Flowchart;
        for i in (0..n).rev().filter(|i| flow && self.nodes[*i].subgraph).chain((0..n).filter(|i| !flow || !self.nodes[*i].subgraph)) {
            g.add(ids[i]);
            if let Some(p) = self.nodes[i].parent {
                g.set_parent(ids[i], Some(ids[p]));
            }
        }
        let mut l = Layout {
            chart: self,
            sizes,
            clusters: HashMap::new(),
            within: HashMap::new(),
            apart: HashMap::new(),
            from_cluster: HashMap::new(),
            to_cluster: HashMap::new(),
            loops: HashMap::new(),
            places: vec![[0.0; 4]; n + 2 * loops.len()],
            routes: vec![Route::default(); self.edges.len()],
            spans: self.edges.iter().zip(&sizes.edges).map(|(e, s)| Span { ranks: e.length.clamp(1, 10) as f64, label: *s }).collect(),
        };
        for (i, e) in self.edges.iter().enumerate() {
            if e.from != e.to {
                g.set_edge((ids[e.from], ids[e.to], i), i);
                continue;
            }
            // Out to one small node, on to another, and back.
            let k = n + 2 * l.loops.len() / 3;
            let (v, one, two) = (ids[e.from], Id::unnamed(k), Id::unnamed(k + 1));
            for w in [one, two] {
                g.set_parent(w, g.parent(v));
            }
            for (part, (a, b)) in [(v, one), (one, two), (two, v)].into_iter().enumerate() {
                let label = l.spans.len();
                l.spans.push(Span { ranks: l.spans[i].ranks, label: if part == 1 { sizes.edges[i] } else { [0.0; 2] } });
                l.loops.insert(label, Loop { edge: i, part });
                g.set_edge((a, b, label), label);
            }
        }
        l.adjust(&mut g);
        l.extract(&mut g, self.direction, 0);
        l.place(&mut g, self.direction, sizes.apart[1], None);
        l.places.truncate(n);
        for i in 0..self.edges.len() {
            if l.routes[i].points.len() < 2 {
                l.routes[i] = l.straight(i);
            }
        }
        Plan { nodes: l.places, edges: l.routes }
    }
}

fn descendants(g: &Graph<usize>, v: Id, out: &mut HashSet<Id>) {
    for c in g.children(v) {
        out.insert(c);
        descendants(g, c, out);
    }
}

/// `findCommonEdges`: whether both are joined to the same node.
fn share_edges(g: &Graph<usize>, a: Id, b: Id) -> bool {
    let edges = g.edges();
    edges.iter().filter(|e| e.0 == a || e.1 == a).any(|e| {
        let moved = (if e.0 == a { b } else { e.0 }, e.1);
        edges.iter().any(|f| (f.0 == b || f.1 == b) && (f.0, f.1) == moved)
    })
}

/// `findNonClusterChild`: a node within `v`, better one that has no edges in
/// common with it.
fn anchor(g: &Graph<usize>, v: Id, cluster: Id) -> Option<Id> {
    let children = g.children(v);
    if children.is_empty() {
        return Some(v);
    }
    let mut reserve = None;
    for c in children {
        if let Some(a) = anchor(g, c, cluster) {
            if !share_edges(g, cluster, a) {
                return Some(a);
            }
            reserve = Some(a);
        }
    }
    reserve
}

impl Layout<'_> {
    fn is_within(&self, v: Id, cluster: Id) -> bool {
        self.within.get(&cluster).is_some_and(|w| w.contains(&v))
    }

    fn joined(&self, v: Id) -> bool {
        self.clusters.get(&v).is_some_and(|c| c.joined)
    }

    /// `isNodeInExtractableCluster`: in one below `root` laid out by itself.
    fn is_apart(&self, g: &Graph<usize>, v: Id, root: Id) -> bool {
        let mut parent = g.parent(v);
        while let Some(p) = parent.filter(|p| *p != root) {
            if self.clusters.contains_key(&p) && !self.joined(p) {
                return true;
            }
            parent = g.parent(p);
        }
        false
    }

    /// `adjustClustersAndEdges`: which subgraphs are joined to the rest, and
    /// edges to those moved to a node in them.
    fn adjust(&mut self, g: &mut Graph<usize>) {
        let groups: Vec<Id> = g.nodes().into_iter().filter(|v| g.is_group(*v)).collect();
        for v in &groups {
            let mut within = HashSet::new();
            descendants(g, *v, &mut within);
            self.within.insert(*v, within);
            self.clusters.insert(*v, Cluster { anchor: anchor(g, *v, *v), joined: false });
        }
        for v in &groups {
            let joined = g.edges().iter().any(|e| self.is_within(e.0, *v) != self.is_within(e.1, *v));
            if let Some(c) = self.clusters.get_mut(v) {
                c.joined = joined;
            }
        }
        for v in &groups {
            let Some(inner) = self.clusters.get(v).and_then(|c| c.anchor) else { continue };
            let parent = g.parent(inner);
            let mut to = None;
            if let Some(p) = parent.filter(|p| p != v && self.clusters.contains_key(p) && !self.joined(*p)) {
                to = Some(p);
            }
            if self.joined(*v) && g.edges().iter().any(|e| e.0 == *v) && self.is_apart(g, inner, *v) {
                to = self.safe_anchor(g, *v, parent).or(to);
            }
            if let (Some(to), Some(c)) = (to, self.clusters.get_mut(v)) {
                c.anchor = Some(to);
            }
        }
        for e in g.edges() {
            if !self.clusters.contains_key(&e.0) && !self.clusters.contains_key(&e.1) {
                continue;
            }
            let end = |v: Id| self.clusters.get(&v).filter(|c| c.joined).and_then(|c| c.anchor).unwrap_or(v);
            let (v, w) = (end(e.0), end(e.1));
            let Some(label) = g.remove_edge(e) else { continue };
            for (old, new, ends) in [(e.0, v, &mut self.from_cluster), (e.1, w, &mut self.to_cluster)] {
                if old != new {
                    ends.insert(label, old.i);
                    if let Some(c) = g.parent(new).and_then(|p| self.clusters.get_mut(&p)) {
                        c.joined = true;
                    }
                }
            }
            g.set_edge((v, w, e.2), label);
        }
    }

    /// `findSafeAnchorNode`.
    fn safe_anchor(&self, g: &Graph<usize>, cluster: Id, not_in: Option<Id>) -> Option<Id> {
        g.children(cluster)
            .into_iter()
            .filter(|c| not_in.is_none_or(|n| *c != n && !self.is_within(*c, n)))
            .filter_map(|c| anchor(g, c, cluster))
            .find(|a| !self.is_apart(g, *a, cluster))
    }

    /// `extractor`: each subgraph joined to nothing goes in a graph of its
    /// own, and is a plain node here.
    fn extract(&mut self, g: &mut Graph<usize>, direction: Direction, depth: usize) {
        if depth > 10 {
            return;
        }
        for v in g.nodes() {
            if !self.clusters.contains_key(&v) || self.joined(v) || !g.is_group(v) {
                continue;
            }
            let own = self.chart.nodes.get(v.i).and_then(|n| n.direction);
            let own = own.unwrap_or(if direction == Direction::Down { Direction::Right } else { Direction::Down });
            let mut inner = Graph::default();
            self.copy(v, g, &mut inner, v);
            self.extract(&mut inner, own, depth + 1);
            self.apart.insert(v.i, (inner, own));
        }
    }

    fn copy(&self, cluster: Id, g: &mut Graph<usize>, to: &mut Graph<usize>, root: Id) {
        let mut nodes = g.children(cluster);
        if cluster != root {
            nodes.push(cluster);
        }
        for v in nodes {
            if g.is_group(v) {
                self.copy(v, g, to, root);
                continue;
            }
            to.add(v);
            let parent = g.parent(v);
            if parent != Some(root) {
                to.set_parent(v, parent);
            }
            if cluster != root && v != cluster {
                to.set_parent(v, Some(cluster));
            }
            let inside = |e: &EdgeId| e.0 != root && e.1 != root && (self.is_within(e.0, root) || self.is_within(e.1, root));
            for e in g.edges().into_iter().filter(inside) {
                if let Some(label) = g.edge(e) {
                    to.set_edge(e, *label);
                }
            }
            g.remove(v);
        }
    }

    /// The box of a subgraph: wide enough for its title.
    fn titled(&self, v: usize, mut place: Place) -> Place {
        if let Some(title) = self.sizes.nodes.get(v) {
            place[2] = place[2].max(title[0] + TITLE_PADDING);
        }
        place
    }

    /// Lays `g` out, after those apart within it. What is in it, by node and
    /// by edge, and how far it reaches.
    fn place(&mut self, g: &mut Graph<usize>, direction: Direction, rank_sep: f64, root: Option<Id>) -> (Vec<usize>, Vec<usize>, Place) {
        if let Some(root) = root {
            for v in g.nodes() {
                g.add(root);
                if g.parent(v).is_none() && v != root {
                    g.set_parent(v, Some(root));
                }
            }
        }
        let mut sizes = vec![[0.1; 2]; self.places.len()];
        sizes[..self.sizes.nodes.len()].copy_from_slice(&self.sizes.nodes);
        let mut inner = HashMap::new();
        for v in g.nodes() {
            if let Some((mut within, own)) = self.apart.remove(&v.i) {
                let placed = self.place(&mut within, own, rank_sep + MORE_SEP, Some(v));
                sizes[v.i] = [placed.2[2], placed.2[3]];
                inner.insert(v.i, placed);
            }
        }
        let laid = dagre::layout(g, &sizes, &self.spans, direction, self.sizes.apart[0], rank_sep);
        let (mut nodes, mut edges) = (Vec::new(), Vec::new());
        for v in g.nodes() {
            let mut at = laid.nodes[&v.i];
            if let Some((in_nodes, in_edges, reach)) = inner.remove(&v.i) {
                // It keeps its own box, moved with the rest.
                let by = [at[0] - reach[0], at[1] - reach[1]];
                for i in &in_nodes {
                    self.places[*i][0] += by[0];
                    self.places[*i][1] += by[1];
                }
                for i in &in_edges {
                    let r = &mut self.routes[*i];
                    r.points.iter_mut().chain(&mut r.label).for_each(|p| *p = [p[0] + by[0], p[1] + by[1]]);
                }
                // The subgraph is one of its own nodes.
                nodes.extend(in_nodes);
                edges.extend(in_edges);
                continue;
            }
            nodes.push(v.i);
            if g.is_group(v) {
                at = self.titled(v.i, at);
            }
            self.places[v.i] = at;
        }
        let mut loops: HashMap<usize, [Vec<Point>; 3]> = HashMap::new();
        for e in g.edges() {
            let Some(label) = g.edge(e).copied() else { continue };
            let (points, at) = laid.edges.get(&label).cloned().unwrap_or_default();
            if let Some(Loop { edge, part }) = self.loops.get(&label) {
                loops.entry(*edge).or_default()[*part] = points;
                if *part == 1 {
                    edges.push(*edge);
                }
                continue;
            }
            self.routes[label] = Route { points: self.route(label, e, points), label: at.filter(|_| self.spans[label].label != [0.0; 2]) };
            edges.push(label);
        }
        for (edge, parts) in loops {
            self.routes[edge] = self.loop_route(edge, &parts, direction);
        }
        let reach = self.reach(&nodes, &edges);
        (nodes, edges, reach)
    }

    /// The box around all of these.
    fn reach(&self, nodes: &[usize], edges: &[usize]) -> Place {
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        let mut add = |p: Point, w: f64, h: f64| b = [b[0].min(p[0] - w / 2.0), b[1].min(p[1] - h / 2.0), b[2].max(p[0] + w / 2.0), b[3].max(p[1] + h / 2.0)];
        // Those of loops are nowhere to be seen.
        for i in nodes.iter().filter(|i| **i < self.chart.nodes.len()) {
            let [x, y, w, h] = self.places[*i];
            add([x, y], w, h);
        }
        for i in edges {
            let r = &self.routes[*i];
            r.points.iter().for_each(|p| add(*p, 0.0, 0.0));
            if let Some(at) = r.label {
                let [w, h] = self.sizes.edges[*i];
                add(at, w, h);
            }
        }
        if b[0] > b[2] {
            return [0.0; 4];
        }
        [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0, b[2] - b[0], b[3] - b[1]]
    }

    /// `insertEdge`: from outline to outline, or cut where it comes into a
    /// subgraph it is to.
    fn route(&self, label: usize, e: EdgeId, all: Vec<Point>) -> Vec<Point> {
        let mut points = all[1..all.len().max(2) - 1].to_vec();
        if let (Some(first), Some(last)) = (points.first().copied(), points.last().copied()) {
            points.insert(0, self.meet(e.0.i, first));
            points.push(self.meet(e.1.i, last));
        }
        if let Some(c) = self.to_cluster.get(&label) {
            points = cut(&all, self.places[*c]);
        }
        if let Some(c) = self.from_cluster.get(&label) {
            points.reverse();
            points = cut(&points, self.places[*c]);
            points.reverse();
        }
        points
    }

    /// An edge cut to nothing: from a subgraph to what is in it, which
    /// Mermaid does not draw either. Straight in from the side here.
    fn straight(&self, edge: usize) -> Route {
        let (a, b) = (self.chart.edges[edge].from, self.chart.edges[edge].to);
        let (pa, pb) = (self.places[a], self.places[b]);
        let left = |p: Place, y: f64| [p[0] - p[2] / 2.0, y];
        let holds = |a: usize, b: usize| std::iter::successors(self.chart.nodes[b].parent, |p| self.chart.nodes[*p].parent).any(|p| p == a);
        let (from, to) = if holds(a, b) {
            (left(pa, pb[1]), left(pb, pb[1]))
        } else if holds(b, a) {
            (left(pa, pa[1]), left(pb, pa[1]))
        } else {
            (self.meet(a, [pb[0], pb[1]]), self.meet(b, [pa[0], pa[1]]))
        };
        let label = (self.sizes.edges[edge] != [0.0; 2]).then(|| [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0]);
        Route { points: vec![from, to], label }
    }

    /// Where the line from the middle of a node to `p` leaves it.
    fn meet(&self, v: usize, p: Point) -> Point {
        let b @ [x, y, w, h] = self.places[v];
        let (dx, dy, rx, ry) = (p[0] - x, p[1] - y, w / 2.0, h / 2.0);
        let away = match self.sizes.outlines.get(v) {
            Some(Outline::Ellipse) => (dx / rx).hypot(dy / ry),
            Some(Outline::Diamond) => (dx / rx).abs() + (dy / ry).abs(),
            _ => return meet_box(b, p),
        };
        if away > 0.0 && away.is_finite() {
            [x + dx / away, y + dy / away]
        } else {
            [x, y]
        }
    }

    /// `getSelfLoopPoints`: a loop on the side the layout made room at.
    fn loop_route(&self, edge: usize, parts: &[Vec<Point>; 3], direction: Direction) -> Route {
        let v = self.chart.edges[edge].from;
        let [x, y, w, h] = self.places[v];
        let label = self.sizes.edges[edge];
        // The first ends at one of the small nodes, the last starts at the
        // other.
        let ends: Vec<Point> = parts[0].last().into_iter().chain(parts[2].first()).copied().collect();
        let n = ends.len().max(1) as f64;
        let to = ends.iter().fold([0.0, 0.0], |a, p| [a[0] + p[0] / n, a[1] + p[1] / n]);
        let (dx, dy) = (to[0] - x, to[1] - y);
        let side = if dx.abs() > dy.abs() {
            [dx.signum(), 0.0]
        } else if dy != 0.0 {
            [0.0, dy.signum()]
        } else {
            match direction {
                Direction::Down => [0.0, -1.0],
                Direction::Up => [0.0, 1.0],
                Direction::Right => [1.0, 0.0],
                Direction::Left => [-1.0, 0.0],
            }
        };
        let span = label[0].max(w * 0.35).clamp(36.0, (w * 0.8).clamp(36.0, 100.0)) / 2.0;
        // Further out than Mermaid's, whose label hides it.
        let depth = (w.min(h) * 0.45).clamp(24.0, 48.0) + (side[0] * label[0]).abs().max((side[1] * label[1]).abs()) / 2.0;
        // Out along `side`, across it by the span.
        let at = |out: f64, across: f64| [x + side[0] * (w / 2.0 + out) + side[1].abs() * across, y + side[1] * (h / 2.0 + out) + side[0].abs() * across];
        let (a, b) = (at(depth, -span), at(depth, span));
        let points = vec![self.meet(v, a), a, b, self.meet(v, b)];
        Route { points, label: (label != [0.0; 2]).then(|| at(depth, 0.0)) }
    }
}

/// `cutPathAtIntersect`: up to where it first comes into `b`.
fn cut(points: &[Point], b: Place) -> Vec<Point> {
    let [x, y, w, h] = b;
    let outside = |p: Point| (p[0] - x).abs() >= w / 2.0 || (p[1] - y).abs() >= h / 2.0;
    let mut out: Vec<Point> = Vec::new();
    let mut last = points.first().copied().unwrap_or([x, y]);
    for p in points {
        if !outside(*p) {
            // Between the last outside and the first inside, on the box.
            let mut t = 1.0f64;
            for (i, half) in [(0, w / 2.0), (1, h / 2.0)] {
                let d = p[i] - last[i];
                let edge = [x, y][i] + if d > 0.0 { -half } else { half };
                let at = (edge - last[i]) / d;
                if d != 0.0 && (0.0..=1.0).contains(&at) {
                    let other = 1 - i;
                    let on = last[other] + (p[other] - last[other]) * at;
                    if (on - [x, y][other]).abs() <= [w, h][other] / 2.0 + 1e-6 {
                        t = t.min(at);
                    }
                }
            }
            let meets = [last[0] + (p[0] - last[0]) * t, last[1] + (p[1] - last[1]) * t];
            if !out.contains(&meets) {
                out.push(meets);
            }
            break;
        }
        last = *p;
        out.push(*p);
    }
    out
}
