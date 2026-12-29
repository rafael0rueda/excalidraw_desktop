//! dagre's graphlib, as much of it as the layout uses: a directed graph with
//! several edges between two nodes, and nodes within nodes.
//!
//! What it gives back comes in the order JavaScript's objects keep their
//! keys, because the layout breaks its ties by it: ids that are whole numbers
//! first, in their order, then the rest as they were added.

use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;

/// A node, by its place in the lists of what is known about nodes.
#[derive(Clone, Copy, Debug)]
pub struct Id {
    pub i: usize,
    /// The id as a number, if that is how it is written.
    number: Option<u32>,
}

impl Id {
    pub fn new(i: usize, name: &str) -> Self {
        // An array index: no sign, no leading zeros.
        let number = name.parse::<u32>().ok().filter(|n| *n != u32::MAX && n.to_string() == name);
        Self { i, number }
    }

    /// A node of the layout's own.
    pub fn unnamed(i: usize) -> Self {
        Self { i, number: None }
    }
}

impl PartialEq for Id {
    fn eq(&self, other: &Self) -> bool {
        self.i == other.i
    }
}
impl Eq for Id {}
impl Hash for Id {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.i.hash(h);
    }
}

pub trait Key: Copy + Eq + Hash {
    fn number(&self) -> Option<u32>;
}
impl Key for Id {
    fn number(&self) -> Option<u32> {
        self.number
    }
}

/// An edge: from, to, and which of those between the two.
pub type EdgeId = (Id, Id, usize);
impl Key for EdgeId {
    fn number(&self) -> Option<u32> {
        None
    }
}

/// A JavaScript object used as a map.
#[derive(Clone, Debug)]
pub struct Ordered<K, V> {
    places: HashMap<K, u64>,
    entries: BTreeMap<u64, (K, V)>,
    next: u64,
}

impl<K, V> Default for Ordered<K, V> {
    fn default() -> Self {
        Self { places: HashMap::new(), entries: BTreeMap::new(), next: 1 << 32 }
    }
}

impl<K: Key, V> Ordered<K, V> {
    pub fn insert(&mut self, k: K, v: V) {
        let next = &mut self.next;
        let place = *self.places.entry(k).or_insert_with(|| {
            *next += 1;
            k.number().map_or(*next, u64::from)
        });
        self.entries.insert(place, (k, v));
    }

    pub fn remove(&mut self, k: &K) -> Option<V> {
        let place = self.places.remove(k)?;
        self.entries.remove(&place).map(|(_, v)| v)
    }

    pub fn get(&self, k: &K) -> Option<&V> {
        self.entries.get(self.places.get(k)?).map(|(_, v)| v)
    }

    pub fn get_mut(&mut self, k: &K) -> Option<&mut V> {
        self.entries.get_mut(self.places.get(k)?).map(|(_, v)| v)
    }

    pub fn has(&self, k: &K) -> bool {
        self.places.contains_key(k)
    }

    pub fn keys(&self) -> impl Iterator<Item = K> + '_ {
        self.entries.values().map(|(k, _)| *k)
    }

    pub fn len(&self) -> usize {
        self.places.len()
    }

    pub fn is_empty(&self) -> bool {
        self.places.is_empty()
    }
}

#[derive(Clone, Debug, Default)]
struct Around {
    parent: Option<Id>,
    children: Ordered<Id, ()>,
    into: Ordered<EdgeId, ()>,
    out: Ordered<EdgeId, ()>,
    /// How many edges come from each, and go to each.
    before: Ordered<Id, usize>,
    after: Ordered<Id, usize>,
}

/// `E` is what is known of an edge.
#[derive(Clone, Debug)]
pub struct Graph<E> {
    nodes: Ordered<Id, Around>,
    top: Ordered<Id, ()>,
    edges: Ordered<EdgeId, E>,
}

impl<E> Default for Graph<E> {
    fn default() -> Self {
        Self { nodes: Ordered::default(), top: Ordered::default(), edges: Ordered::default() }
    }
}

impl<E> Graph<E> {
    pub fn nodes(&self) -> Vec<Id> {
        self.nodes.keys().collect()
    }

    pub fn count(&self) -> usize {
        self.nodes.len()
    }

    pub fn has(&self, v: Id) -> bool {
        self.nodes.has(&v)
    }

