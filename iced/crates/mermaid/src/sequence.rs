//! Sequence diagrams: read as Mermaid 11's grammar (`sequenceDiagram.jison`)
//! and what it calls (`sequenceDb.ts`) do, and laid out where
//! `sequenceRenderer.ts` puts things.

use crate::read::{entity, plain, strip, Error, Read, Reader, Stop, LONGEST};
use crate::Head;
use std::collections::HashMap;

/// Who takes part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Actor {
    pub id: String,
    pub text: String,
    /// Drawn as a person, not as a box.
    pub person: bool,
    /// The `box` it is in.
    pub group: Option<usize>,
    pub wrap: bool,
    /// The message that creates it, and the one that destroys it, by their
    /// places among the events.
    pub created: Option<usize>,
    pub destroyed: Option<usize>,
}

/// A `box` around some of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub text: String,
    pub fill: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Message {
    pub from: usize,
    pub to: usize,
    pub text: String,
    pub wrap: bool,
    pub dotted: bool,
    pub start: Head,
    pub end: Head,
    /// Room left for the heads.
    gaps: [f64; 2],
    /// It starts what `to` is busy with.
    activate: bool,
    /// `()`: a dot where it leaves, and where it comes to.
    pub dots: [bool; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Over,
}

/// What happens, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Message(Message),
    Note { side: Side, of: [usize; 2], text: String, wrap: bool },
    Activate(usize),
    Deactivate(usize),
    /// A frame, such as `loop`. That of `rect` is a colour behind.
    Open { kind: &'static str, text: String },
    /// `else`, `and`, `option`.
    Section(String),
    Close,
    /// `autonumber`: from which on, how far apart, and whether shown.
    Number { start: Option<f64>, step: Option<f64>, shown: bool },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sequence {
    pub actors: Vec<Actor>,
    pub groups: Vec<Group>,
    pub events: Vec<Event>,
}

/// Arrows: as written, whether dotted, the heads, and the room for them.
/// The longest that start alike go first.
const ARROWS: [(&str, bool, Head, Head, [f64; 2]); 26] = {
    use Head::{Arrow, Cross, None};
    const LINE: [f64; 2] = [0.0; 2];
    const END: [f64; 2] = [0.0, 3.0];
    const START: [f64; 2] = [3.0, 0.0];
    [
        ("<<-->>", true, Arrow, Arrow, [3.0; 2]),
        ("<<->>", false, Arrow, Arrow, [3.0; 2]),
        ("-->>", true, None, Arrow, END),
        ("->>", false, None, Arrow, END),
        ("--|\\", true, None, Arrow, END),
        ("--|/", true, None, Arrow, END),
        ("--\\\\", true, None, Arrow, LINE),
        ("--//", true, None, Arrow, LINE),
        ("-->", true, None, None, LINE),
        ("--x", true, None, Cross, END),
        ("--)", true, None, Arrow, END),
        ("->", false, None, None, LINE),
        ("-x", false, None, Cross, END),
        ("-)", false, None, Arrow, END),
        ("-|\\", false, None, Arrow, END),
        ("-|/", false, None, Arrow, END),
        ("-\\\\", false, None, Arrow, LINE),
        ("-//", false, None, Arrow, LINE),
        ("/|--", true, Arrow, None, START),
        ("\\|--", true, Arrow, None, START),
        ("//--", true, Arrow, None, LINE),
        ("\\\\--", true, Arrow, None, LINE),
        ("/|-", false, Arrow, None, START),
        ("\\|-", false, Arrow, None, START),
        ("//-", false, Arrow, None, LINE),
        ("\\\\-", false, Arrow, None, LINE),
    ]
};

const FRAMES: [&str; 8] = ["loop", "rect", "opt", "alt", "par_over", "par", "critical", "break"];

/// `is_color` tells `box Aqua Team` from `box The team`.
pub fn parse(text: &str, is_color: &dyn Fn(&str) -> bool) -> Result<Sequence, Error> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let (text, skipped) = strip(&text);
    let mut p = Parser { r: Reader::new(&text), is_color, made: Sequence::default(), places: HashMap::new(), open: Vec::new(), within: None, busy: Vec::new(), created: None, destroyed: None };
    p.r.any_space();
    if !p.r.eat_any("sequenceDiagram") || !p.end() {
        return Err(Error::NotAChart);
    }
    if text.len() > LONGEST {
        return Err(Error::TooLarge);
    }
    match p.statements() {
        Ok(()) => Ok(p.made),
        Err(Stop::TooLarge) => Err(Error::TooLarge),
        Err(Stop::Here) => Err(Error::Line(skipped + p.r.line())),
    }
}

struct Parser<'a> {
    r: Reader<'a>,
    is_color: &'a dyn Fn(&str) -> bool,
    made: Sequence,
    places: HashMap<String, usize>,
    /// The frames open.
    open: Vec<&'static str>,
    /// The `box` open.
    within: Option<usize>,
    /// By actor, how many times over it is active.
    busy: Vec<usize>,
    /// Those the next message has to be to, or to or from.
    created: Option<usize>,
    destroyed: Option<usize>,
}

