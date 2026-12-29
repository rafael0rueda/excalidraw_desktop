//! Class diagrams, as Mermaid 11's grammar (`classDiagram.jison`) and what it
//! calls (`classDb.ts`) read them. `classTypes.ts` for what is in a class.

use crate::build::{Build, Given};
use crate::parse::DIRECTIONS;
use crate::read::{plain, strip, Error, Read, Reader, Stop, LONGEST};
use crate::{Body, Chart, Edge, Head, Kind, Line, Node};
use std::collections::HashMap;

pub fn parse(text: &str) -> Result<Chart, Error> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let (text, skipped) = strip(&text);
    let mut p = Parser { r: Reader::new(&text), build: Build { kind: Kind::Class, ..Build::default() }, classes: Vec::new(), places: HashMap::new(), spaces: Vec::new(), notes: Vec::new(), bare: Vec::new(), open: Vec::new() };
    p.r.any_space();
    if !(p.r.eat_word("classDiagram-v2") || p.r.eat_word("classDiagram")) || p.r.end().is_err() {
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

struct Parser<'a> {
    r: Reader<'a>,
    build: Build,
    classes: Vec<(Node, Option<String>)>,
    places: HashMap<String, usize>,
    /// Namespaces: id, label and the one around.
    spaces: Vec<(String, String, Option<String>)>,
    /// Texts, the classes they are for, and the namespaces they are in.
    notes: Vec<(String, Option<String>, Option<String>)>,
    /// What a class provides or needs, drawn as a circle with a name.
    bare: Vec<String>,
    /// The namespaces open, by their whole ids.
    open: Vec<String>,
}

/// How a relation may start, and end.
const HEADS: [(&str, &str, Head); 5] = [("<|", "|>", Head::TriangleOutline), ("<", ">", Head::Arrow), ("*", "*", Head::Diamond), ("o", "o", Head::DiamondOutline), ("()", "()", Head::Circle)];

