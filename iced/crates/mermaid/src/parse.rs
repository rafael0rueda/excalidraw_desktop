//! Reading a flowchart's text, as Mermaid 11's grammar (`flow.jison`) and
//! what it calls (`flowDb.ts`) do.

use crate::read::{plain, strip, style, unmark, Error, Read, Reader, Stop, LONGEST};
use crate::{Chart, Direction, Edge, Head, Line, Node, Shape, Style};
use std::collections::HashMap;

/// `maxEdges`.
const MOST_EDGES: usize = 500;
/// Subgraphs in subgraphs: each level makes the layout several times larger.
const DEEPEST: usize = 10;

pub fn parse(text: &str) -> Result<Chart, Error> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let (text, skipped) = strip(&text);
    let mut p = Parser { r: Reader::new(&text), chart: Chart::default(), places: HashMap::new(), classes: HashMap::new(), given: Vec::new(), edge_ids: Vec::new(), groups: Vec::new(), open: Vec::new() };
    if !p.header() {
        return Err(Error::NotAChart);
    }
    if text.len() > LONGEST {
        return Err(Error::TooLarge);
    }
    match p.statements(0) {
        Ok(()) => p.finish(),
        Err(Stop::TooLarge) => Err(Error::TooLarge),
        Err(Stop::Here) => Err(Error::Line(skipped + p.r.line())),
    }
}

/// A subgraph as written: what it holds, by id.
struct Group {
    id: String,
    title: String,
    holds: Vec<String>,
    direction: Option<Direction>,
}

struct Parser<'a> {
    r: Reader<'a>,
    chart: Chart,
    places: HashMap<String, usize>,
    classes: HashMap<String, Style>,
    /// `class A hot`: ids and the classes given to them, in order.
    given: Vec<(String, Given)>,
    edge_ids: Vec<String>,
    /// The subgraphs closed so far.
    groups: Vec<Group>,
    /// What the ones open hold so far.
    open: Vec<(Vec<String>, Option<Direction>)>,
}

enum Given {
    Class(String),
    Style(Style),
}

/// A link: its line, its heads and its length, and its text if it was in it.
struct Link {
    line: Line,
    start: Head,
    end: Head,
    length: usize,
    text: String,
}

const DIRECTIONS: [(&str, Direction); 6] = [("TB", Direction::Down), ("TD", Direction::Down), ("BT", Direction::Up), ("LR", Direction::Right), ("RL", Direction::Left), ("BR", Direction::Down)];

/// How a shape opens and closes, those that start alike the longest first.
const SHAPES: [(&str, &str, Shape); 16] = [
    ("(((", ")))", Shape::DoubleCircle),
    ("((", "))", Shape::Circle),
    ("([", "])", Shape::Stadium),
    ("(-", "-)", Shape::Ellipse),
    ("(", ")", Shape::Round),
    ("[[", "]]", Shape::Subroutine),
    ("[(", ")]", Shape::Cylinder),
    ("[/", "/]", Shape::LeanRight),
    ("[/", "\\]", Shape::Trapezoid),
    ("[\\", "\\]", Shape::LeanLeft),
    ("[\\", "/]", Shape::InvertedTrapezoid),
    ("[", "]", Shape::Box),
    ("{{", "}}", Shape::Hexagon),
    ("{", "}", Shape::Diamond),
    (">", "]", Shape::Odd),
    ("", "", Shape::Box),
];

impl<'a> Parser<'a> {
    fn header(&mut self) -> bool {
        self.r.any_space();
        if !["flowchart-elk", "flowchart", "graph"].iter().any(|w| self.r.eat_word(w)) {
            return false;
        }
        self.r.spaces();
        let found = DIRECTIONS.iter().find(|(w, _)| self.r.eat_word(w)).map(|(_, d)| *d);
        self.chart.direction = match found {
            Some(d) => d,
            None if self.r.eat("<") => Direction::Left,
            None if self.r.eat(">") => Direction::Right,
            None if self.r.eat("^") => Direction::Up,
            None => {
                self.r.eat_word("v");
                Direction::Down
            }
        };
        self.r.spaces();
        self.ends()
    }