impl Parser<'_> {
    /// Past the end of a statement and a comment, if this is it.
    fn end(&mut self) -> bool {
        self.r.spaces();
        if self.r.peek() == Some('#') {
            self.r.take(|c| c != '\n');
        }
        matches!(self.r.peek(), None | Some('\n' | ';'))
    }

    /// What is left of the statement. A `#` that is not of `#quot;` starts a
    /// comment.
    fn rest(&mut self) -> String {
        let rest = self.r.rest();
        let mut n = 0;
        while let Some(c) = rest[n..].chars().next() {
            match entity(&rest[n..]) {
                Some((_, len)) if c == '#' => n += len,
                _ if matches!(c, '\n' | ';' | '#') => break,
                _ => n += c.len_utf8(),
            }
        }
        self.r.at += n;
        rest[..n].trim().to_owned()
    }

    /// The same, as a text to show, and whether it asks to be wrapped.
    fn text(&mut self) -> (String, bool) {
        let rest = self.rest();
        let (mut text, mut wrap) = (rest.as_str(), false);
        let bare = text.strip_prefix(':').unwrap_or(text);
        for (word, on) in [("wrap:", true), ("nowrap:", false)] {
            if let Some(t) = bare.strip_prefix(word) {
                (text, wrap) = (t, on);
            }
        }
        (plain(text), wrap)
    }

    fn statements(&mut self) -> Read<()> {
        loop {
            self.r.take(|c| c.is_whitespace() || c == ';');
            if self.r.peek().is_none() {
                return if self.open.is_empty() && self.within.is_none() { Ok(()) } else { Err(Stop::Here) };
            }
            if self.r.peek() == Some('#') {
                self.r.take(|c| c != '\n');
                continue;
            }
            self.statement()?;
            if !self.end() {
                return Err(Stop::Here);
            }
        }
    }

    fn statement(&mut self) -> Read<()> {
        if self.r.eat_any("end") {
            return match self.within.take() {
                Some(_) => Ok(()),
                None if self.open.pop().is_some() => {
                    self.made.events.push(Event::Close);
                    Ok(())
                }
                None => Err(Stop::Here),
            };
        }
        let create = self.r.eat_any("create");
        self.r.spaces();
        for (word, person) in [("participant", false), ("actor", true)] {
            if self.r.eat_any(word) {
                return self.participant(person, create);
            }
        }
        // Nothing else goes in a `box`, or is created.
        if create || self.within.is_some() {
            return Err(Stop::Here);
        }
        if self.r.eat_any("destroy") {
            let i = self.named()?;
            self.destroyed = Some(i);
            return Ok(());
        }
        if self.r.eat_any("box") {
            if !self.open.is_empty() {
                return Err(Stop::Here);
            }
            let group = self.group();
            self.within = Some(self.made.groups.len());
            self.made.groups.push(group);
            return Ok(());
        }
        if let Some(kind) = FRAMES.into_iter().find(|w| self.r.eat_any(w)) {
            let text = if kind == "rect" { self.rest() } else { self.text().0 };
            self.open.push(kind);
            let kind = if kind == "par_over" { "par" } else { kind };
            self.made.events.push(Event::Open { kind, text });
            return Ok(());
        }
        for (word, of) in [("else", "alt"), ("and", "par"), ("option", "critical")] {
            if self.r.eat_any(word) {
                if self.open.last().is_none_or(|k| *k != of && (of, *k) != ("par", "par_over")) {
                    return Err(Stop::Here);
                }
                let text = self.text().0;
                self.made.events.push(Event::Section(text));
                return Ok(());
            }
        }
        for (word, on) in [("activate", true), ("deactivate", false)] {
            if self.r.eat_any(word) {
                let i = self.named()?;
                return self.activate(i, on);
            }
        }
        if self.r.eat_any("note") {
            return self.note();
        }
        if self.r.eat_any("autonumber") {
            return self.number();
        }
        // Links in a menu, and what is not shown.
        for word in ["links", "link", "properties", "details"] {
            if self.r.eat_any(word) {
                self.r.spaces();
                let id = self.id();
                if !self.r.rest().starts_with(':') {
                    return Err(Stop::Here);
                }
                self.actor(&id)?;
                self.r.take(|c| c != '\n');
                return Ok(());
            }
        }
        if self.r.eat_any("title") {
            if !matches!(self.r.peek(), Some(':' | ' ' | '\t')) {
                return Err(Stop::Here);
            }
            self.rest();
            return Ok(());
        }
        if self.r.eat_any("accTitle") || self.r.eat_any("accDescr") {
            return self.r.accessible();
        }
        self.message()
    }

    /// Those mentioned are there too, in the order they are.
    fn actor(&mut self, id: &str) -> Read<usize> {
        let id = id.trim();
        if id.is_empty() {
            return Err(Stop::Here);
        }
        let i = *self.places.entry(id.to_owned()).or_insert(self.made.actors.len());
        if i == self.made.actors.len() {
            self.made.actors.push(Actor { id: id.to_owned(), text: plain(id), group: self.within, ..Actor::default() });
            self.busy.push(0);
        } else if self.within.is_some() {
            let group = &mut self.made.actors[i].group;
            if group.is_some_and(|g| Some(g) != self.within) {
                return Err(Stop::Here);
            }
            *group = self.within;
        }
        Ok(i)
    }

    /// One that is all that is left of the statement.
    fn named(&mut self) -> Read<usize> {
        self.r.spaces();
        let id = self.id();
        self.actor(&id)
    }

    /// `ACTOR`: up to an arrow, a comma, a colon or the end.
    fn id(&mut self) -> String {
        let rest = self.r.rest();
        let mut n = 0;
        for (i, c) in rest.char_indices() {
            let r = &rest[i..];
            let within = !matches!(c, '+' | '<' | '>' | ':' | '\n' | ',' | ';' | '#') && !r.starts_with("()");
            if !within || i > 0 && ARROWS.iter().any(|a| r.starts_with(a.0) || r.to_ascii_lowercase().starts_with(a.0) && a.0.ends_with('x')) || i == 0 && matches!(c, '/' | '\\' | '(' | ')') {
                break;
            }
            n = i + c.len_utf8();
        }
        self.r.at += n;
        rest[..n].trim().to_owned()
    }

    /// `participant A as Alice`, `participant A@{ "type": "database" }`.
    fn participant(&mut self, mut person: bool, create: bool) -> Read<()> {
        self.r.spaces();
        let line = self.r.rest();
        let line = &line[..line.find(['\n', ';', '#', '@']).unwrap_or(line.len())];
        // ` as `, in any case.
        let lower = line.to_ascii_lowercase();
        let alias = lower.match_indices("as").map(|(i, _)| i).find(|i| line[..*i].ends_with(char::is_whitespace) && line[i + 2..].starts_with(char::is_whitespace));
        let id = line[..alias.unwrap_or(line.len())].trim().to_owned();
        if id.is_empty() || id.contains([',', ':', '<', '>']) {
            return Err(Stop::Here);
        }
        self.r.at += alias.unwrap_or(line.len());
        let mut named = None;
        if self.r.eat("@{") {
            let within = self.r.take(|c| c != '}').to_owned();
            if !self.r.eat("}") {
                return Err(Stop::Here);
            }
            for part in within.split([',', '\n']) {
                let Some((key, value)) = part.split_once(':') else { continue };
                let quote = |c: char| c.is_whitespace() || c == '"' || c == '\'';
                match key.trim_matches(quote) {
                    "type" => person = value.trim_matches(quote) == "actor",
                    "alias" => named = Some((plain(value.trim_matches(quote)), false)),
                    _ => {}
                }
            }
            self.r.spaces();
        }
        if self.r.eat_any("as") {
            named = Some(self.text());
        }
        if create && self.places.contains_key(&id) {
            return Err(Stop::Here);
        }
        let i = self.actor(&id)?;
        if create {
            self.created = Some(i);
        }
        let a = &mut self.made.actors[i];
        a.person = person;
        if let Some((text, wrap)) = named {
            (a.text, a.wrap) = (text, wrap);
        }
        Ok(())
    }

    /// `parseBoxData`: a colour, a title, or both.
    fn group(&mut self) -> Group {
        let all = self.rest();
        let first = match all.find(')') {
            Some(n) if ["rgb", "hsl"].iter().any(|p| all.starts_with(p)) => n + 1,
            _ => all.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(all.len()),
        };
        let (fill, text) = all.split_at(first);
        let (fill, text) = if (self.is_color)(fill) { (Some(fill.to_owned()).filter(|f| f != "transparent"), text) } else { (None, all.as_str()) };
        let text = text.trim();
        let text = ["wrap:", "nowrap:", ":wrap:", ":nowrap:"].iter().find_map(|w| text.strip_prefix(w)).unwrap_or(text);
        Group { text: plain(text), fill }
    }

    fn activate(&mut self, i: usize, on: bool) -> Read<()> {
        if on {
            self.busy[i] += 1;
            self.made.events.push(Event::Activate(i));
        } else if self.busy[i] == 0 {
            return Err(Stop::Here);
        } else {
            self.busy[i] -= 1;
            self.made.events.push(Event::Deactivate(i));
        }
        Ok(())
    }

    /// `Note over A,B: text`.
    fn note(&mut self) -> Read<()> {
        self.r.spaces();
        let side = if self.r.eat_any("left of") {
            Side::Left
        } else if self.r.eat_any("right of") {
            Side::Right
        } else if self.r.eat_any("over") {
            Side::Over
        } else {
            return Err(Stop::Here);
        };
        let from = self.named()?;
        let to = if side == Side::Over && self.r.eat(",") { self.named()? } else { from };
        if !self.r.eat(":") {
            return Err(Stop::Here);
        }
        let (text, wrap) = self.text();
        self.made.events.push(Event::Note { side, of: [from, to], text, wrap });
        Ok(())
    }

    /// `autonumber`, `autonumber 10`, `autonumber 10 5`, `autonumber off`.
    fn number(&mut self) -> Read<()> {
        self.r.spaces();
        let shown = !self.r.eat_any("off");
        let mut given = [None, None];
        for n in given.iter_mut().filter(|_| shown) {
            let word = self.r.take(|c| c.is_ascii_digit() || c == '.');
            if word.is_empty() {
                break;
            }
            // As in Mermaid, 0 is as if it were not given.
            *n = Some(word.parse::<f64>().map_err(|_| Stop::Here)?).filter(|n| *n > 0.0);
            self.r.spaces();
        }
        self.made.events.push(Event::Number { start: given[0], step: given[1], shown });
        Ok(())
    }

    /// `A->>+B: text`.
    fn message(&mut self) -> Read<()> {
        let from = self.id();
        let from_dot = self.r.eat("()");
        self.r.spaces();
        let found = ARROWS.into_iter().find(|a| self.r.eat(a.0) || a.0.ends_with('x') && self.r.eat(&a.0.to_uppercase()));
        let Some((_, dotted, start, end, gaps)) = found else { return Err(Stop::Here) };
        self.r.spaces();
        let to_dot = self.r.eat("()");
        self.r.spaces();
        let (on, off) = (self.r.eat("+"), self.r.eat("-"));
        self.r.spaces();
        let to = self.id();
        if !self.r.eat(":") {
            return Err(Stop::Here);
        }
        let (from, to) = (self.actor(&from)?, self.actor(&to)?);
        let place = Some(self.made.events.len());
        if let Some(i) = self.created.take() {
            if i != to {
                return Err(Stop::Here);
            }
            self.made.actors[i].created = place;
        } else if let Some(i) = self.destroyed.take() {
            if i != to && i != from {
                return Err(Stop::Here);
            }
            self.made.actors[i].destroyed = place;
        }
        let (text, wrap) = self.text();
        self.made.events.push(Event::Message(Message { from, to, text, wrap, dotted, start, end, gaps, activate: on || to_dot, dots: [from_dot, to_dot] }));
        match (on, off) {
            (true, _) => self.activate(to, true),
            (_, true) => self.activate(from, false),
            _ => Ok(()),
        }
    }
}

