//! Mermaid diagrams: read from their text (`read`), and laid out where
//! Mermaid puts things (`Chart::layout`, `Sequence::layout`), given how large
//! the texts are. No drawing: the editor makes shapes of it.

#![forbid(unsafe_code)]

mod clusters;
mod dagre;
mod graph;
mod parse;
mod read;
pub mod sequence;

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
    match parse(text) {
        Err(Error::NotAChart) => {}
        chart => return chart.map(Diagram::Chart),
    }
    sequence::parse(text, is_color).map(Diagram::Sequence)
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

/// A shape, or a subgraph.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub id: String,
    pub text: String,
    pub shape: Shape,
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
    /// How many ranks it goes over, at least.
    pub length: usize,
}

/// A flowchart. Its subgraphs are among its nodes, after the others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    pub direction: Direction,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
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
