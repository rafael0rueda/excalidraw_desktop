//! What reading any kind of diagram needs.

use crate::Style;

/// `maxTextSize`.
pub const LONGEST: usize = 50_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// It does not start as a flowchart does.
    NotAChart,
    /// It does, but this line, counted from 1, cannot be read.
    Line(usize),
    TooLarge,
}

/// Without a code block's fence, the front matter and the comments, and how
/// many lines were taken off the start. Comments leave their line empty.
pub fn strip(text: &str) -> (String, usize) {
    let mut lines: Vec<&str> = text.lines().collect();
    let total = lines.len();
    let blank = |l: &&&str| l.trim().is_empty();
    let drop_blank = |lines: &mut Vec<&str>| {
        let n = lines.iter().take_while(blank).count();
        lines.drain(..n);
    };
    drop_blank(&mut lines);
    if lines.first().is_some_and(|l| l.trim_start().starts_with("```")) {
        lines.remove(0);
        if let Some(end) = lines.iter().position(|l| l.trim_start().starts_with("```")) {
            lines.truncate(end);
        }
        drop_blank(&mut lines);
    }
    if lines.first().is_some_and(|l| l.trim() == "---") {
        if let Some(end) = lines.iter().skip(1).position(|l| l.trim() == "---") {
            lines.drain(..end + 2);
        }
    }
    let skipped = total - lines.len();
    let mut out = String::new();
    // A `%%{init: …}%%` may go over several lines.
    let mut within = false;
    for l in lines {
        let t = l.trim_start();
        if within || t.starts_with("%%") {
            within = (within || t.starts_with("%%{")) && !t.contains("}%%");
        } else {
            out.push_str(l);
        }
        out.push('\n');
    }
    (out, skipped)
}

pub enum Stop {
    Here,
    TooLarge,
}
pub type Read<T> = Result<T, Stop>;

/// Text being read, and how far.
pub struct Reader<'a> {
    pub s: &'a str,
    pub at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(s: &'a str) -> Self {
        Self { s, at: 0 }
    }

    pub fn rest(&self) -> &'a str {
        &self.s[self.at..]
    }

    pub fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    pub fn eat(&mut self, s: &str) -> bool {
        let found = self.rest().starts_with(s);
        if found {
            self.at += s.len();
        }
        found
    }

    /// `s` as a word of its own.
    pub fn eat_word(&mut self, s: &str) -> bool {
        let found = self.rest().strip_prefix(s).is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'));
        if found {
            self.at += s.len();
        }
        found
    }

    /// The same, in capitals or not.
    pub fn eat_any(&mut self, s: &str) -> bool {
        let rest = self.rest();
        let found = rest.get(..s.len()).is_some_and(|r| r.eq_ignore_ascii_case(s)) && !rest[s.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        if found {
            self.at += s.len();
        }
        found
    }

    /// What follows `accTitle` or `accDescr`: `: text` or `{ text }`.
    pub fn accessible(&mut self) -> Read<()> {
        self.spaces();
        if self.eat("{") {
            self.take(|c| c != '}');
            return if self.eat("}") { Ok(()) } else { Err(Stop::Here) };
        }
        if !self.eat(":") {
            return Err(Stop::Here);
        }
        self.take(|c| c != '\n');
        Ok(())
    }

    pub fn take(&mut self, more: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let n = rest.find(|c| !more(c)).unwrap_or(rest.len());
        self.at += n;
        &rest[..n]
    }

    pub fn spaces(&mut self) {
        self.take(|c| c == ' ' || c == '\t');
    }

    pub fn any_space(&mut self) {
        self.take(char::is_whitespace);
    }

    /// The end of a statement.
    pub fn ends(&self) -> bool {
        matches!(self.peek(), None | Some('\n' | ';'))
    }

    pub fn end(&mut self) -> Read<()> {
        self.spaces();
        if self.ends() {
            Ok(())
        } else {
            Err(Stop::Here)
        }
    }

    /// The line reading stopped in.
    pub fn line(&self) -> usize {
        self.s[..self.at].matches('\n').count() + 1
    }
}

impl Style {
    pub fn add(&mut self, over: &Style) {
        let set = |to: &mut Option<String>, from: &Option<String>| {
            if from.is_some() {
                to.clone_from(from);
            }
        };
        set(&mut self.fill, &over.fill);
        set(&mut self.stroke, &over.stroke);
        set(&mut self.color, &over.color);
        self.stroke_width = over.stroke_width.or(self.stroke_width);
        self.dashed |= over.dashed;
    }
}

/// `fill:#f9f,stroke:#333,stroke-width:4px`.
pub fn style(text: &str) -> Style {
    let mut s = Style::default();
    // A comma within brackets is a colour's.
    let mut depth = 0;
    let parts = text.split(|c| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        c == ',' && depth == 0
    });
    for part in parts {
        let Some((key, value)) = part.split_once(':') else { continue };
        let value = value.trim().trim_end_matches("!important").trim();
        match key.trim() {
            _ if value.is_empty() => {}
            "fill" => s.fill = Some(value.into()),
            "stroke" => s.stroke = Some(value.into()),
            "color" => s.color = Some(value.into()),
            "stroke-width" => s.stroke_width = value.trim_end_matches("px").parse().ok().filter(|w: &f64| w.is_finite() && *w >= 0.0),
            "stroke-dasharray" => s.dashed = value != "0" && value != "none",
            _ => {}
        }
    }
    s
}

/// Markdown's marks taken off.
pub fn unmark(text: &str) -> String {
    text.replace("**", "").replace("__", "").replace("~~", "").replace(['*', '`'], "")
}

/// A label as it reads: line breaks, `#quot;` and `&lt;` as what they stand
/// for, no HTML and no icons' names.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some((mark, n)) = entity(rest) {
            out.push(mark);
            rest = &rest[n..];
            continue;
        }
        if c == '<' {
            if let Some(n) = rest.find('>') {
                let name = rest[1..n].trim_start_matches('/').split([' ', '/']).next().unwrap_or("").to_ascii_lowercase();
                if name == "br" || ["b", "i", "u", "em", "strong", "code", "span", "small", "sub", "sup", "p", "div", "center", "font"].contains(&name.as_str()) {
                    if name == "br" {
                        out.push('\n');
                    }
                    rest = &rest[n + 1..];
                    continue;
                }
            }
        }
        if let Some(r) = rest.strip_prefix("\\n") {
            out.push('\n');
            rest = r;
            continue;
        }
        let icon = ["fa:", "fab:", "fas:", "far:"].iter().find_map(|p| rest.strip_prefix(p));
        if let Some(icon) = icon.filter(|_| !out.ends_with(char::is_alphanumeric)) {
            rest = icon.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '-');
            continue;
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    let lines: Vec<&str> = out.lines().map(str::trim).collect();
    lines.join("\n").trim().to_owned()
}

/// `#9829;`, `#quot;` and `&quot;`, and how long it is.
pub fn entity(s: &str) -> Option<(char, usize)> {
    let body = s.strip_prefix("&#").or_else(|| s.strip_prefix(['#', '&']))?;
    let n = body.find(';').filter(|n| (1..=8).contains(n))?;
    let name = &body[..n];
    let mark = match name {
        "quot" => '"',
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "apos" => '\'',
        "nbsp" => ' ',
        "hearts" => '♥',
        "infin" => '∞',
        _ => char::from_u32(name.parse().ok()?).filter(|c| !c.is_control())?,
    };
    Some((mark, s.len() - body.len() + n + 1))
}