/// Mermaid's settings: the least size of an actor, and how far apart they
/// are.
const WIDTH: f64 = 150.0;
const HEIGHT: f64 = 65.0;
const APART: f64 = 50.0;
const MARGIN: f64 = 10.0;
const TEXT_MARGIN: f64 = 5.0;
const NOTE_MARGIN: f64 = 10.0;
const WRAP_PADDING: f64 = 10.0;
/// How wide what shows that an actor is active is.
const BAR: f64 = 10.0;
/// What says which kind a frame is.
pub const LABEL: [f64; 2] = [50.0, 20.0];
/// How wide a person is.
pub const PERSON: f64 = 36.0;
/// More than a person's name takes: its first line is mostly below.
const UNDER: f64 = 45.0;
/// From an actor's line to the text of a message to itself, which is drawn
/// around the text, and how far down that comes back.
pub const LOOP: f64 = 34.0;
pub const LOOP_DOWN: f64 = 20.0;

/// Left, top, right, bottom.
pub type Bounds = [f64; 4];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActorPlace {
    pub x: f64,
    pub w: f64,
    pub h: f64,
    /// The top of the one above, and of the one below.
    pub top: f64,
    pub bottom: f64,
}

/// Where an event goes. What a frame or an activation is drawn as is at the
/// event that ends it.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Place {
    #[default]
    None,
    /// From where to where, at which height, how wide its text may be, and
    /// its number.
    Message { from: f64, to: f64, y: f64, number: Option<f64>, wrap: f64 },
    Note(Bounds),
    Bar(Bounds),
    Frame { bounds: Bounds, open: usize, sections: Vec<(usize, f64)>, wrap: f64 },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SequencePlan {
    pub actors: Vec<ActorPlace>,
    pub groups: Vec<Option<Bounds>>,
    pub events: Vec<Place>,
}