impl Parser<'_> {
    fn end(&mut self) -> Read<()> {
        self.r.spaces();
        if self.r.rest().starts_with("%%") {
            self.r.take(|c| c != '\n');
        }
        self.r.end()
    }

    fn statements(&mut self) -> Read<()> {
        loop {
            self.r.take(|c| c.is_whitespace() || c == ';');
            if self.r.peek().is_none() {
                return if self.open.is_empty() { Ok(()) } else { Err(Stop::Here) };
            }
            if !self.open.is_empty() && self.r.eat("}") {
                self.open.pop();
                continue;
            }
            if self.r.rest().starts_with("%%") {
                self.end()?;
                continue;
            }
            self.statement()?;
            // `}` may close the namespace on the same line.
            self.r.spaces();
            if self.r.peek() != Some('}') || self.open.is_empty() {
                self.end()?;
            }
        }
    }

    fn statement(&mut self) -> Read<()> {
        if self.r.eat_word("namespace") {
            return self.namespace();
        }
        if self.r.eat_word("class") {
            return self.class();
        }
        if self.r.eat_word("note") {
            self.r.spaces();
            let of = if self.r.eat_word("for") {
                self.r.spaces();
                Some(self.name()?.0)
            } else {
                None
            };
            self.r.spaces();
            let text = self.quoted()?;
            self.notes.push((plain(&text), of, self.open.last().cloned()));
            return Ok(());
        }
        if self.r.eat_word("direction") {
            self.r.spaces();
            let Some((_, d)) = DIRECTIONS.iter().find(|(w, _)| self.r.eat_word(w)) else { return Err(Stop::Here) };
            self.build.direction = *d;
            self.r.take(|c| c != '\n');
            return Ok(());
        }
        // Those above may be in a namespace, and nothing else.
        if !self.open.is_empty() {
            return Err(Stop::Here);
        }
        for word in ["classDef", "cssClass", "style"] {
            if self.r.eat_word(word) {
                match word {
                    "classDef" => self.build.define(&mut self.r),
                    _ => self.build.give(&mut self.r, word == "cssClass"),
                }
                return Ok(());
            }
        }
        for word in ["click", "link", "callback"] {
            if self.r.eat_word(word) {
                self.r.spaces();
                let id = self.name()?.0;
                self.r.spaces();
                if self.r.eat_word("href") || word == "link" {
                    self.r.spaces();
                    let url = self.quoted()?;
                    if let Some(i) = self.places.get(&id) {
                        self.classes[*i].0.link = Some(url);
                    }
                }
                self.r.take(|c| c != '\n');
                return Ok(());
            }
        }
        if self.r.eat_word("accTitle") || self.r.eat_word("accDescr") {
            return self.r.accessible();
        }
        if self.r.eat("<<") {
            let what = self.annotation()?;
            self.r.spaces();
            let i = self.named()?;
            self.annotate(i, what);
            return Ok(());
        }
        self.relation()
    }

    fn quoted(&mut self) -> Read<String> {
        if !self.r.eat("\"") {
            return Err(Stop::Here);
        }
        let text = self.r.take(|c| c != '"').to_owned();
        if self.r.eat("\"") { Ok(text) } else { Err(Stop::Here) }
    }

    /// The rest of `<<interface>>`.
    fn annotation(&mut self) -> Read<String> {
        let what = self.r.take(|c| c != '>' && c != '\n').trim().to_owned();
        if self.r.eat(">>") { Ok(what) } else { Err(Stop::Here) }
    }

    fn annotate(&mut self, i: usize, what: String) {
        if let Body::Class { annotations, .. } = &mut self.classes[i].0.body {
            annotations.push(plain(&what));
        }
    }

    /// `className`: `Shape`, `` `any name` ``, `a.b`, `List~int~`. The name
    /// and what is between the `~`.
    fn name(&mut self) -> Read<(String, String)> {
        let mut name = String::new();
        let mut of = String::new();
        loop {
            if self.r.eat("`") {
                name += self.r.take(|c| c != '`');
                if !self.r.eat("`") {
                    return Err(Stop::Here);
                }
            } else if self.r.eat("~") {
                of = self.r.take(|c| c != '~' && c != '\n').to_owned();
                if !self.r.eat("~") {
                    return Err(Stop::Here);
                }
            } else {
                let rest = self.r.rest();
                let mut chars = rest.char_indices().peekable();
                let mut n = 0;
                while let Some((i, c)) = chars.next() {
                    let double = chars.peek().is_some_and(|(_, d)| *d == c);
                    if !(c.is_alphanumeric() || c == '_' || matches!(c, '-' | '.') && !double) {
                        break;
                    }
                    n = i + c.len_utf8();
                }
                if n == 0 {
                    break;
                }
                name += &rest[..n];
                self.r.at += n;
            }
        }
        if name.is_empty() { Err(Stop::Here) } else { Ok((name, of)) }
    }

    /// One class, made if it is new.
    fn named(&mut self) -> Read<usize> {
        let (name, of) = self.name()?;
        Ok(self.add(&name, &of))
    }

    fn add(&mut self, name: &str, of: &str) -> usize {
        if let Some(i) = self.places.get(name) {
            return *i;
        }
        let of = if of.is_empty() { String::new() } else { format!("<{}>", generic(of)) };
        let body = Body::Class { annotations: Vec::new(), members: Vec::new(), methods: Vec::new() };
        self.classes.push((Node { id: name.to_owned(), text: name.to_owned() + &of, body, ..Node::default() }, None));
        self.places.insert(name.to_owned(), self.classes.len() - 1);
        self.classes.len() - 1
    }

    /// `["label"]`, if there is one.
    fn label(&mut self) -> Read<Option<String>> {
        if !self.r.eat("[") {
            return Ok(None);
        }
        let label = self.quoted()?;
        if self.r.eat("]") { Ok(Some(plain(&label))) } else { Err(Stop::Here) }
    }

    fn namespace(&mut self) -> Read<()> {
        self.r.spaces();
        let name = self.name()?.0;
        self.r.spaces();
        let label = self.label()?;
        self.r.spaces();
        if !self.r.eat("{") {
            return Err(Stop::Here);
        }
        // Each part of `a.b` is one in the other.
        let mut around = self.open.last().cloned();
        let parts: Vec<&str> = name.split('.').collect();
        for (i, part) in parts.iter().enumerate() {
            let id = around.as_ref().map_or_else(|| (*part).to_owned(), |a| format!("{a}.{part}"));
            let label = label.clone().filter(|_| i + 1 == parts.len());
            match self.spaces.iter_mut().find(|s| s.0 == id) {
                Some(s) => s.1 = label.unwrap_or_else(|| s.1.clone()),
                None => self.spaces.push((id.clone(), label.unwrap_or_else(|| plain(part)), around)),
            }
            around = Some(id);
        }
        self.open.extend(around);
        Ok(())
    }

    /// `class Name~T~["label"]:::look <<kind>> { … }`.
    fn class(&mut self) -> Read<()> {
        self.r.spaces();
        let (name, of) = self.name()?;
        let i = self.add(&name, &of);
        if let Some(space) = self.open.last() {
            self.classes[i].1 = Some(space.clone());
        }
        self.r.spaces();
        if let Some(label) = self.label()? {
            let of = if of.is_empty() { String::new() } else { format!("<{}>", generic(&of)) };
            self.classes[i].0.text = label + &of;
        }
        self.r.spaces();
        if self.r.eat(":::") {
            let class = self.r.take(|c| c.is_alphanumeric() || c == '_' || c == '-');
            if class.is_empty() {
                return Err(Stop::Here);
            }
            self.build.given.push((name, Given::Class(class.to_owned())));
        }
        self.r.spaces();
        if self.r.eat("<<") {
            let what = self.annotation()?;
            self.annotate(i, what);
        }
        self.r.spaces();
        if !self.r.eat("{") {
            return Ok(());
        }
        loop {
            let line = self.r.take(|c| !matches!(c, '\n' | '{' | '}')).to_owned();
            self.member(i, &line);
            if self.r.eat("}") {
                return Ok(());
            }
            if !self.r.eat("\n") {
                return Err(Stop::Here);
            }
        }
    }

    /// `addMember`.
    fn member(&mut self, i: usize, line: &str) {
        let line = line.trim();
        let Body::Class { annotations, members, methods } = &mut self.classes[i].0.body else { return };
        if let Some(what) = line.strip_prefix("<<").and_then(|l| l.strip_suffix(">>")) {
            annotations.push(plain(what));
        } else if line.find(')').is_some_and(|n| n > 0) {
            methods.push(method(line));
        } else if !line.is_empty() {
            members.push(property(line));
        }
    }

    fn head(&mut self, left: bool) -> Head {
        let start = self.r.at;
        self.r.spaces();
        for (open, close, head) in HEADS {
            let mark = if left { open } else { close };
            // `o` is a head, `order` is a class.
            if if mark == "o" { self.r.eat_word(mark) || left && (self.r.rest().starts_with("o--") || self.r.rest().starts_with("o..")) && self.r.eat(mark) } else { self.r.eat(mark) } {
                return head;
            }
        }
        self.r.at = start;
        Head::None
    }

    fn bare(&mut self, name: &str) -> String {
        self.bare.push(plain(name));
        format!("interface{}", self.bare.len() - 1)
    }

    /// `A "1" <|-- "many" B : label`, or `A : member`.
    fn relation(&mut self) -> Read<()> {
        let from = self.name()?;
        self.r.spaces();
        if self.r.rest().starts_with(':') && !self.r.rest().starts_with(":::") {
            self.r.at += 1;
            let line = self.r.take(|c| c != '\n').to_owned();
            let i = self.add(&from.0, &from.1);
            self.member(i, &line);
            return Ok(());
        }
        if self.r.eat(":::") {
            let class = self.r.take(|c| c.is_alphanumeric() || c == '_' || c == '-').to_owned();
            self.add(&from.0, &from.1);
            self.build.given.push((from.0, Given::Class(class)));
            return Ok(());
        }
        let near = if self.r.peek() == Some('"') { self.quoted()? } else { String::new() };
        let start = self.head(true);
        self.r.spaces();
        let line = if self.r.eat("--") {
            Line::Solid
        } else if self.r.eat("..") {
            Line::Dotted
        } else {
            return Err(Stop::Here);
        };
        let end = self.head(false);
        self.r.spaces();
        let far = if self.r.peek() == Some('"') { self.quoted()? } else { String::new() };
        self.r.spaces();
        let to = self.name()?;
        // What is joined by a circle is a name, not a class.
        let (from, to) = match (start, end) {
            (Head::Circle, Head::None) => {
                self.add(&to.0, &to.1);
                (self.bare(&from.0), to.0)
            }
            (Head::None, Head::Circle) => {
                self.add(&from.0, &from.1);
                (from.0, self.bare(&to.0))
            }
            _ => {
                self.add(&from.0, &from.1);
                self.add(&to.0, &to.1);
                (from.0, to.0)
            }
        };
        self.r.spaces();
        let text = if self.r.eat(":") { plain(self.r.take(|c| c != '\n').trim()) } else { String::new() };
        let none = |s: String| if s == "none" { String::new() } else { plain(s.trim()) };
        self.build.edges.push((from, to, Edge { text, line, start, end, ends: [none(near), none(far)], length: 1, ..Edge::default() }));
        Ok(())
    }

    /// `getData`: the namespaces, the classes, the notes and the names.
    fn finish(mut self) -> Result<Chart, Error> {
        let mut put = |node: Node, parent: Option<String>| {
            self.build.nodes.push(node);
            self.build.parents.push(parent);
        };
        for (id, text, around) in self.spaces {
            put(Node { id, text, subgraph: true, ..Node::default() }, around);
        }
        for (node, space) in self.classes {
            put(node, space);
        }
        let mut edges = Vec::new();
        for (i, (text, of, space)) in self.notes.into_iter().enumerate() {
            let id = format!("note{i}");
            put(Node { id: id.clone(), text, body: Body::Note, ..Node::default() }, space);
            if let Some(of) = of.filter(|of| self.places.contains_key(of)) {
                edges.push((id, of, Edge { line: Line::Dotted, length: 1, ..Edge::default() }));
            }
        }
        for (i, text) in self.bare.into_iter().enumerate() {
            put(Node { id: format!("interface{i}"), text, body: Body::Bare, ..Node::default() }, None);
        }
        edges.append(&mut self.build.edges);
        self.build.edges = edges;
        self.build.finish()
    }
}

