//! State diagrams, as Mermaid 11's grammar (`stateDiagram.jison`) reads them
//! and `stateDb.ts` and `dataFetcher.ts` make a chart of them.

use crate::build::{Build, Given};
use crate::parse::{DEEPEST, DIRECTIONS};
use crate::read::{entity, plain, strip, Error, Read, Reader, Stop, LONGEST};
use crate::{Body, Chart, Direction, Edge, Head, Kind, Node, Shape};
use std::collections::HashMap;

pub fn parse(text: &str) -> Result<Chart, Error> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let (text, skipped) = strip(&text);
    let mut p = Parser { r: Reader::new(&text), build: Build { kind: Kind::States, ..Build::default() }, links: Vec::new(), parts: 0 };
    p.r.any_space();
    if !(p.r.eat_any("stateDiagram-v2") || p.r.eat_any("stateDiagram")) || p.r.end().is_err() {
        return Err(Error::NotAChart);
    }
    if text.len() > LONGEST {
        return Err(Error::TooLarge);
    }
    match p.document(0) {
        Ok(doc) => {
            let mut make = Make { build: p.build, places: HashMap::new(), described: Vec::new(), notes: 0 };
            make.document("root", doc, None);
            for (id, url) in p.links {
                if let Some(i) = make.places.get(&id) {
                    make.build.nodes[*i].link = Some(url);
                }
            }
            make.finish()
        }
        Err(Stop::TooLarge) => Err(Error::TooLarge),
        Err(Stop::Here) => Err(Error::Line(skipped + p.r.line())),
    }
}

/// A state as a statement has it.
#[derive(Default)]
struct State {
    id: String,
    kind: What,
    description: Vec<String>,
    /// What is in it.
    document: Option<Vec<Statement>>,
    /// Whether it is at the left, and its text.
    note: Option<(bool, String)>,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum What {
    #[default]
    Usual,
    Bar,
    Choice,
    Part,
}

enum Statement {
    State(State),
    Relation(State, State, String),
    Direction(Direction),
}

struct Parser<'a> {
    r: Reader<'a>,
    build: Build,
    links: Vec<(String, String)>,
    parts: usize,
}