/// A frame or an activation being gone through: it grows with what is in it.
#[derive(Clone, Debug, Default)]
struct Span {
    x: Option<[f64; 2]>,
    y: Option<[f64; 2]>,
}

fn grow(to: &mut Option<[f64; 2]>, low: f64, high: f64) {
    let [a, b] = to.unwrap_or([low, high]);
    *to = Some([a.min(low), b.max(high)]);
}

struct Frame {
    span: Span,
    top: f64,
    open: usize,
    sections: Vec<(usize, f64)>,
}

struct Active {
    actor: usize,
    x: f64,
    top: f64,
}

/// `bounds` in `sequenceRenderer.ts`.
#[derive(Default)]
struct Going {
    y: f64,
    frames: Vec<Frame>,
    active: Vec<Active>,
}

impl Going {
    fn insert(&mut self, x1: f64, y1: f64, x2: f64, y2: f64) {
        let ([x1, x2], [y1, y2]) = ([x1.min(x2), x1.max(x2)], [y1.min(y2), y1.max(y2)]);
        let deep = self.frames.len();
        for (i, f) in self.frames.iter_mut().enumerate() {
            let by = (deep - i) as f64 * MARGIN;
            grow(&mut f.span.x, x1 - by, x2 + by);
            grow(&mut f.span.y, y1 - by, y2 + by);
        }
        for (i, a) in self.active.iter_mut().enumerate() {
            a.top = a.top.min(y1 + i as f64 * MARGIN);
        }
    }

