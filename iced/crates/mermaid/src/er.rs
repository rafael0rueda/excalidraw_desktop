//! Entity-relationship diagrams, as Mermaid 11's grammar (`erDiagram.jison`)
//! and what it calls (`erDb.ts`) read them.

use crate::build::{Build, Given};
use crate::parse::{DEEPEST, DIRECTIONS};
use crate::read::{plain, strip, Error, Read, Reader, Stop, LONGEST};
use crate::{Body, Chart, Direction, Edge, Head, Kind, Line, Node};
use std::collections::{HashMap, HashSet};

pub fn parse(text: &str) -> Result<Chart, Error> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let (text, skipped) = strip(&text);
    let mut p = Parser { r: Reader::new(&text), build: Build { kind: Kind::Entities, ..Build::default() }, entities: Vec::new(), places: HashMap::new(), groups: Vec::new(), open: Vec::new() };
    p.r.any_space();
    if !p.r.eat_any("erDiagram") || !matches!(p.r.peek(), None | Some(' ' | '\t' | '\n')) {
        return Err(Error::NotAChart);
    }
    if text.len() > LONGEST {
        return Err(Error::TooLarge);
    }
    match p.statements() {
        Ok(()) => p.finish(),
        Err(Stop::TooLarge) => Err(Error::TooLarge),
        Err(Stop::Here) => Err(Error::Line(skipped + p.r.line())),
    }
}

/// `subgraph`: what it holds, by name.
struct Group {
    id: String,
    title: String,
    holds: Vec<String>,
    direction: Option<Direction>,
}

struct Parser<'a> {
    r: Reader<'a>,
    build: Build,
    entities: Vec<Node>,
    places: HashMap<String, usize>,
    /// Those closed, in the order they were.
    groups: Vec<Group>,
    open: Vec<Group>,
}

/// How many: as signs at the left, and in words on both sides. The longest
/// that start alike go first.
const LEFT: [(&str, Head); 5] = [("|o", Head::ZeroOrOne), ("||", Head::One), ("}o", Head::ZeroOrMany), ("}|", Head::OneOrMany), ("u", Head::None)];
const RIGHT: [(&str, Head); 5] = [("o|", Head::ZeroOrOne), ("||", Head::One), ("o{", Head::ZeroOrMany), ("|{", Head::OneOrMany), ("u", Head::None)];
const WORDS: [(&str, Head); 14] = [
    ("one or zero", Head::ZeroOrOne),
    ("one or more", Head::OneOrMany),
    ("one or many", Head::OneOrMany),
    ("zero or one", Head::ZeroOrOne),
    ("zero or more", Head::ZeroOrMany),
    ("zero or many", Head::ZeroOrMany),
    ("many(0)", Head::ZeroOrMany),
    ("many(1)", Head::OneOrMany),
    ("many", Head::ZeroOrMany),
    ("only one", Head::One),
    ("one", Head::One),
    ("1+", Head::OneOrMany),
    ("0+", Head::ZeroOrMany),
    ("1", Head::One),
];