impl Parser<'_> {
    /// Up to the end of the text, or of the state it is in.
    fn document(&mut self, deep: usize) -> Read<Vec<Statement>> {
        if deep > DEEPEST {
            return Err(Stop::TooLarge);
        }
        let mut out = Vec::new();
        loop {
            self.r.take(|c| c.is_whitespace() || c == ';');
            if self.r.peek().is_none() {
                return if deep == 0 { Ok(out) } else { Err(Stop::Here) };
            }
            if deep > 0 && self.r.eat("}") {
                return Ok(out);
            }
            if self.r.peek() == Some('#') || self.r.rest().starts_with("%%") {
                self.r.take(|c| c != '\n');
                continue;
            }
            out.extend(self.statement(deep)?);
            self.r.spaces();
            if self.r.rest().starts_with("%%") {
                self.r.take(|c| c != '\n');
            }
            if self.r.peek() != Some('}') || deep == 0 {
                self.r.end()?;
            }
        }
    }

    fn statement(&mut self, deep: usize) -> Read<Option<Statement>> {
        // Each has a space after it: `state1` and `note` may be states.
        let start = self.r.at;
        for word in ["state", "note", "direction", "classDef", "class", "style", "scale", "click", "hide empty description"] {
            self.r.at = start;
            if !self.r.eat_any(word) || word != "hide empty description" && !matches!(self.r.peek(), Some(' ' | '\t')) {
                continue;
            }
            self.r.spaces();
            if self.r.rest().starts_with("-->") {
                break;
            }
            match word {
                "state" => return self.state(deep).map(Some),
                "note" => return self.note(),
                "direction" => {
                    let Some((_, d)) = DIRECTIONS.iter().find(|(w, _)| self.r.eat_any(w)) else { return Err(Stop::Here) };
                    self.r.take(|c| c != '\n');
                    return Ok(Some(Statement::Direction(*d)));
                }
                "classDef" => self.build.define(&mut self.r),
                "class" | "style" => self.build.give(&mut self.r, word == "class"),
                "click" => {
                    let id = self.r.take(|c| !c.is_whitespace()).to_owned();
                    self.r.spaces();
                    self.r.eat_any("href");
                    self.r.spaces();
                    let url = self.quoted()?;
                    self.links.push((id, url));
                    self.r.take(|c| c != '\n');
                }
                _ => {
                    self.r.take(|c| c != '\n');
                }
            }
            return Ok(None);
        }
        self.r.at = start;
        if self.r.eat_any("accTitle") || self.r.eat_any("accDescr") {
            return self.r.accessible().map(|()| None);
        }
        if !self.r.rest().starts_with("-->") && self.r.eat("--") {
            self.parts += 1;
            return Ok(Some(Statement::State(State { id: format!("divider-id-{}", self.parts), kind: What::Part, ..State::default() })));
        }
        let mut from = self.named()?;
        self.r.spaces();
        if self.r.eat("-->") {
            self.r.spaces();
            let to = self.named()?;
            let text = self.description().unwrap_or_default();
            return Ok(Some(Statement::Relation(from, to, text)));
        }
        from.description.extend(self.description());
        Ok(Some(Statement::State(from)))
    }

    fn quoted(&mut self) -> Read<String> {
        if !self.r.eat("\"") {
            return Err(Stop::Here);
        }
        let text = self.r.take(|c| c != '"').to_owned();
        if self.r.eat("\"") { Ok(text) } else { Err(Stop::Here) }
    }

    /// `: text`, up to the end of the statement.
    fn description(&mut self) -> Option<String> {
        self.r.spaces();
        if self.r.rest().starts_with(":::") || !self.r.eat(":") {
            return None;
        }
        let rest = self.r.rest();
        let mut n = 0;
        while let Some(c) = rest[n..].chars().next() {
            match entity(&rest[n..]) {
                Some((_, len)) => n += len,
                None if matches!(c, '\n' | ';') => break,
                None => n += c.len_utf8(),
            }
        }
        self.r.at += n;
        Some(plain(&rest[..n]))
    }

    /// `[*]` or an id, and `:::look`.
    fn named(&mut self) -> Read<State> {
        let rest = self.r.rest();
        let n = if rest.starts_with("[*]") { 3 } else { rest.char_indices().find(|(i, c)| c.is_whitespace() || matches!(c, ':' | '{' | '}' | ';' | '"') || rest[*i..].starts_with("--")).map_or(rest.len(), |(i, _)| i) };
        if n == 0 {
            return Err(Stop::Here);
        }
        self.r.at += n;
        let id = rest[..n].to_owned();
        self.look(&id)?;
        Ok(State { id, ..State::default() })
    }

    fn look(&mut self, id: &str) -> Read<()> {
        if self.r.eat(":::") {
            let class = self.r.take(|c| c.is_alphanumeric() || c == '_' || c == '-');
            if class.is_empty() {
                return Err(Stop::Here);
            }
            self.build.given.push((id.to_owned(), Given::Class(class.to_owned())));
        }
        Ok(())
    }

    /// `state "text" as id { … }`, `state id <<fork>>`.
    fn state(&mut self, deep: usize) -> Read<Statement> {
        let mut s = State::default();
        if self.r.peek() == Some('"') {
            s.description.push(plain(&self.quoted()?));
            self.r.spaces();
            if !self.r.eat_any("as") {
                return Err(Stop::Here);
            }
            self.r.spaces();
        }
        s.id = self.r.take(|c| !c.is_whitespace() && !matches!(c, '{' | '}' | '<' | '[' | ':' | '"')).to_owned();
        if s.id.is_empty() {
            return Err(Stop::Here);
        }
        self.look(&s.id)?;
        self.r.spaces();
        for (word, kind) in [("fork", What::Bar), ("join", What::Bar), ("choice", What::Choice)] {
            for (open, close) in [("<<", ">>"), ("[[", "]]")] {
                let whole = format!("{open}{word}{close}");
                if self.r.rest().get(..whole.len()).is_some_and(|r| r.eq_ignore_ascii_case(&whole)) {
                    self.r.at += whole.len();
                    s.kind = kind;
                    return Ok(Statement::State(s));
                }
            }
        }
        s.description.extend(self.description());
        self.r.spaces();
        if self.r.eat("{") {
            s.document = Some(self.document(deep + 1)?);
        }
        Ok(Statement::State(s))
    }

    /// `note right of id : text`, or on lines of its own up to `end note`.
    fn note(&mut self) -> Read<Option<Statement>> {
        // `note "text" as id`: nothing is drawn.
        if self.r.peek() == Some('"') {
            self.r.take(|c| c != '\n');
            return Ok(None);
        }
        let left = self.r.eat_any("left of");
        if !left && !self.r.eat_any("right of") {
            return Err(Stop::Here);
        }
        self.r.spaces();
        let mut s = self.named()?;
        let text = match self.description() {
            Some(text) => text,
            None => {
                let rest = self.r.rest();
                let lower = rest.to_ascii_lowercase();
                let end = lower.match_indices("end note").map(|(i, _)| i).find(|i| rest[..*i].trim_end_matches([' ', '\t']).ends_with('\n'));
                let Some(n) = end else { return Err(Stop::Here) };
                self.r.at += n + "end note".len();
                plain(&rest[..n])
            }
        };
        s.note = Some((left, text));
        Ok(Some(Statement::State(s)))
    }
}