    /// `activationBounds`: from where to where an actor is, line or bars.
    fn sides(&self, i: usize, center: f64) -> [f64; 2] {
        self.active.iter().filter(|a| a.actor == i).fold([center - 1.0, center + 1.0], |s, a| [s[0].min(a.x), s[1].max(a.x + BAR)])
    }

    fn activate(&mut self, i: usize, center: f64) {
        let stacked = self.active.iter().filter(|a| a.actor == i).count() as f64;
        self.active.push(Active { actor: i, x: center + (stacked - 1.0) * BAR / 2.0, top: self.y + 2.0 });
    }

    fn deactivate(&mut self, i: usize) -> Option<Active> {
        let last = self.active.iter().rposition(|a| a.actor == i)?;
        Some(self.active.remove(last))
    }
}

/// How large a text is when no line of it is wider than this.
pub type Measure<'a> = &'a dyn Fn(&str, f64) -> [f64; 2];

/// Where a message or a note goes across.
#[derive(Clone, Copy, Debug, Default)]
struct Across {
    from: f64,
    to: f64,
    /// Of all it goes along, bars included.
    low: f64,
    high: f64,
    width: f64,
}

impl Sequence {
    /// `spread` is how much of the way between two actors a message may take.
    pub fn layout(&self, measure: Measure, spread: f64) -> SequencePlan {
        let mut actors = self.places(measure, spread);
        let center = |i: usize, a: &[ActorPlace]| a[i].x + a[i].w / 2.0;
        let (across, widths) = self.across(&actors, measure);
        let mut g = Going::default();
        if !self.groups.is_empty() {
            g.y += MARGIN + self.groups.iter().map(|b| measure(&b.text, f64::INFINITY)[1]).fold(0.0, f64::max);
        }
        actors.iter_mut().for_each(|a| (a.top, a.bottom) = (g.y, f64::NAN));
        g.y += actors.iter().map(|a| a.h).fold(HEIGHT, f64::max);
        let mut out = vec![Place::None; self.events.len()];
        let (mut number, mut step, mut shown) = (1.0, 1.0, false);
        // Room for a frame's text, between two margins.
        let title = |text: &str, wrap: f64| if text.is_empty() { 0.0 } else { measure(&format!("[{text}]"), wrap)[1].max(LABEL[1]) };
        for (k, event) in self.events.iter().enumerate() {
            match event {
                Event::Message(m) => {
                    let mut x = across[k];
                    let top = g.y;
                    let wrap = if m.wrap { (x.to - x.from).abs().max(WIDTH - 2.0 * WRAP_PADDING) } else { f64::INFINITY };
                    let [w, h] = measure(&m.text, wrap);
                    let lines = if m.wrap { (h / measure("M", f64::INFINITY)[1].max(1.0)).round().max(1.0) } else { m.text.lines().count().max(1) as f64 };
                    g.y += MARGIN + h / lines;
                    let mut line = g.y + h;
                    let mut down = h;
                    if m.from == m.to {
                        down += 30.0;
                        let left = w.max(WIDTH) / 2.0;
                        g.insert(x.from - left, g.y - 10.0 + down, x.from + left.max(w + LOOP + MARGIN), g.y + 30.0 + down);
                    } else {
                        g.insert(x.from, line - 10.0, x.to, line);
                    }
                    g.y += down;
                    let bottom = top + h / lines + down;
                    g.insert(x.low, top, x.high, bottom);
                    // One that comes or goes with it is moved to be at its end.
                    let made = self.actors[m.to].created == Some(k);
                    let ends = [m.from, m.to].into_iter().find(|i| self.actors[*i].destroyed == Some(k));
                    if let Some(i) = if made { Some(m.to) } else { ends } {
                        let half = if self.actors[i].person { PERSON } else { actors[i].w } / 2.0;
                        let h = actors[i].h;
                        let low = bottom + h / 2.0 + NOTE_MARGIN;
                        let by = half + if i == m.from { 0.0 } else { 3.0 };
                        g.insert(x.from.min(x.to), top, x.from.max(x.to), low);
                        if m.from != m.to {
                            let to_right = x.from <= x.to;
                            if i == m.from {
                                x.from += if to_right { by } else { -by };
                            } else {
                                x.to += if to_right { -by } else { by };
                            }
                        }
                        if made {
                            actors[i].top = line - h / 2.0;
                        } else {
                            actors[i].bottom = line - h / 2.0;
                        }
                        g.y += h / 2.0;
                    }
                    if !line.is_finite() {
                        line = 0.0;
                    }
                    out[k] = Place::Message { from: x.from, to: x.to, y: line, number: shown.then_some(number), wrap };
                    number = ((number + step) * 100.0f64).round() / 100.0;
                }
                Event::Note { text, wrap, .. } => {
                    let x = across[k];
                    g.y += MARGIN;
                    let wrap = if *wrap { x.width - 2.0 * WRAP_PADDING } else { f64::INFINITY };
                    let top = g.y;
                    g.y += measure(text, wrap)[1].round() + 2.0 * NOTE_MARGIN;
                    g.insert(x.from, top, x.from + x.width, g.y);
                    out[k] = Place::Note([x.from, top, x.from + x.width, g.y]);
                }
                Event::Activate(i) => g.activate(*i, center(*i, &actors)),
                Event::Deactivate(i) => {
                    let Some(mut a) = g.deactivate(*i) else { continue };
                    let mut bottom = g.y;
                    if a.top + 18.0 > bottom {
                        a.top = bottom - 6.0;
                        bottom += 12.0;
                    }
                    out[k] = Place::Bar([a.x, a.top, a.x + BAR, bottom]);
                    g.insert(a.x, bottom - 10.0, a.x + BAR, bottom);
                }
                Event::Open { kind, text } => {
                    g.y += MARGIN;
                    g.frames.push(Frame { span: Span::default(), top: g.y, open: k, sections: Vec::new() });
                    g.y += MARGIN + if *kind == "rect" { 0.0 } else { TEXT_MARGIN + title(text, widths[k]) };
                }
                Event::Section(text) => {
                    g.y += MARGIN + TEXT_MARGIN;
                    if let Some(f) = g.frames.last_mut() {
                        f.sections.push((k, g.y));
                        g.y += MARGIN + title(text, widths[f.open]);
                    }
                }
                Event::Close => {
                    let Some(f) = g.frames.pop() else { continue };
                    // With nothing in it, there is nothing to go around.
                    let (Some(x), Some(y)) = (f.span.x, f.span.y) else { continue };
                    g.y = y[1].max(g.y);
                    out[k] = Place::Frame { bounds: [x[0], f.top.min(y[0]), x[1], g.y], wrap: widths[f.open], open: f.open, sections: f.sections };
                }
                Event::Number { start, step: by, shown: on } => {
                    number = start.unwrap_or(number);
                    step = by.unwrap_or(step);
                    shown = *on;
                }
            }
        }
        g.y += 2.0 * MARGIN;
        for a in actors.iter_mut().filter(|a| a.bottom.is_nan()) {
            a.bottom = g.y;
        }
        g.y += actors.iter().map(|a| a.h).fold(0.0, f64::max) + MARGIN;
        let groups = (0..self.groups.len()).map(|b| {
            let of = || self.actors.iter().zip(&actors).filter(move |(a, _)| a.group == Some(b)).map(|(_, p)| p);
            let low = of().map(|p| p.x).fold(f64::INFINITY, f64::min);
            let high = of().map(|p| p.x + p.w).fold(f64::NEG_INFINITY, f64::max);
            let spare = (measure(&self.groups[b].text, f64::INFINITY)[0] + 2.0 * WRAP_PADDING - (high - low)).max(0.0) / 2.0;
            let by = TEXT_MARGIN.max(spare - 2.0 * MARGIN) + 2.0 * MARGIN;
            low.is_finite().then_some([low - by, -5.0, high + by, g.y + MARGIN])
        });
        SequencePlan { groups: groups.collect(), actors, events: out }
    }