/// `parseGenericTypes`: `List~int~` as `List<int>`.
fn generic(text: &str) -> String {
    let marks: Vec<usize> = text.match_indices('~').map(|(i, _)| i).collect();
    let mut out: Vec<char> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for (i, c) in text.char_indices() {
        if c != '~' {
            out.push(c);
            continue;
        }
        let opens = text[i + 1..].starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '(' | '[' | '?')) && marks.iter().any(|m| *m > i);
        if opens || open.is_empty() {
            open.push(out.len());
            out.push('~');
        } else if let Some(at) = open.pop() {
            out[at] = '<';
            out.push('>');
        }
    }
    out.into_iter().collect()
}

/// Without the `*` or `$` after it, for abstract and static: those are in
/// italics and underlined, which a text here cannot be.
fn unclassified(text: &str) -> &str {
    let text = text.trim_end();
    text.strip_suffix(['*', '$']).unwrap_or(text)
}

/// What a member starts with, and the rest.
fn visibility(text: &str) -> (&str, &str) {
    text.split_at(usize::from(text.starts_with(['#', '+', '~', '-'])))
}

fn property(line: &str) -> String {
    let (seen, rest) = visibility(line);
    let name = unclassified(rest);
    // A space after it is kept.
    let space = if name.starts_with(' ') { " " } else { "" };
    plain(&format!("{seen}{space}{}", generic(name.trim()))).trim().to_owned()
}

fn method(line: &str) -> String {
    let (seen, rest) = visibility(line);
    let Some((open, close)) = rest.rfind(')').and_then(|close| Some((rest[..close].rfind('(')?, close))) else { return property(line) };
    let (name, of, after) = (&rest[..open], &rest[open + 1..close], rest[close + 1..].trim());
    // The mark is before what it returns, or after.
    let returns = unclassified(after.strip_prefix(['*', '$']).unwrap_or(after)).trim();
    let space = if name.starts_with(' ') { " " } else { "" };
    let mut text = format!("{seen}{space}{}({})", generic(name.trim()), generic(of.trim()));
    if !returns.is_empty() {
        text += &format!(" : {}", generic(returns));
    }
    plain(&text).trim().to_owned()
}