    /// The end of a statement.
    fn ends(&self) -> bool {
        matches!(self.r.peek(), None | Some('\n' | ';'))
    }

    fn end(&mut self) -> Read<()> {
        self.r.spaces();
        if self.ends() {
            Ok(())
        } else {
            Err(Stop::Here)
        }
    }

    /// Up to the end of the text, or of the subgraph.
    fn statements(&mut self, depth: usize) -> Read<()> {
        loop {
            self.r.take(|c| c.is_whitespace() || c == ';');
            if self.r.peek().is_none() {
                return if depth == 0 { Ok(()) } else { Err(Stop::Here) };
            }
            let start = self.r.at;
            if depth > 0 && self.r.eat_word("end") {
                return self.end();
            }
            // Any of these may be how a node's id starts: then it is one.
            let known = self.known(depth)?;
            if !known {
                self.r.at = start;
                self.nodes()?;
            }
            self.end()?;
        }
    }

    /// A statement that starts with a word for it.
    fn known(&mut self, depth: usize) -> Read<bool> {
        if self.r.eat_word("subgraph") && !self.is_id() {
            self.subgraph(depth)?;
            return Ok(true);
        }
        for word in ["direction", "style", "linkStyle", "classDef", "class", "click"] {
            if self.r.eat_word(word) {
                if !matches!(self.r.peek(), Some(' ' | '\t')) {
                    return Ok(false);
                }
                self.r.spaces();
                return match word {
                    "direction" => {
                        let Some((_, d)) = DIRECTIONS.iter().find(|(w, _)| self.r.eat_word(w)) else { return Ok(false) };
                        if let Some(open) = self.open.last_mut() {
                            open.1 = Some(*d);
                        }
                        self.line_rest();
                        Ok(true)
                    }
                    // Links are drawn as they are: Excalidraw's take no
                    // colours either.
                    "linkStyle" => {
                        self.line_rest();
                        Ok(true)
                    }
                    "click" => self.click(),
                    _ => self.styles(word),
                };
            }
        }
        for word in ["accTitle", "accDescr"] {
            if self.r.eat_word(word) {
                self.r.spaces();
                if self.r.eat("{") {
                    self.r.take(|c| c != '}');
                    return if self.r.eat("}") { Ok(true) } else { Err(Stop::Here) };
                }
                if self.r.eat(":") {
                    self.r.take(|c| c != '\n');
                    return Ok(true);
                }
                return Ok(false);
            }
        }
        Ok(false)
    }

    /// Whether what follows goes on an id.
    fn is_id(&self) -> bool {
        !matches!(self.r.peek(), None | Some(' ' | '\t' | '\n' | ';' | '"' | '['))
    }

