//! The order of the nodes in each rank (`order/`): swept down and up, each
//! rank sorted by where its nodes' neighbours are, until fewer edges cross no
//! more. After Barth et al., "Bilayer Cross Counting", and Forster, "A Fast
//! and Simple Heuristic for Constrained Two-Level Crossing Reduction".

use super::Layout;
use crate::graph::{Graph, Id};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// `buildLayerGraph`: a rank and its edges from the one before, or after.
struct Layer {
    g: Graph<f64>,
    root: Id,
    /// The groups' left and right edges on this rank.
    sides: HashMap<Id, (Id, Id)>,
}

#[derive(Clone, Debug, Default)]
struct Entry {
    vs: Vec<Id>,
    i: usize,
    /// Where it wants to be, and how much. Not a number for two merged
    /// without either wanting anything, as there.
    middle: Option<f64>,
    weight: f64,
}

impl Layout {
    pub(super) fn order(&mut self) {
        let ranks = self.layers().len();
        let down: Vec<_> = (1..ranks).map(|r| self.layer(r as i64, true)).collect();
        let up: Vec<_> = (0..ranks.saturating_sub(1)).rev().map(|r| self.layer(r as i64, false)).collect();
        let mut best = self.first_order(ranks);
        self.assign(&best);
        let mut fewest = f64::INFINITY;
        let (mut i, mut since) = (0, 0);
        while since < 4 {
            sweep(if i % 2 == 1 { &down } else { &up }, i % 4 >= 2, &mut self.order);
            let layers = self.layers();
            let crossings = layers.windows(2).map(|w| self.crossings(&w[0], &w[1])).sum();
            if crossings < fewest {
                (fewest, best, since) = (crossings, layers, 0);
            }
            i += 1;
            since += 1;
        }
        self.assign(&best);
    }

    fn assign(&mut self, layers: &[Vec<Id>]) {
        for layer in layers {
            for (i, v) in layer.iter().enumerate() {
                self.order[v.i] = i;
            }
        }
    }

    /// `initOrder`: as a search from the top comes by them.
    fn first_order(&self, ranks: usize) -> Vec<Vec<Id>> {
        let mut layers = vec![Vec::new(); ranks];
        let mut nodes: Vec<Id> = self.g.nodes().into_iter().filter(|v| !self.g.is_group(*v)).collect();
        nodes.sort_by(|a, b| self.rank_of(*a).total_cmp(&self.rank_of(*b)));
        let mut seen = HashSet::new();
        // Not calling itself: an edge can go through thousands of ranks.
        let mut stack: Vec<Id> = nodes.into_iter().rev().collect();
        while let Some(v) = stack.pop() {
            if seen.insert(v) {
                layers[self.rank_of(v) as usize].push(v);
                stack.extend(self.g.after(v).into_iter().rev());
            }
        }
        layers
    }

    fn layer(&self, rank: i64, down: bool) -> Layer {
        let root = Id::unnamed(usize::MAX);
        let mut g = Graph::default();
        let mut sides = HashMap::new();
        for v in self.g.nodes() {
            let n = self.node(v);
            let within = n.span.is_some_and(|(first, last)| first <= rank && rank <= last);
            if n.rank != Some(rank as f64) && !within {
                continue;
            }
            g.add(v);
            g.set_parent(v, Some(self.g.parent(v).unwrap_or(root)));
            for e in if down { self.g.coming(v) } else { self.g.going(v) } {
                let u = if e.0 == v { e.1 } else { e.0 };
                let had = g.edge((u, v, 0)).copied().unwrap_or(0.0);
                g.set_edge((u, v, 0), had + self.edges[self.label(e)].weight);
            }
            if let (Some(l), Some(r)) = (n.left.get(&rank), n.right.get(&rank)) {
                sides.insert(v, (*l, *r));
            }
        }
        Layer { g, root, sides }
    }

    /// `twoLayerCrossCount`, by the weights of the edges that cross.
    fn crossings(&self, north: &[Id], south: &[Id]) -> f64 {
        let at: HashMap<Id, usize> = south.iter().enumerate().map(|(i, v)| (*v, i)).collect();
        let mut entries = Vec::new();
        for v in north {
            let mut out: Vec<(usize, f64)> = self.g.going(*v).into_iter().filter_map(|e| Some((*at.get(&e.1)?, self.edges[self.label(e)].weight))).collect();
            out.sort_by_key(|(p, _)| *p);
            entries.extend(out);
        }
        let first = south.len().next_power_of_two();
        let mut tree = vec![0.0; 2 * first - 1];
        let mut crossings = 0.0;
        for (p, weight) in entries {
            let mut i = p + first - 1;
            tree[i] += weight;
            let mut sum = 0.0;
            while i > 0 {
                if i % 2 == 1 {
                    sum += tree[i + 1];
                }
                i = (i - 1) / 2;
                tree[i] += weight;
            }
            crossings += weight * sum;
        }
        crossings
    }
}