struct Make {
    build: Build,
    places: HashMap<String, usize>,
    /// By node, all that is said of it.
    described: Vec<Vec<String>>,
    notes: usize,
}

impl Make {
    /// What is in one, `within` being its id but for the whole.
    fn document(&mut self, id: &str, doc: Vec<Statement>, within: Option<&str>) {
        // The parts divided by `--` are each a group, if there is something
        // after the last one.
        let mut parts: Vec<Statement> = Vec::new();
        let mut rest = Vec::new();
        let ends_in_part = doc.last().is_some_and(|s| matches!(s, Statement::State(s) if s.kind == What::Part));
        let divided = !ends_in_part && doc.iter().any(|s| matches!(s, Statement::State(s) if s.kind == What::Part));
        for s in doc {
            match s {
                Statement::State(mut s) if s.kind == What::Part => {
                    if divided {
                        s.document = Some(std::mem::take(&mut rest));
                        parts.push(Statement::State(s));
                    }
                }
                s => rest.push(s),
            }
        }
        if divided {
            parts.push(Statement::State(State { id: format!("{id}-last-part"), kind: What::Part, document: Some(rest), ..State::default() }));
            rest = parts;
        }
        let mut direction = None;
        for s in rest {
            match s {
                Statement::Direction(d) => direction = Some(d),
                Statement::State(s) => {
                    self.state(id, s, true, within);
                }
                Statement::Relation(a, b, text) => {
                    let from = self.state(id, a, true, within);
                    let to = self.state(id, b, false, within);
                    self.build.edges.push((from, to, Edge { text, end: Head::Triangle, length: 1, ..Edge::default() }));
                }
            }
        }
        if let Some(d) = direction {
            match within.and_then(|w| self.places.get(w)) {
                Some(i) => self.build.nodes[*i].direction = Some(d),
                None => self.build.direction = d,
            }
        }
    }

    fn node(&mut self, id: &str, within: Option<&str>) -> usize {
        let i = *self.places.entry(id.to_owned()).or_insert(self.build.nodes.len());
        if i == self.build.nodes.len() {
            self.build.nodes.push(Node { id: id.to_owned(), text: id.to_owned(), shape: Shape::Round, ..Node::default() });
            self.build.parents.push(None);
            self.described.push(Vec::new());
        }
        if within.is_some() {
            self.build.parents[i] = within.map(str::to_owned);
        }
        i
    }

    /// `dataFetcher`. Its id: `[*]` is another in each state, and at each
    /// end of an arrow.
    fn state(&mut self, around: &str, s: State, first: bool, within: Option<&str>) -> String {
        let ends = s.id == "[*]";
        let id = if ends { format!("{around}_{}", if first { "start" } else { "end" }) } else { s.id };
        if let Some((left, text)) = s.note {
            // A note is in a group of its own.
            let group = format!("{id}----parent");
            let note = format!("{id}----note-{}", self.notes);
            self.notes += 1;
            let g = self.node(&group, within);
            self.build.nodes[g] = Node { id: group.clone(), subgraph: true, body: Body::Hidden, ..Node::default() };
            let n = self.node(&note, Some(&group));
            self.build.nodes[n] = Node { id: note.clone(), text, body: Body::Note, ..Node::default() };
            self.node(&id, within);
            let (from, to) = if left { (note, id.clone()) } else { (id.clone(), note) };
            self.build.edges.push((from, to, Edge { length: 1, ..Edge::default() }));
        }
        let i = self.node(&id, within);
        self.described[i].extend(s.description);
        let n = &mut self.build.nodes[i];
        match s.kind {
            _ if ends => n.body = if first { Body::Start } else { Body::End },
            What::Bar => n.body = Body::Bar,
            What::Choice => n.shape = Shape::Diamond,
            What::Part | What::Usual => {}
        }
        if ends || s.kind != What::Usual {
            n.text.clear();
        }
        if let Some(doc) = s.document {
            n.subgraph = true;
            n.direction = n.direction.or(Some(Direction::Down));
            if s.kind == What::Part {
                n.body = Body::Part;
            }
            self.document(&id, doc, Some(&id));
        }
        id
    }

    fn finish(mut self) -> Result<Chart, Error> {
        for (n, said) in self.build.nodes.iter_mut().zip(self.described) {
            let mut said = said.into_iter();
            if let Some(first) = said.next() {
                n.text = first;
            }
            let rest: Vec<String> = said.collect();
            if !rest.is_empty() && n.body == Body::Plain && !n.subgraph {
                n.body = Body::Described(rest.join("\n"));
            }
        }
        self.build.finish()
    }
}