    fn line_rest(&mut self) -> &'a str {
        self.r.take(|c| c != '\n' && c != ';')
    }

    /// `style`, `classDef` and `class`.
    fn styles(&mut self, word: &str) -> Read<bool> {
        let ids = self.r.take(|c| !c.is_whitespace() && c != ';');
        self.r.spaces();
        let what = self.line_rest().trim();
        if ids.is_empty() || what.is_empty() {
            return Err(Stop::Here);
        }
        match word {
            "style" => {
                self.node(ids);
                self.given.push((ids.to_owned(), Given::Style(style(what))));
            }
            "classDef" => {
                for id in ids.split(',') {
                    self.classes.entry(id.to_owned()).or_default().add(&style(what));
                }
            }
            _ => self.given.extend(ids.split(',').map(|id| (id.to_owned(), Given::Class(what.to_owned())))),
        }
        Ok(true)
    }

    /// `click A "url"`, `click A href "url"`; a call to a function is let be.
    fn click(&mut self) -> Read<bool> {
        let ids = self.r.take(|c| !c.is_whitespace() && c != ';');
        self.r.spaces();
        let href = self.r.eat_word("href");
        self.r.spaces();
        if self.r.eat("\"") {
            let url = self.r.take(|c| c != '"').to_owned();
            if !self.r.eat("\"") {
                return Err(Stop::Here);
            }
            for id in ids.split(',') {
                if let Some(i) = self.places.get(id) {
                    self.chart.nodes[*i].link = Some(url.clone());
                }
            }
        } else if href {
            return Err(Stop::Here);
        }
        self.line_rest();
        Ok(true)
    }

    fn subgraph(&mut self, depth: usize) -> Read<()> {
        if depth >= DEEPEST {
            return Err(Stop::TooLarge);
        }
        self.r.spaces();
        let start = self.r.at;
        let quoted = self.r.peek() == Some('"');
        let (id, title) = if quoted {
            let title = self.text("")?;
            // Its own id, unless it has spaces, or a title after it.
            (title.clone(), title)
        } else {
            self.r.take(|c| !matches!(c, '\n' | ';' | '['));
            let written = self.r.s[start..self.r.at].trim();
            (written.to_owned(), written.to_owned())
        };
        self.r.spaces();
        let titled = self.r.eat("[");
        let title = if titled { self.text("]")? } else { title };
        self.end()?;
        self.open.push((Vec::new(), None));
        self.statements(depth + 1)?;
        let (holds, direction) = self.open.pop().unwrap_or_default();
        let id = if id.is_empty() || !titled && id.contains(char::is_whitespace) { format!("subGraph{}", self.groups.len()) } else { id };
        if let Some(open) = self.open.last_mut() {
            open.0.push(id.clone());
        }
        // What an earlier subgraph has stays there.
        let mut own: Vec<String> = Vec::new();
        for h in holds {
            if h != id && !own.contains(&h) && !self.groups.iter().any(|g| g.holds.contains(&h)) {
                own.push(h);
            }
        }
        self.groups.push(Group { id, title: plain(&title), holds: own, direction });
        Ok(())
    }

    /// The place of the node called `id`, made if it is new.
    fn node(&mut self, id: &str) -> usize {
        if let Some(i) = self.places.get(id) {
            return *i;
        }
        let i = self.chart.nodes.len();
        self.chart.nodes.push(Node { id: id.to_owned(), text: plain(id), ..Node::default() });
        self.places.insert(id.to_owned(), i);
        i
    }

    /// Nodes, and links between them: `A & B --> C`.
    fn nodes(&mut self) -> Read<()> {
        // `e1@{ animate: true }` says something of an edge.
        if let Some((id, rest)) = self.r.rest().split_once("@{") {
            if self.edge_ids.iter().any(|e| e == id) {
                self.r.at = self.r.s.len() - rest.len();
                self.r.take(|c| c != '}');
                return if self.r.eat("}") { Ok(()) } else { Err(Stop::Here) };
            }
        }
        let mut from = self.some_nodes()?;
        while let Some(link) = self.link()? {
            let to = self.some_nodes()?;
            for a in &from {
                for b in &to {
                    if self.chart.edges.len() >= MOST_EDGES {
                        return Err(Stop::TooLarge);
                    }
                    self.chart.edges.push(Edge { from: *a, to: *b, text: link.text.clone(), line: link.line, start: link.start, end: link.end, length: link.length });
                }
            }
            from = to;
        }
        Ok(())
    }

    fn some_nodes(&mut self) -> Read<Vec<usize>> {
        let mut all = vec![self.one_node()?];
        loop {
            let start = self.r.at;
            self.r.spaces();
            if self.r.at > start && self.r.eat("&") {
                self.r.spaces();
                all.push(self.one_node()?);
            } else {
                self.r.at = start;
                return Ok(all);
            }
        }
    }

    fn one_node(&mut self) -> Read<usize> {
        let id = self.id();
        if id.is_empty() {
            return Err(Stop::Here);
        }
        let i = self.node(id);
        if let Some(open) = self.open.last_mut() {
            open.0.push(id.to_owned());
        }
        if self.r.rest().starts_with(['(', '[', '{', '>']) {
            let start = self.r.at;
            let mut read = None;
            for (open, close, shape) in SHAPES {
                self.r.at = start;
                if !open.is_empty() && self.r.eat(open) {
                    if let Ok(text) = self.text(close) {
                        read = Some((text, shape));
                        break;
                    }
                }
            }
            let Some((text, shape)) = read else {
                self.r.at = start;
                return Err(Stop::Here);
            };
            self.chart.nodes[i].text = plain(&text);
            self.chart.nodes[i].shape = shape;
        }
        if self.r.eat("@{") {
            self.properties(i)?;
        }
        while self.r.eat(":::") {
            let class = self.r.take(|c| c.is_alphanumeric() || c == '_' || c == '-');
            if class.is_empty() {
                return Err(Stop::Here);
            }
            self.given.push((id.to_owned(), Given::Class(class.to_owned())));
        }
        if self.r.eat("@{") {
            self.properties(i)?;
        }
        Ok(i)
    }

    /// `NODE_STRING` and what else an id may be of. It ends where a link
    /// could start.
    fn id(&mut self) -> &'a str {
        let rest = self.r.rest();
        let mut chars = rest.char_indices().peekable();
        let mut end = rest.len();
        while let Some((i, c)) = chars.next() {
            let next = chars.peek().map(|(_, c)| *c);
            let within = match c {
                '-' => !matches!(next, None | Some('>' | '-' | '.')),
                '=' => next != Some('='),
                ':' => !rest[i..].starts_with(":::"),
                '!' | '#' | '$' | '%' | '&' | '\'' | '*' | '+' | '.' | '`' | '?' | '\\' | '_' | '/' | ',' => true,
                c => c.is_alphanumeric(),
            };
            if !within {
                end = i;
                break;
            }
        }
        self.r.at += end;
        &rest[..end]
    }

    /// The text of a shape or a link up to `close`, which is taken too. With
    /// brackets in it, it must be in quotes.
    fn text(&mut self, close: &str) -> Read<String> {
        let start = self.r.at;
        self.r.any_space();
        if self.r.eat("\"") {
            let markdown = self.r.eat("`");
            let end = if markdown { "`\"" } else { "\"" };
            if let Some(n) = self.r.rest().find(end) {
                let text = &self.r.rest()[..n];
                self.r.at += n + end.len();
                if !close.is_empty() {
                    self.r.any_space();
                }
                if self.r.eat(close) {
                    return Ok(if markdown { unmark(text) } else { text.to_owned() });
                }
            }
            return Err(Stop::Here);
        }
        self.r.at = start;
        let slanted = close == "/]" || close == "\\]";
        let rest = self.r.rest();
        for (i, c) in rest.char_indices() {
            if rest[i..].starts_with(close) && !close.is_empty() {
                self.r.at += i + close.len();
                let text = rest[..i].trim();
                return if text.is_empty() { Err(Stop::Here) } else { Ok(text.to_owned()) };
            }
            if matches!(c, '[' | ']' | '(' | ')' | '{' | '}' | '"') || !slanted && c == '|' {
                break;
            }
        }
        Err(Stop::Here)
    }

    /// `@{ shape: cyl, label: "Store" }`.
    fn properties(&mut self, node: usize) -> Read<()> {
        loop {
            self.r.take(|c| c.is_whitespace() || c == ',');
            if self.r.eat("}") {
                return Ok(());
            }
            let key = self.r.take(|c| c.is_alphanumeric() || c == '_' || c == '-');
            self.r.spaces();
            if key.is_empty() || !self.r.eat(":") {
                return Err(Stop::Here);
            }
            self.r.spaces();
            let value = match self.r.peek() {
                Some(q @ ('"' | '\'')) => {
                    self.r.at += 1;
                    let v = self.r.take(|c| c != q);
                    if !self.r.eat(&q.to_string()) {
                        return Err(Stop::Here);
                    }
                    v
                }
                _ => self.r.take(|c| !matches!(c, ',' | '\n' | '}')).trim(),
            };
            match key {
                "label" => self.chart.nodes[node].text = plain(&unmark(value)),
                "shape" => self.chart.nodes[node].shape = shape(value),
                _ => {}
            }
        }
    }

    /// A link to the next nodes, on this line or the next.
    fn link(&mut self) -> Read<Option<Link>> {
        let start = self.r.at;
        self.r.spaces();
        // `e1@-->`: an id of its own.
        let word = self.r.take(|c| !c.is_whitespace() && c != '"' && c != '@');
        let named = !word.is_empty() && self.r.eat("@") && !matches!(self.r.peek(), None | Some('{' | '"'));
        if !named {
            self.r.at = start;
        }
        self.r.any_space();
        let from = self.r.at;
        let head = |c: Option<char>| match c {
            Some('<' | '>') => Head::Arrow,
            Some('x') => Head::Cross,
            Some('o') => Head::Circle,
            _ => Head::None,
        };
        let first = head(self.r.peek().filter(|c| *c != '>'));
        if first != Head::None {
            self.r.at += 1;
        }
        let body = self.r.at;
        let Some(mut link) = self.whole_link() else {
            self.r.at = body;
            // Or its text is in it: `-- text -->`.
            let Some((line, _)) = [(Line::Solid, "--"), (Line::Thick, "=="), (Line::Dotted, "-.")].into_iter().find(|(_, s)| self.r.eat(s)) else {
                self.r.at = start;
                return if named { Err(Stop::Here) } else { Ok(None) };
            };
            let (text, mut link) = self.link_text(line)?;
            link.text = plain(&text);
            link.start = first;
            return self.finish_link(link, first);
        };
        if link.line == Line::Invisible && first != Head::None {
            self.r.at = from;
            return Err(Stop::Here);
        }
        link.start = first;
        if named {
            self.edge_ids.push(word.to_owned());
        }
        self.r.any_space();
        if self.r.eat("|") {
            link.text = plain(&self.text("|")?);
        }
        self.finish_link(link, first)
    }

    /// Two heads are the same, or it is no link.
    fn finish_link(&mut self, mut link: Link, first: Head) -> Read<Option<Link>> {
        self.r.any_space();
        if first != Head::None && link.end == Head::None {
            // `x---`: the head is not drawn.
            link.start = Head::None;
        } else if first != Head::None && first != link.end {
            return Err(Stop::Here);
        }
        Ok(Some(link))
    }

    /// A link without its first head: `-->`, `===`, `-.->`, `~~~`.
    fn whole_link(&mut self) -> Option<Link> {
        let rest = self.r.rest();
        let count = |s: &str, c: char| s.len() - s.trim_start_matches(c).len();
        let head = |s: &str| match s.chars().next() {
            Some('>') => Some(Head::Arrow),
            Some('x') => Some(Head::Cross),
            Some('o') => Some(Head::Circle),
            _ => None,
        };
        let link = |line, end: Option<Head>, length| Link { line, start: Head::None, end: end.unwrap_or_default(), length, text: String::new() };
        for (c, line) in [('-', Line::Solid), ('=', Line::Thick)] {
            let n = count(rest, c);
            let end = head(&rest[n..]);
            if n >= 2 && (n >= 3 || end.is_some()) {
                self.r.at += n + usize::from(end.is_some());
                return Some(link(line, end, if end.is_some() { n - 1 } else { n - 2 }));
            }
        }
        let n = count(rest, '~');
        if n >= 3 {
            self.r.at += n;
            return Some(link(Line::Invisible, None, n - 2));
        }
        let dash = count(rest, '-').min(1);
        let dots = count(&rest[dash..], '.');
        let after = &rest[dash + dots..];
        if dots > 0 && after.starts_with('-') {
            let end = head(&after[1..]);
            self.r.at += dash + dots + 1 + usize::from(end.is_some());
            return Some(link(Line::Dotted, end, dots));
        }
        None
    }

    /// The text within a link, and the rest of the link.
    fn link_text(&mut self, line: Line) -> Read<(String, Link)> {
        self.r.any_space();
        let quoted = if self.r.peek() == Some('"') { Some(self.text("")?) } else { None };
        self.r.any_space();
        let start = self.r.at;
        let rest = self.r.rest();
        for (i, c) in rest.char_indices() {
            if c == '\n' && rest[i..].trim_start().is_empty() {
                break;
            }
            let starts = match line {
                Line::Thick => c == '=',
                Line::Dotted => c == '.' || c == '-',
                _ => c == '-',
            };
            if !starts {
                continue;
            }
            self.r.at = start + i;
            if let Some(link) = self.whole_link().filter(|l| l.line == line) {
                let text = match quoted {
                    Some(q) => q,
                    None => rest[..i].trim().to_owned(),
                };
                return if text.is_empty() { Err(Stop::Here) } else { Ok((text, link)) };
            }
        }
        self.r.at = start;
        Err(Stop::Here)
    }

    /// The subgraphs among the nodes, and the styles where they belong.
    fn finish(mut self) -> Result<Chart, Error> {
        let groups = std::mem::take(&mut self.groups);
        // A node of the same name is the subgraph itself.
        let mut old: Vec<Node> = std::mem::take(&mut self.chart.nodes);
        let named = |id: &str| groups.iter().rposition(|g| g.id == id);
        let mut places = vec![0; old.len()];
        let mut nodes: Vec<Node> = Vec::new();
        for (i, n) in old.iter_mut().enumerate() {
            if named(&n.id).is_none() {
                places[i] = nodes.len();
                nodes.push(std::mem::take(n));
            }
        }
        let shapes = nodes.len();
        for (i, n) in old.iter().enumerate() {
            if let Some(g) = named(&n.id) {
                places[i] = shapes + g;
            }
        }
        for g in &groups {
            nodes.push(Node { id: g.id.clone(), text: g.title.clone(), subgraph: true, direction: g.direction, ..Node::default() });
        }
        let place = |id: &str| named(id).map(|g| shapes + g).or_else(|| self.places.get(id).map(|i| places[*i]));
        for (g, group) in groups.iter().enumerate() {
            for h in &group.holds {
                let Some(i) = place(h) else { continue };
                // Two that name each other: neither can be in itself.
                let mut around = Some(shapes + g);
                while let Some(a) = around.filter(|a| *a != i) {
                    around = nodes[a].parent;
                }
                if around.is_none() {
                    nodes[i].parent = Some(shapes + g);
                }
            }
        }
        if let Some(all) = self.classes.get("default") {
            nodes[..shapes].iter_mut().for_each(|n| n.style.add(all));
        }
        // Its own style goes before a class's, whichever is written first.
        for own in [false, true] {
            for (id, given) in &self.given {
                let Some(i) = place(id) else { continue };
                match given {
                    Given::Class(c) if !own => {
                        if let Some(s) = self.classes.get(c) {
                            nodes[i].style.add(s);
                        }
                    }
                    Given::Style(s) if own => nodes[i].style.add(s),
                    _ => {}
                }
            }
        }
        for e in &mut self.chart.edges {
            (e.from, e.to) = (places[e.from], places[e.to]);
        }
        self.chart.nodes = nodes;
        Ok(self.chart)
    }
}

/// The new names for shapes. One of a kind there is no shape for is a box.
fn shape(name: &str) -> Shape {
    match name {
        "rounded" | "event" => Shape::Round,
        "stadium" | "pill" | "terminal" => Shape::Stadium,
        "subroutine" | "subprocess" | "subproc" | "framed-rectangle" | "fr-rect" => Shape::Subroutine,
        "cyl" | "cylinder" | "database" | "db" => Shape::Cylinder,
        "circle" | "circ" => Shape::Circle,
        "dbl-circ" | "double-circle" | "doublecircle" => Shape::DoubleCircle,
        "ellipse" => Shape::Ellipse,
        "diamond" | "diam" | "decision" | "question" => Shape::Diamond,
        "hex" | "hexagon" | "prepare" => Shape::Hexagon,
        "odd" => Shape::Odd,
        "lean-r" | "lean-right" | "in-out" => Shape::LeanRight,
        "lean-l" | "lean-left" | "out-in" => Shape::LeanLeft,
        "trap-b" | "trapezoid" | "trapezoid-bottom" | "priority" => Shape::Trapezoid,
        "trap-t" | "inv-trapezoid" | "trapezoid-top" | "manual" => Shape::InvertedTrapezoid,
        _ => Shape::Box,
    }
}