impl Parser<'_> {
    fn statements(&mut self) -> Read<()> {
        loop {
            self.r.any_space();
            if self.r.peek().is_none() {
                return if self.open.is_empty() { Ok(()) } else { Err(Stop::Here) };
            }
            self.statement()?;
            self.r.end()?;
        }
    }

    fn statement(&mut self) -> Read<()> {
        if self.r.eat_any("direction") {
            self.r.spaces();
            let Some((_, d)) = DIRECTIONS.iter().find(|(w, _)| self.r.eat_any(w)) else { return Err(Stop::Here) };
            match self.open.last_mut() {
                Some(g) => g.direction = Some(*d),
                None => self.build.direction = *d,
            }
            self.r.take(|c| c != '\n');
            return Ok(());
        }
        if self.r.eat_any("accTitle") || self.r.eat_any("accDescr") {
            return self.r.accessible();
        }
        for word in ["classDef", "class", "style"] {
            if self.r.eat_any(word) {
                match word {
                    "classDef" => self.build.define(&mut self.r),
                    _ => self.build.give(&mut self.r, word == "class"),
                }
                return Ok(());
            }
        }
        if self.r.eat_any("subgraph") {
            self.r.spaces();
            let id = self.name()?;
            self.r.spaces();
            let title = self.alias()?.unwrap_or_else(|| {
                // It may be of more than one word.
                let more = self.r.take(|c| c != '\n').trim();
                plain(&format!("{id} {more}"))
            });
            if self.open.len() >= DEEPEST {
                return Err(Stop::TooLarge);
            }
            self.open.push(Group { id, title, holds: Vec::new(), direction: None });
            return Ok(());
        }
        if self.r.eat_any("end") {
            let Some(g) = self.open.pop() else { return Err(Stop::Here) };
            if let Some(around) = self.open.last_mut() {
                around.holds.push(g.id.clone());
            }
            self.groups.push(g);
            return Ok(());
        }
        let from = self.entity()?;
        self.r.spaces();
        if self.r.eat("{") {
            return self.attributes(&from);
        }
        if self.r.ends() {
            return Ok(());
        }
        let start = self.how_many(LEFT)?;
        self.r.spaces();
        let line = [("--", Line::Solid), ("..", Line::Dotted), (".-", Line::Dotted), ("-.", Line::Dotted)].into_iter().find(|(m, _)| self.r.eat(m)).map(|m| m.1);
        let line = match line {
            Some(l) => l,
            None if self.r.eat_any("optionally to") => Line::Dotted,
            None if self.r.eat_any("to") => Line::Solid,
            None => return Err(Stop::Here),
        };
        self.r.spaces();
        let end = self.how_many(RIGHT)?;
        self.r.spaces();
        let to = self.entity()?;
        self.r.spaces();
        if !self.r.eat(":") {
            return Err(Stop::Here);
        }
        let role = self.r.take(|c| c != '\n').trim();
        let role = role.strip_prefix('"').and_then(|r| r.strip_suffix('"')).unwrap_or(role);
        if role.contains('"') {
            return Err(Stop::Here);
        }
        self.build.edges.push((from, to, Edge { text: plain(role), line, start, end, length: 1, ..Edge::default() }));
        Ok(())
    }

    fn how_many(&mut self, signs: [(&str, Head); 5]) -> Read<Head> {
        // `u` only next to a line.
        let sign = signs.into_iter().find(|(m, _)| *m != "u" && self.r.eat(m) || *m == "u" && (self.r.rest().starts_with("u-") || self.r.rest().starts_with("u.") || self.r.rest().starts_with("u ")) && self.r.eat(m));
        let word = |r: &mut Reader| WORDS.into_iter().find(|(w, _)| if w.ends_with(|c: char| c.is_ascii_alphanumeric()) { r.eat_any(w) } else { r.eat(w) });
        sign.or_else(|| word(&mut self.r)).map(|m| m.1).ok_or(Stop::Here)
    }

    fn name(&mut self) -> Read<String> {
        if self.r.eat("\"") {
            let name = self.r.take(|c| c != '"' && c != '\n').to_owned();
            return if self.r.eat("\"") && !name.is_empty() { Ok(name) } else { Err(Stop::Here) };
        }
        let rest = self.r.rest();
        // It ends where a relation could start.
        let n = rest.char_indices().find(|(i, c)| !(c.is_alphanumeric() || matches!(c, '_' | '*') || !c.is_ascii() || matches!(c, '-' | '.') && !rest[i + 1..].starts_with(['-', '.']))).map_or(rest.len(), |(i, _)| i);
        self.r.at += n;
        if n == 0 { Err(Stop::Here) } else { Ok(rest[..n].to_owned()) }
    }

    /// `["title"]` or `[title]`, if there is one.
    fn alias(&mut self) -> Read<Option<String>> {
        if !self.r.eat("[") {
            return Ok(None);
        }
        let text = self.r.take(|c| c != ']' && c != '\n').trim().trim_matches('"').to_owned();
        if self.r.eat("]") { Ok(Some(plain(&text))) } else { Err(Stop::Here) }
    }

    /// One that is named, with its title and looks, if they are there.
    fn entity(&mut self) -> Read<String> {
        let name = self.name()?;
        let i = *self.places.entry(name.clone()).or_insert(self.entities.len());
        if i == self.entities.len() {
            self.entities.push(Node { id: name.clone(), text: plain(&name), body: Body::Entity(Vec::new()), ..Node::default() });
        }
        if let Some(g) = self.open.last_mut() {
            g.holds.push(name.clone());
        }
        self.r.spaces();
        if let Some(alias) = self.alias()? {
            self.entities[i].text = alias;
        }
        self.r.spaces();
        if self.r.eat(":::") {
            let classes = self.r.take(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ','));
            if classes.is_empty() {
                return Err(Stop::Here);
            }
            self.build.given.extend(classes.split(',').map(|c| (name.clone(), Given::Class(c.to_owned()))));
        }
        Ok(name)
    }

    /// `string name PK, FK "comment"`, one after the other, up to `}`.
    fn attributes(&mut self, of: &str) -> Read<()> {
        let mut all = Vec::new();
        loop {
            self.r.any_space();
            if self.r.eat("}") {
                break;
            }
            let word = |r: &mut Reader| -> Read<String> {
                r.spaces();
                let quote = r.eat("`");
                let w = if quote { r.take(|c| c != '`' && c != '\n') } else { r.take(|c| !c.is_whitespace() && !matches!(c, '{' | '}' | '"')) }.to_owned();
                if w.is_empty() || quote && !r.eat("`") { Err(Stop::Here) } else { Ok(w) }
            };
            let (kind, name) = (word(&mut self.r)?, word(&mut self.r)?);
            let mut keys = Vec::new();
            loop {
                self.r.spaces();
                let Some(key) = ["PK", "FK", "UK"].into_iter().find(|k| self.r.eat_any(k)) else { break };
                keys.push(key);
                self.r.spaces();
                if !self.r.eat(",") {
                    break;
                }
            }
            self.r.spaces();
            let mut comment = String::new();
            if self.r.eat("\"") {
                comment = self.r.take(|c| c != '"').to_owned();
                if !self.r.eat("\"") {
                    return Err(Stop::Here);
                }
            }
            all.push([generic(&kind), plain(&name), keys.join(","), plain(&comment)]);
        }
        if let Some(Body::Entity(rows)) = self.places.get(of).map(|i| &mut self.entities[*i].body) {
            rows.extend(all);
        }
        Ok(())
    }

    /// `getData`: the groups, the last closed first, and what is in none of
    /// their names.
    fn finish(mut self) -> Result<Chart, Error> {
        // Each in one group, the first closed.
        let mut within: HashMap<String, String> = HashMap::new();
        for g in &self.groups {
            for h in &g.holds {
                within.entry(h.clone()).or_insert_with(|| g.id.clone());
            }
        }
        let names: HashSet<String> = self.groups.iter().map(|g| g.id.clone()).collect();
        for g in self.groups.into_iter().rev() {
            self.build.parents.push(within.get(&g.id).cloned());
            self.build.nodes.push(Node { id: g.id, text: g.title, subgraph: true, direction: g.direction, ..Node::default() });
        }
        for e in self.entities.into_iter().filter(|e| !names.contains(&e.id)) {
            self.build.parents.push(within.get(&e.id).cloned());
            self.build.nodes.push(e);
        }
        self.build.finish()
    }
}

/// `type~T~` as `type<T>`.
fn generic(kind: &str) -> String {
    match (kind.find('~'), kind.rfind('~')) {
        (Some(a), Some(b)) if a < b => plain(&format!("{}<{}>{}", &kind[..a], &kind[a + 1..b], &kind[b + 1..])),
        _ => plain(kind),
    }
}
