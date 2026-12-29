//! Making a chart of what was read, once all of it was.

use crate::parse::{DEEPEST, MOST_EDGES};
use crate::read::{style, Error, Reader};
use crate::{Chart, Direction, Edge, Kind, Node, Style};
use std::collections::HashMap;

pub enum Given {
    Class(String),
    Style(Style),
}

/// The styles where they belong.
pub fn styled(nodes: &mut [Node], classes: &HashMap<String, Style>, given: &[(String, Given)], place: impl Fn(&str) -> Option<usize>) {
    if let Some(all) = classes.get("default") {
        nodes.iter_mut().filter(|n| !n.subgraph).for_each(|n| n.style.add(all));
    }
    // Its own style goes before a class's, whichever is written first.
    for own in [false, true] {
        for (id, given) in given {
            let Some(i) = place(id) else { continue };
            match given {
                Given::Class(c) if !own => {
                    if let Some(s) = classes.get(c) {
                        nodes[i].style.add(s);
                    }
                }
                Given::Style(s) if own => nodes[i].style.add(s),
                _ => {}
            }
        }
    }
}

/// What was read, by id.
#[derive(Default)]
pub struct Build {
    pub kind: Kind,
    pub direction: Direction,
    pub nodes: Vec<Node>,
    /// By node, the id of the group it is in.
    pub parents: Vec<Option<String>>,
    pub edges: Vec<(String, String, Edge)>,
    pub classes: HashMap<String, Style>,
    pub given: Vec<(String, Given)>,
}

impl Build {
    pub fn finish(self) -> Result<Chart, Error> {
        if self.edges.len() > MOST_EDGES {
            return Err(Error::TooLarge);
        }
        let mut nodes = self.nodes;
        let mut places: HashMap<String, usize> = HashMap::new();
        for (i, n) in nodes.iter().enumerate() {
            places.entry(n.id.clone()).or_insert(i);
        }
        for (i, parent) in self.parents.iter().enumerate() {
            let Some(p) = parent.as_ref().and_then(|p| places.get(p)).copied().filter(|p| nodes[*p].subgraph) else { continue };
            // Not one that is in it.
            let (mut around, mut deep) = (Some(p), 0);
            while let Some(a) = around.filter(|a| *a != i) {
                around = nodes[a].parent;
                deep += 1;
            }
            if around.is_none() {
                nodes[i].parent = Some(p);
            }
            if deep > DEEPEST {
                return Err(Error::TooLarge);
            }
        }
        styled(&mut nodes, &self.classes, &self.given, |id| places.get(id).copied());
        let edges = self.edges.into_iter().filter_map(|(from, to, e)| Some(Edge { from: *places.get(&from)?, to: *places.get(&to)?, ..e }));
        Ok(Chart { kind: self.kind, direction: self.direction, edges: edges.collect(), nodes })
    }

    /// `classDef a,b fill:red` after its first word.
    pub fn define(&mut self, r: &mut Reader) {
        r.spaces();
        let names = r.take(|c| !c.is_whitespace()).to_owned();
        let look = style(r.take(|c| c != '\n' && c != ';'));
        for name in names.split(',') {
            self.classes.entry(name.trim().to_owned()).or_default().add(&look);
        }
    }

    /// `class a,b hot` and `style a fill:red` after theirs. The ids are in
    /// quotes or not.
    pub fn give(&mut self, r: &mut Reader, class: bool) {
        r.spaces();
        let line = r.take(|c| c != '\n' && c != ';').trim();
        // Spaces may follow the commas of a list.
        let mut end = line.len();
        for (i, _) in line.match_indices(char::is_whitespace) {
            if !line[..i].trim_end().ends_with(',') && !line[i..].trim_start().starts_with(',') {
                end = i;
                break;
            }
        }
        let (ids, what) = line.split_at(end);
        for id in ids.split(',').map(|id| id.trim().trim_matches('"')) {
            let id = id.split('~').next().unwrap_or(id).to_owned();
            if class {
                self.given.extend(what.split(',').map(|c| (id.clone(), Given::Class(c.trim().to_owned()))));
            } else {
                self.given.push((id, Given::Style(style(what))));
            }
        }
    }
}