fn sweep(layers: &[Layer], right: bool, order: &mut [usize]) {
    let mut constraints = Graph::default();
    for l in layers {
        let sorted = sort_group(l, l.root, &constraints, right, order);
        for (i, v) in sorted.vs.iter().enumerate() {
            order[v.i] = i;
        }
        constrain(l, &mut constraints, &sorted.vs, order);
    }
}

/// `addSubgraphConstraints`: groups stay in the order this rank has them.
fn constrain(l: &Layer, constraints: &mut Graph<()>, vs: &[Id], order: &[usize]) {
    let mut last: HashMap<Option<Id>, Id> = HashMap::new();
    for v in vs {
        let mut child = l.g.parent(*v);
        while let Some(c) = child {
            let parent = l.g.parent(c);
            if let Some(before) = last.insert(parent, c).filter(|b| *b != c) {
                constraints.set_edge((before, c, 0), ());
                break;
            }
            child = parent;
        }
    }
    /// The first place in a group.
    fn first(l: &Layer, children: Vec<Id>, constraints: &mut Graph<()>, order: &[usize]) -> usize {
        let mut least = usize::MAX;
        let mut groups = Vec::new();
        for c in children {
            let at = if l.g.is_group(c) {
                let at = first(l, l.g.children(c), constraints, order);
                groups.push((at, c));
                at
            } else {
                order.get(c.i).copied().unwrap_or(0)
            };
            least = least.min(at);
        }
        groups.sort_by_key(|(at, _)| *at);
        for w in groups.windows(2) {
            constraints.set_edge((w[0].1, w[1].1, 0), ());
        }
        least
    }
    first(l, l.g.top(), constraints, order);
}

/// `sortSubgraph`.
fn sort_group(l: &Layer, v: Id, constraints: &Graph<()>, right: bool, order: &[usize]) -> Entry {
    let sides = l.sides.get(&v).copied();
    let mut within: HashMap<Id, Vec<Id>> = HashMap::new();
    let mut entries = Vec::new();
    for w in l.g.children(v) {
        if sides.is_some_and(|(a, b)| w == a || w == b) {
            continue;
        }
        // `barycenter`: the middle of its neighbours.
        let (mut sum, mut weight) = (0.0, 0.0);
        let into = l.g.coming(w);
        for e in &into {
            let had = l.g.edge(*e).copied().unwrap_or(0.0);
            sum += had * order[e.0.i] as f64;
            weight += had;
        }
        let mut entry = Entry { vs: vec![w], i: entries.len(), middle: (!into.is_empty()).then_some(sum / weight), weight };
        if l.g.is_group(w) {
            let sorted = sort_group(l, w, constraints, right, order);
            if let Some(m) = sorted.middle {
                (entry.middle, entry.weight) = match entry.middle {
                    Some(had) => (Some((had * entry.weight + m * sorted.weight) / (entry.weight + sorted.weight)), entry.weight + sorted.weight),
                    None => (Some(m), sorted.weight),
                };
            }
            within.insert(w, sorted.vs);
        }
        entries.push(entry);
    }
    let mut entries = resolve(entries, constraints);
    for e in &mut entries {
        e.vs = std::mem::take(&mut e.vs).into_iter().flat_map(|v| within.get(&v).cloned().unwrap_or_else(|| vec![v])).collect();
    }
    let mut sorted = sort(entries, right);
    if let Some((a, b)) = sides {
        sorted.vs.insert(0, a);
        sorted.vs.push(b);
        if let (Some(before_a), Some(before_b)) = (l.g.before(a).first(), l.g.before(b).first()) {
            let sum = sorted.middle.unwrap_or(0.0) * sorted.weight + (order[before_a.i] + order[before_b.i]) as f64;
            sorted.weight += 2.0;
            sorted.middle = Some(sum / sorted.weight);
        }
    }
    sorted
}

