//! Mermaid diagrams: read from their text (`read`), and laid out where
//! Mermaid puts things (`Chart::layout`, `Sequence::layout`), given how large
//! the texts are. No drawing: the editor makes shapes of it.

#![forbid(unsafe_code)]

mod build;
pub mod class;
mod clusters;
mod dagre;
pub mod er;
mod graph;
mod parse;
mod read;
pub mod sequence;
pub mod state;

pub use parse::parse;
pub use read::Error;

/// What a text is.
#[derive(Clone, Debug, PartialEq)]
pub enum Diagram {
    Chart(Chart),
    Sequence(sequence::Sequence),
}

/// Reads a diagram of any kind. `is_color` tells a colour's name from a
/// title that starts with a word.
pub fn read(text: &str, is_color: &dyn Fn(&str) -> bool) -> Result<Diagram, Error> {
    for read in [parse, class::parse, er::parse, state::parse] {
        match read(text) {
            Err(Error::NotAChart) => {}
            chart => return chart.map(Diagram::Chart),
        }
    }
    sequence::parse(text, is_color).map(Diagram::Sequence)
}

/// Mermaid's other kinds of diagram, by their first word.
const OTHERS: [&str; 24] = [
    "mindmap", "gantt", "pie", "timeline", "journey", "gitGraph", "kanban", "quadrantChart", "xychart", "xychart-beta", "sankey", "sankey-beta", "requirementDiagram", "block", "block-beta", "packet",
    "packet-beta", "architecture", "architecture-beta", "radar-beta", "treemap-beta", "C4Context", "C4Container", "zenuml",
];

/// The kind of a diagram that is not read, if the text is one: there is more
/// than its first line, which has nothing else in it. A pie's may.
pub fn other_kind(text: &str) -> Option<&'static str> {
    let (text, _) = read::strip(text);
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next()?;
    lines.next()?;
    let more = |kind: &str| *kind == *"pie" && ["pie title ", "pie showData"].iter().any(|p| first.starts_with(p));
    OTHERS.into_iter().find(|kind| first.trim_end_matches([':', ';']) == *kind || more(kind))
}

pub type Point = [f64; 2];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Down,
    Up,
    Right,
    Left,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Box,
    Round,
    Stadium,
    Subroutine,
    Cylinder,
    Circle,
    DoubleCircle,
    Ellipse,
    Diamond,
    Hexagon,
    Odd,
    LeanRight,
    LeanLeft,
    Trapezoid,
    InvertedTrapezoid,
}

/// Where a line to a shape ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outline {
    Box,
    Ellipse,
    Diamond,
}

/// What `style` and `classDef` say of a shape, as they say it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub fill: Option<String>,
    pub stroke: Option<String>,
    pub stroke_width: Option<f64>,
    pub dashed: bool,
    pub color: Option<String>,
}

/// What there is to a node besides its text and shape. All but the first
/// are of other diagrams than flowcharts.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Body {
    #[default]
    Plain,
    Class { annotations: Vec<String>, members: Vec<String>, methods: Vec<String> },
    /// By attribute: its type, name, keys and comment.
    Entity(Vec<[String; 4]>),
    /// A state's description, under its name.
    Described(String),
    Note,
    Start,
    End,
    /// Where states fork or join.
    Bar,
    /// A text with nothing around it.
    Bare,
    /// A group that does not show: a note's own.
    Hidden,
    /// One of the parts of a state that go on at the same time.
    Part,
}

/// A shape, or a subgraph.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub id: String,
    pub text: String,
    pub shape: Shape,
    pub body: Body,
    pub style: Style,
    pub link: Option<String>,
    /// The subgraph it is in, by its place among the nodes.
    pub parent: Option<usize>,
    pub subgraph: bool,
    /// A subgraph's own direction.
    pub direction: Option<Direction>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Line {
    #[default]
    Solid,
    Thick,
    Dotted,
    Invisible,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Head {
    #[default]
    None,
    Arrow,
    Circle,
    Cross,
    Triangle,
    TriangleOutline,
    Diamond,
    DiamondOutline,
    One,
    OneOrMany,
    ZeroOrOne,
    ZeroOrMany,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edge {
    /// Its ends, by their places among the nodes.
    pub from: usize,
    pub to: usize,
    pub text: String,
    pub line: Line,
    pub start: Head,
    pub end: Head,
    /// What is written near its ends.
    pub ends: [String; 2],
    /// How many ranks it goes over, at least.
    pub length: usize,
}

/// A flowchart, or another diagram laid out as one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    pub kind: Kind,
    pub direction: Direction,
    /// A flowchart's subgraphs are after its other nodes. Another's nodes
    /// are in the order they are laid out in.
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Flowchart,
    Class,
    Entities,
    States,
}

/// How large things are, texts included.
#[derive(Clone, Debug)]
pub struct Sizes {
    /// By node: a shape's size, or that of a subgraph's title.
    pub nodes: Vec<[f64; 2]>,
    pub outlines: Vec<Outline>,
    /// By edge: its text's.
    pub edges: Vec<[f64; 2]>,
    /// How far apart shapes are: side by side, and from rank to rank.
    pub apart: [f64; 2],
}

impl Default for Sizes {
    /// Mermaid's `nodeSpacing` and `rankSpacing`.
    fn default() -> Self {
        Self { nodes: Vec::new(), outlines: Vec::new(), edges: Vec::new(), apart: [50.0; 2] }
    }
}

/// An edge laid out: its points, and which of them its text goes on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Route {
    pub points: Vec<Point>,
    pub label: Option<Point>,
}

/// Where everything goes.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// By node: its middle and its size.
    pub nodes: Vec<[f64; 4]>,
    pub edges: Vec<Route>,
}