    pub fn add(&mut self, v: Id) {
        if !self.has(v) {
            self.nodes.insert(v, Around::default());
            self.top.insert(v, ());
        }
    }

    pub fn remove(&mut self, v: Id) {
        let Some(around) = self.nodes.get(&v) else { return };
        let (parent, children) = (around.parent, around.children.keys().collect::<Vec<_>>());
        let edges: Vec<EdgeId> = around.into.keys().chain(around.out.keys()).collect();
        for c in children {
            self.set_parent(c, None);
        }
        for e in edges {
            self.remove_edge(e);
        }
        self.siblings(parent).remove(&v);
        self.nodes.remove(&v);
    }

    /// The nodes with the same parent.
    fn siblings(&mut self, parent: Option<Id>) -> &mut Ordered<Id, ()> {
        match parent {
            Some(p) => &mut self.nodes.get_mut(&p).expect("a parent is in the graph").children,
            None => &mut self.top,
        }
    }

    pub fn set_parent(&mut self, v: Id, parent: Option<Id>) {
        if let Some(p) = parent {
            self.add(p);
        }
        self.add(v);
        let old = self.parent(v);
        self.siblings(old).remove(&v);
        self.siblings(parent).insert(v, ());
        if let Some(a) = self.nodes.get_mut(&v) {
            a.parent = parent;
        }
    }

    pub fn parent(&self, v: Id) -> Option<Id> {
        self.nodes.get(&v)?.parent
    }

    pub fn children(&self, v: Id) -> Vec<Id> {
        self.nodes.get(&v).map_or_else(Vec::new, |a| a.children.keys().collect())
    }

    pub fn is_group(&self, v: Id) -> bool {
        self.nodes.get(&v).is_some_and(|a| !a.children.is_empty())
    }

    /// The nodes within no other.
    pub fn top(&self) -> Vec<Id> {
        self.top.keys().collect()
    }

    pub fn edges(&self) -> Vec<EdgeId> {
        self.edges.keys().collect()
    }

    pub fn edge(&self, e: EdgeId) -> Option<&E> {
        self.edges.get(&e)
    }

    pub fn set_edge(&mut self, e: EdgeId, label: E) {
        if !self.edges.has(&e) {
            let (v, w, _) = e;
            self.add(v);
            self.add(w);
            let a = self.nodes.get_mut(&w).expect("just added");
            a.into.insert(e, ());
            let n = a.before.get(&v).copied().unwrap_or(0);
            a.before.insert(v, n + 1);
            let a = self.nodes.get_mut(&v).expect("just added");
            a.out.insert(e, ());
            let n = a.after.get(&w).copied().unwrap_or(0);
            a.after.insert(w, n + 1);
        }
        self.edges.insert(e, label);
    }

    pub fn remove_edge(&mut self, e: EdgeId) -> Option<E> {
        let label = self.edges.remove(&e)?;
        let (v, w, _) = e;
        let less = |m: &mut Ordered<Id, usize>, k: Id| match m.get(&k).copied() {
            Some(n) if n > 1 => m.insert(k, n - 1),
            _ => drop(m.remove(&k)),
        };
        if let Some(a) = self.nodes.get_mut(&w) {
            a.into.remove(&e);
            less(&mut a.before, v);
        }
        if let Some(a) = self.nodes.get_mut(&v) {
            a.out.remove(&e);
            less(&mut a.after, w);
        }
        Some(label)
    }

    pub fn coming(&self, v: Id) -> Vec<EdgeId> {
        self.nodes.get(&v).map_or_else(Vec::new, |a| a.into.keys().collect())
    }

    pub fn going(&self, v: Id) -> Vec<EdgeId> {
        self.nodes.get(&v).map_or_else(Vec::new, |a| a.out.keys().collect())
    }

    /// `nodeEdges`: those in, then those out.
    pub fn around(&self, v: Id) -> Vec<EdgeId> {
        let mut all = self.coming(v);
        all.extend(self.going(v));
        all
    }

    pub fn before(&self, v: Id) -> Vec<Id> {
        self.nodes.get(&v).map_or_else(Vec::new, |a| a.before.keys().collect())
    }

    pub fn after(&self, v: Id) -> Vec<Id> {
        self.nodes.get(&v).map_or_else(Vec::new, |a| a.after.keys().collect())
    }
}