/// `resolveConflicts`: two that want to be the wrong way round are merged.
fn resolve(entries: Vec<Entry>, constraints: &Graph<()>) -> Vec<Entry> {
    let place: HashMap<Id, usize> = entries.iter().enumerate().map(|(i, e)| (e.vs[0], i)).collect();
    let n = entries.len();
    let (mut waiting, mut into, mut out) = (vec![0usize; n], vec![Vec::new(); n], vec![Vec::new(); n]);
    for e in constraints.edges() {
        if let (Some(v), Some(w)) = (place.get(&e.0), place.get(&e.1)) {
            waiting[*w] += 1;
            out[*v].push(*w);
        }
    }
    // In the order of an object with their ids for keys.
    let mut keyed = crate::graph::Ordered::default();
    for (i, e) in entries.iter().enumerate() {
        keyed.insert(e.vs[0], i);
    }
    let mut ready: Vec<usize> = keyed.keys().filter_map(|k| keyed.get(&k).copied()).filter(|i| waiting[*i] == 0).collect();
    let mut entries: Vec<Option<Entry>> = entries.into_iter().map(Some).collect();
    let mut done = Vec::new();
    while let Some(v) = ready.pop() {
        done.push(v);
        let befores: Vec<usize> = into[v].iter().rev().copied().collect();
        for u in befores {
            let (Some(a), Some(b)) = (&entries[v], &entries[u]) else { continue };
            let merges = match (b.middle, a.middle) {
                (Some(b), Some(a)) => b >= a,
                _ => true,
            };
            if merges {
                let Some(source) = entries[u].take() else { continue };
                if let Some(target) = &mut entries[v] {
                    let part = |e: &Entry| if e.weight == 0.0 || e.weight.is_nan() { (0.0, 0.0) } else { (e.middle.unwrap_or(f64::NAN) * e.weight, e.weight) };
                    let ((a, wa), (b, wb)) = (part(target), part(&source));
                    let mut vs = source.vs;
                    vs.append(&mut target.vs);
                    *target = Entry { vs, i: source.i.min(target.i), middle: Some((a + b) / (wa + wb)), weight: wa + wb };
                }
            }
        }
        for w in out[v].clone() {
            into[w].push(v);
            waiting[w] -= 1;
            if waiting[w] == 0 {
                ready.push(w);
            }
        }
    }
    done.into_iter().filter_map(|i| entries[i].take()).collect()
}

/// `sort`: those that want to be somewhere by where, the rest where they
/// were.
fn sort(entries: Vec<Entry>, right: bool) -> Entry {
    let (mut sortable, mut rest): (Vec<Entry>, Vec<Entry>) = entries.into_iter().partition(|e| e.middle.is_some());
    rest.sort_by_key(|e| std::cmp::Reverse(e.i));
    as_v8(&mut sortable, |a, b| {
        let (x, y) = (a.middle.unwrap_or(f64::NAN), b.middle.unwrap_or(f64::NAN));
        x.partial_cmp(&y).filter(|o| *o != Ordering::Equal).unwrap_or(if right { b.i.cmp(&a.i) } else { a.i.cmp(&b.i) })
    });
    let mut all = Entry::default();
    let (mut sum, mut weight, mut at) = (0.0, 0.0, 0);
    let mut put_rest = |vs: &mut Vec<Id>, at: &mut usize| {
        while let Some(e) = rest.pop_if(|e| e.i <= *at) {
            vs.extend(e.vs);
            *at += 1;
        }
    };
    put_rest(&mut all.vs, &mut at);
    for e in sortable {
        at += e.vs.len();
        sum += e.middle.unwrap_or(0.0) * e.weight;
        weight += e.weight;
        all.vs.extend(e.vs);
        put_rest(&mut all.vs, &mut at);
    }
    if weight != 0.0 && !weight.is_nan() {
        (all.middle, all.weight) = (Some(sum / weight), weight);
    }
    all
}

/// Sorted as V8 does a short array, so that an order that contradicts itself
/// (what is not a number equals everything) gives what it gives there.
fn as_v8<T>(v: &mut [T], compare: impl Fn(&T, &T) -> Ordering) {
    if v.len() < 2 {
        return;
    }
    let mut run = 2;
    if compare(&v[1], &v[0]) == Ordering::Less {
        while run < v.len() && compare(&v[run], &v[run - 1]) == Ordering::Less {
            run += 1;
        }
        v[..run].reverse();
    } else {
        while run < v.len() && compare(&v[run], &v[run - 1]) != Ordering::Less {
            run += 1;
        }
    }
    for i in run..v.len() {
        let (mut low, mut high) = (0, i);
        while low < high {
            let mid = low + (high - low) / 2;
            if compare(&v[i], &v[mid]) == Ordering::Less {
                high = mid;
            } else {
                low = mid + 1;
            }
        }
        v[low..=i].rotate_right(1);
    }
}