    /// `calculateActorMargins` and `addActorRenderingData`: the actors side
    /// by side, with room between them for what is said.
    fn places(&self, measure: Measure, spread: f64) -> Vec<ActorPlace> {
        let n = self.actors.len();
        let mut room = vec![0f64; n];
        for event in &self.events {
            let (text, wrap) = match event {
                Event::Message(m) => (&m.text, m.wrap),
                Event::Note { text, wrap, .. } => (text, *wrap),
                _ => continue,
            };
            let width = measure(text, if wrap { WIDTH - 2.0 * WRAP_PADDING } else { f64::INFINITY })[0];
            let spread = if matches!(event, Event::Message(_)) { width / spread - APART } else { 0.0 };
            let width = (width + 2.0 * WRAP_PADDING).max(spread);
            let mut need = |i: usize, w: f64| room[i] = room[i].max(w);
            match event {
                Event::Message(m) if m.from.abs_diff(m.to) == 1 => need(m.from.min(m.to), width),
                // Drawn at its right, not over it as in Mermaid.
                Event::Message(m) if m.from == m.to => need(m.from, width),
                Event::Note { side: Side::Right, of, .. } if of[0] + 1 < n => need(of[0], width),
                Event::Note { side: Side::Left, of, .. } if of[0] > 0 => need(of[0] - 1, width),
                Event::Note { side: Side::Over, of: [from, to], .. } => {
                    if *to > 0 {
                        need(to - 1, width / 2.0);
                    }
                    if to + 1 < n {
                        need(*from, width / 2.0);
                    }
                }
                _ => {}
            }
        }
        let sizes: Vec<[f64; 2]> = self
            .actors
            .iter()
            .map(|a| {
                let [w, h] = measure(&a.text, if a.wrap { WIDTH - 2.0 * WRAP_PADDING } else { f64::INFINITY });
                [if a.wrap { WIDTH } else { WIDTH.max(w + 2.0 * WRAP_PADDING) }, HEIGHT.max(h + if a.person { UNDER } else { 2.0 * TEXT_MARGIN })]
            })
            .collect();
        let height = sizes.iter().map(|s| s[1]).fold(HEIGHT, f64::max);
        let after = |i: usize| {
            let next = sizes.get(i + 1).map_or(0.0, |s| s[0]);
            if room[i] > 0.0 { (room[i] + APART - sizes[i][0] / 2.0 - next / 2.0).max(APART) } else { APART }
        };
        // A title wider than the box around the actors widens it.
        let around = |g: usize| {
            let total: f64 = (0..n).filter(|i| self.actors[*i].group == Some(g)).map(|i| sizes[i][0] + if room[i] > 0.0 { after(i) } else { 0.0 }).sum();
            let total = total + MARGIN * 8.0 - 2.0 * TEXT_MARGIN;
            let title = measure(&self.groups[g].text, f64::INFINITY)[0] + 2.0 * WRAP_PADDING;
            TEXT_MARGIN + (title - total).max(0.0) / 2.0
        };
        let (mut end, mut margin, mut before) = (0.0, 0.0, None);
        let mut out = Vec::new();
        for (i, a) in self.actors.iter().enumerate() {
            if a.group != before {
                margin += before.map_or(0.0, |g| MARGIN + around(g)) + a.group.map_or(0.0, around);
            }
            let w = sizes[i][0];
            if a.created.is_some_and(|k| k > 0) {
                margin += w / 2.0;
            }
            out.push(ActorPlace { x: end + margin, w, h: height, ..ActorPlace::default() });
            end += w + margin;
            (margin, before) = (after(i), a.group);
        }
        out
    }

    /// `calculateLoopBounds`: where messages and notes go across, and by
    /// frame how wide its text may be.
    fn across(&self, actors: &[ActorPlace], measure: Measure) -> (Vec<Across>, Vec<f64>) {
        let mut out = vec![Across::default(); self.events.len()];
        let mut widths = vec![0f64; self.events.len()];
        let mut open: Vec<(usize, Option<[f64; 2]>)> = Vec::new();
        let mut g = Going::default();
        let center = |i: usize| actors[i].x + actors[i].w / 2.0;
        for (k, event) in self.events.iter().enumerate() {
            let (low, high) = match event {
                Event::Activate(i) => {
                    g.activate(*i, center(*i));
                    continue;
                }
                Event::Deactivate(i) => {
                    g.deactivate(*i);
                    continue;
                }
                Event::Open { .. } => {
                    open.push((k, None));
                    continue;
                }
                Event::Close => {
                    if let Some((o, span)) = open.pop() {
                        // Mermaid goes by the widest message; this is how wide the frame is, at least.
                        let [low, high] = span.unwrap_or_default();
                        widths[o] = (high - low).max(WIDTH) - LABEL[0] - 2.0 * WRAP_PADDING;
                        if let (Some(up), Some(s)) = (open.last_mut(), span) {
                            grow(&mut up.1, s[0], s[1]);
                        }
                    }
                    continue;
                }
                Event::Section(_) | Event::Number { .. } => continue,
                Event::Note { side, of: [from, to], text, wrap } => {
                    let (a, b) = (&actors[*from], &actors[*to]);
                    let w = if *wrap { 0.0 } else { measure(text, f64::INFINITY)[0] + 2.0 * NOTE_MARGIN };
                    let (x, width) = match side {
                        Side::Right => (a.x + (a.w + APART) / 2.0, if *wrap { WIDTH } else { a.w.max(w) }),
                        Side::Left => {
                            let width = if *wrap { WIDTH } else { a.w.max(w) };
                            (a.x - width + (a.w - APART) / 2.0, width)
                        }
                        Side::Over if from == to => {
                            let width = a.w.max(w);
                            (a.x + (a.w - width) / 2.0, width)
                        }
                        Side::Over => {
                            let ends = [a.x + a.w / 2.0, b.x + b.w / 2.0];
                            // Mermaid lets a long text out of the note.
                            let width = ((ends[0] - ends[1]).abs() + APART).max(w);
                            ((ends[0] + ends[1] - width) / 2.0, width)
                        }
                    };
                    out[k] = Across { from: x, to: x + width, low: x, high: x + width, width };
                    (x, x + width)
                }
                Event::Message(m) => {
                    let ([a1, a2], [b1, b2]) = (g.sides(m.from, center(m.from)), g.sides(m.to, center(m.to)));
                    let to_right = a1 <= b1;
                    let sign = if to_right { 1.0 } else { -1.0 };
                    let mut from = if to_right { a2 } else { a1 };
                    let mut to = if to_right { b1 } else { b2 };
                    if m.dots[0] {
                        from += if to_right || m.gaps != [3.0; 2] { 4.0 } else { -2.0 };
                    }
                    if m.from == m.to {
                        to = from;
                    } else {
                        if m.activate && b2 - b1 <= 2.0 {
                            to -= sign * (BAR / 2.0 - 1.0);
                        }
                        to -= sign * m.gaps[1];
                        from += sign * m.gaps[0];
                    }
                    let (low, high) = (a1.min(b1), a2.max(b2));
                    out[k] = Across { from, to, low, high, width: 0.0 };
                    if m.from == m.to { (low - WIDTH / 2.0, high + WIDTH / 2.0) } else { (low, high) }
                }
            };
            if let Some((_, span)) = open.last_mut() {
                grow(span, low, high);
            }
        }
        (out, widths)
    }
}
