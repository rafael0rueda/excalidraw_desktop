//! Spreadsheet cells pasted as a chart (Excalidraw's `charts.ts`): reading
//! the cells, and the bar and line charts made of them.

use crate::{text, Editor, Tool};
use rough::Point;
use scene::edit::{new_element, new_text_element, num, random_id, random_integer, Style};
use serde_json::{json, Map, Value};

const BAR_WIDTH: f64 = 32.0;
const BAR_GAP: f64 = 12.0;
const BAR_HEIGHT: f64 = 256.0;
const GRID_OPACITY: f64 = 50.0;
/// `DEFAULT_FONT_FAMILY` (Excalifont) and `DEFAULT_FONT_SIZE`.
const FAMILY: f64 = 5.0;
const SIZE: f64 = 20.0;
const LABEL_SIZE: f64 = 16.0;
/// How the labels under the chart lean, in radians.
const LABEL_ANGLE: f64 = 5.87;

/// `getAllColorsSpecificShade(4)`: a chart is in one of these.
const COLORS: [&str; 10] = ["#0c8599", "#1971c2", "#6741d9", "#9c36b5", "#c2255c", "#2f9e44", "#099268", "#f08c00", "#e8590c", "#e03131"];
/// The same hues, light enough for a dark canvas.
const LIGHT_COLORS: [&str; 10] = ["#3bc9db", "#4dabf7", "#9775fa", "#da77f2", "#f783ac", "#69db7c", "#38d9a9", "#ffd43b", "#ffa94d", "#ff8787"];

/// Cells that can be drawn as a chart: a number a row, named or not.
#[derive(Clone, Debug, PartialEq)]
pub struct Spreadsheet {
    pub title: Option<String>,
    pub labels: Option<Vec<String>>,
    pub values: Vec<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Chart {
    #[default]
    Bar,
    Line,
}

/// The digits of a cell that is a number, and whether it is negative: a sign,
/// a currency before or after, a percent sign.
fn digits(cell: &str) -> Option<(bool, &str)> {
    let sign = |s: &'_ str| (s.starts_with('-'), s.starts_with(['-', '+']));
    let money = ['$', '€', '£', '¥', '₩'];
    let mut s = cell;
    let (mut negative, signed) = sign(s);
    s = &s[usize::from(signed)..];
    s = s.strip_prefix(money).unwrap_or(s);
    let (after, resigned) = sign(s);
    s = &s[usize::from(resigned)..];
    if !signed {
        negative = after;
    }
    s = s.strip_suffix('%').or_else(|| s.strip_suffix(money)).map_or(s, str::trim_end);
    let numeric = s.contains(|c: char| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',');
    numeric.then_some((negative, s))
}

/// Whether the comma can only be the decimal point: "1,5" and "1.234,50",
/// but not "1,234".
fn decimal_comma(digits: &str) -> bool {
    let mut parts = digits.split(',');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(whole), Some(rest), None) => !rest.contains('.') && (whole.contains('.') || rest.len() != 3 || whole.is_empty() || whole == "0"),
        _ => false,
    }
}

/// The column's numbers, in order: `None` for a cell that is none. One
/// decimal comma settles how the whole column is written.
fn numbers(cells: &[&str]) -> Vec<Option<f64>> {
    let found: Vec<_> = cells.iter().map(|c| digits(c)).collect();
    let comma = found.iter().flatten().any(|(_, d)| decimal_comma(d));
    found
        .into_iter()
        .map(|d| {
            let (negative, d) = d?;
            let d = if comma { d.replace('.', "").replace(',', ".") } else { d.replace(',', "") };
            let n: f64 = d.parse().ok().filter(|n: &f64| n.is_finite())?;
            Some(if negative { -n } else { n })
        })
        .collect()
}

/// `tryParseCells`: one column of numbers, or a column of names and one of
/// numbers, either way round, with or without a heading.
fn read(rows: &[Vec<&str>]) -> Option<Spreadsheet> {
    let column = |i: usize| rows.iter().map(|r| r[i]).collect::<Vec<_>>();
    let numeric = |n: &[Option<f64>]| n.iter().skip(1).all(Option::is_some);
    let (names, cells) = match rows.first()?.len() {
        1 => (None, column(0)),
        2 if numeric(&numbers(&column(1))) => (Some(column(0)), column(1)),
        2 => (Some(column(1)), column(0)),
        _ => return None,
    };
    let values = numbers(&cells);
    if !numeric(&values) {
        return None;
    }
    let heading = usize::from(values[0].is_none());
    let values: Vec<f64> = values.into_iter().flatten().collect();
    (values.len() >= 2).then(|| Spreadsheet {
        title: (heading == 1 && !cells[0].is_empty()).then(|| cells[0].to_owned()),
        labels: names.map(|n| n[heading..].iter().map(|s| (*s).to_owned()).collect()),
        values,
    })
}

impl Spreadsheet {
    /// `tryParseSpreadsheet`: tab-separated cells as a spreadsheet copies
    /// them, or comma-separated ones; in columns, or else in rows.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim_matches(['\n', '\r', ' ']);
        let tabs = text.contains('\t');
        let rows: Vec<Vec<&str>> = text
            .split('\n')
            // An empty first or last cell is a cell too: only spaces go.
            .map(|l| if tabs { l.split('\t').map(str::trim).collect() } else { l.trim().split(',').collect() })
            .collect();
        let width = rows[0].len();
        // "1,234" is a number, not two of them.
        if rows.len() == 1 && width == 2 && digits(text).is_some() {
            return None;
        }
        if rows.iter().any(|r| r.len() != width) {
            return None;
        }
        read(&rows).or_else(|| {
            // Turned on its side, it has as many columns as there are rows.
            if rows.len() > 2 {
                return None;
            }
            read(&(0..width).map(|c| rows.iter().map(|r| r[c]).collect()).collect::<Vec<_>>())
        })
    }

    /// The value at the top of the chart. Excalidraw's is the largest, which
    /// has nothing to stand on when none is above zero.
    fn top(&self) -> f64 {
        let top = self.values.iter().fold(0.0, |t: f64, v| t.max(v.abs()));
        if top > 0.0 {
            top
        } else {
            1.0
        }
    }
}

/// `toLocaleString()` in English: "1,234.5".
fn grouped(n: f64) -> String {
    let s = format!("{n:.3}");
    let (whole, decimals) = s.split_once('.').unwrap_or((&s, ""));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    let decimals = decimals.trim_end_matches('0');
    if !decimals.is_empty() {
        out.push('.');
        out.push_str(decimals);
    }
    out
}

/// A chart being made: what all its elements share.
struct Maker<'a> {
    sheet: &'a Spreadsheet,
    group: String,
    style: Style,
    measure: &'a dyn text::Measure,
    made: Vec<Value>,
}

impl Maker<'_> {
    fn put(&mut self, mut raw: Map<String, Value>) {
        raw.insert("groupIds".into(), json!([self.group]));
        self.made.push(Value::Object(raw));
    }

    /// A text whose middle, top or right end is at `at`.
    fn text(&mut self, s: &str, at: Point, size: f64, align: &str, valign: &str, angle: f64) {
        let font = text::Font { family: FAMILY, size, line_height: scene::default_line_height(FAMILY) };
        let s = text::normalize(s);
        let (w, h) = text::measure(&s, font, self.measure);
        let x = at[0] - if align == "center" { w / 2.0 } else { w };
        let y = at[1] - if valign == "middle" { h / 2.0 } else { 0.0 };
        let mut raw = new_text_element(x, y, &self.style, FAMILY, size, align, valign, None);
        raw.insert("text".into(), json!(s));
        raw.insert("originalText".into(), json!(s));
        raw.insert("width".into(), num(w));
        raw.insert("height".into(), num(h));
        raw.insert("angle".into(), num(angle));
        self.put(raw);
    }

    fn shape(&mut self, kind: &str, style: &Style, at: Point, w: f64, h: f64) {
        let mut raw = new_element(kind, at[0], at[1], style);
        raw.insert("width".into(), num(w));
        raw.insert("height".into(), num(h));
        self.put(raw);
    }

    fn line(&mut self, style: &Style, at: Point, points: &[Point]) {
        let span = |i: usize| {
            let of = points.iter().map(|p| p[i]);
            of.clone().fold(f64::MIN, f64::max) - of.fold(f64::MAX, f64::min)
        };
        let mut raw = new_element("line", at[0], at[1], style);
        raw.insert("width".into(), num(span(0)));
        raw.insert("height".into(), num(span(1)));
        raw.insert("points".into(), points.iter().map(|p| json!([num(p[0]), num(p[1])])).collect());
        self.put(raw);
    }

    /// The dotted lines, fainter than the rest.
    fn dotted(&self) -> Style {
        Style { stroke_style: "dotted".into(), opacity: GRID_OPACITY, ..self.style.clone() }
    }

    /// `chartBaseElements`: the title, the names, the numbers and the axes.
    /// The axes meet at the origin.
    fn base(&mut self) {
        let sheet = self.sheet;
        let width = (BAR_WIDTH + BAR_GAP) * sheet.values.len() as f64 + BAR_GAP;
        let height = BAR_HEIGHT + BAR_GAP * 2.0;
        if let Some(title) = &sheet.title {
            self.text(title, [width / 2.0, -height - SIZE], SIZE, "center", "middle", 0.0);
        }
        for (i, label) in sheet.labels.iter().flatten().enumerate() {
            if label.trim().is_empty() {
                continue;
            }
            let short = if label.chars().count() > 8 { format!("{}...", label.chars().take(5).collect::<String>()) } else { label.clone() };
            self.text(&short, [i as f64 * (BAR_WIDTH + BAR_GAP) + BAR_GAP * 2.0, BAR_GAP / 2.0], LABEL_SIZE, "center", "top", LABEL_ANGLE);
        }
        let line = SIZE * scene::default_line_height(FAMILY);
        self.text("0", [-BAR_GAP, -BAR_GAP], SIZE, "right", "middle", 0.0);
        self.text(&grouped(sheet.top()), [-BAR_GAP, -BAR_HEIGHT - line / 2.0], SIZE, "right", "middle", 0.0);
        let solid = self.style.clone();
        self.line(&solid, [0.0, 0.0], &[[0.0, 0.0], [width, 0.0]]);
        self.line(&solid, [0.0, 0.0], &[[0.0, 0.0], [0.0, -height]]);
        self.line(&self.dotted(), [0.0, -BAR_HEIGHT - BAR_GAP], &[[0.0, 0.0], [width, 0.0]]);
    }

    /// `chartTypeBar`. A negative one hangs from where the others stand.
    fn bars(&mut self) {
        let style = self.style.clone();
        for (i, v) in self.sheet.values.iter().enumerate() {
            let h = v / self.sheet.top() * BAR_HEIGHT;
            self.shape("rectangle", &style, [i as f64 * (BAR_WIDTH + BAR_GAP) + BAR_GAP, -BAR_GAP - h.max(0.0)], BAR_WIDTH, h.abs());
        }
        self.base();
    }

    /// `chartTypeLine`: the line, a dot on each value, and a dotted line
    /// from each down to the axis.
    fn curve(&mut self) {
        self.base();
        let first = BAR_GAP + BAR_WIDTH / 2.0;
        let points: Vec<Point> = self.sheet.values.iter().enumerate().map(|(i, v)| [i as f64 * (BAR_WIDTH + BAR_GAP), -v / self.sheet.top() * BAR_HEIGHT]).collect();
        let thick = Style { stroke_width: 2.0, ..self.style.clone() };
        self.line(&thick, [first, -BAR_GAP], &points);
        let dotted = self.dotted();
        for p in &points {
            let y = p[1] - BAR_GAP;
            self.line(&dotted, [first + p[0], y], &[[0.0, 0.0], [0.0, -y]]);
        }
        let dot = Style { fill_style: "solid".into(), ..thick };
        for p in &points {
            self.shape("ellipse", &dot, [first + p[0] - BAR_GAP / 2.0, p[1] - BAR_GAP * 1.5], BAR_GAP, BAR_GAP);
        }
    }
}

impl Editor {
    /// `renderSpreadsheet`: the elements of a chart, in one group, drawn in
    /// `stroke` and a colour of its own, to be seen on a `dark` canvas or a
    /// light one.
    pub fn chart(&self, kind: Chart, sheet: &Spreadsheet, stroke: &str, dark: bool) -> Vec<Value> {
        let colors = if dark { LIGHT_COLORS } else { COLORS };
        let style = Style {
            stroke_color: stroke.to_owned(),
            background_color: colors[random_integer() as usize % colors.len()].into(),
            fill_style: "hachure".into(),
            stroke_width: 1.0,
            round: false,
            ..Style::default()
        };
        let mut maker = Maker { sheet, group: random_id(), style, measure: self.measure.as_ref(), made: Vec::new() };
        match kind {
            Chart::Bar => maker.bars(),
            Chart::Line => maker.curve(),
        }
        maker.made
    }

    /// Puts a chart on the canvas, centred on `at` and selected.
    pub fn insert_chart(&mut self, elements: &[Value], at: Point) -> bool {
        self.finish_text();
        self.finish_open();
        self.tool = Tool::Selection;
        self.insert(elements, None, at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(title: Option<&str>, labels: Option<&[&str]>, values: &[f64]) -> Option<Spreadsheet> {
        Some(Spreadsheet { title: title.map(Into::into), labels: labels.map(|l| l.iter().map(|s| (*s).to_string()).collect()), values: values.to_vec() })
    }

    #[test]
    fn cells_are_read_as_excalidraw_reads_them() {
        let read = Spreadsheet::parse;
        // Its own tests (charts.test.ts).
        assert_eq!(read("time,value\n01:00,61\n02:00,-60\n03:00,85\n04:00,-67\n05:00,54\n06:00,95"), sheet(Some("value"), Some(&["01:00", "02:00", "03:00", "04:00", "05:00", "06:00"]), &[61., -60., 85., -67., 54., 95.]));
        assert_eq!(read("01:00,61\n02:00,-60"), sheet(None, Some(&["01:00", "02:00"]), &[61., -60.]));
        assert_eq!(read("time,01:00,02:00\nvalue,61,-60"), sheet(Some("value"), Some(&["01:00", "02:00"]), &[61., -60.]));
        // As a spreadsheet copies them; Windows line ends; the numbers first.
        assert_eq!(read("Month\tSales\r\nJan\t$1,200\r\nFeb\t-£900\r\n"), sheet(Some("Sales"), Some(&["Jan", "Feb"]), &[1200., -900.]));
        assert_eq!(read("5\ta\n6\tb"), sheet(None, Some(&["a", "b"]), &[5., 6.]));
        // One column, and a row of tab-separated ones.
        assert_eq!(read("Age\n10\n20%"), sheet(Some("Age"), None, &[10., 20.]));
        assert_eq!(read("Q1\tQ2\tQ3\n1\t2\t3"), sheet(None, Some(&["Q1", "Q2", "Q3"]), &[1., 2., 3.]));
        assert_eq!(read("1\t2\t3"), sheet(None, None, &[1., 2., 3.]));
        // An empty corner.
        assert_eq!(read("\tSales\nJan\t3\nFeb\t4"), sheet(Some("Sales"), Some(&["Jan", "Feb"]), &[3., 4.]));
    }

    #[test]
    fn what_is_no_table_is_text() {
        for text in ["", "5", "1,234", "hello", "first\nsecond", "a,b\nc,d", "Dear Ann,\nhow are you", "a\t1\nb", "x\t5", "a\tb\tc\n1\t2\t3\n4\t5\t6", "1.2.3\n1.2.4\n1.3.0", "...\n..."] {
            assert_eq!(Spreadsheet::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_decimal_comma_settles_its_column() {
        let values = |t: &str| Spreadsheet::parse(t).unwrap().values;
        assert_eq!(values("a\t1,5\nb\t2,25"), [1.5, 2.25]);
        assert_eq!(values("a\t1.234,50 €\nb\t2.000"), [1234.5, 2000.0]);
        assert_eq!(values("a\t1,234\nb\t0,5"), [1.234, 0.5]);
        assert_eq!(values("a\t1,234\nb\t2.5"), [1234.0, 2.5]);
        assert_eq!(values("a\t1,234,567.5\nb\t2,000"), [1_234_567.5, 2000.0]);
        assert_eq!(values("a\t0,125\nb\t1"), [0.125, 1.0]);
    }

    #[test]
    fn numbers_are_grouped() {
        assert_eq!([0.0, 95.0, 999.5, 1000.0, 1_234_567.891].map(grouped), ["0", "95", "999.5", "1,000", "1,234,567.891"]);
    }

    fn editor() -> Editor {
        Editor::new(scene::Scene::parse(r#"{"type":"excalidraw","elements":[]}"#).unwrap())
    }

    fn boxes(ed: &Editor, kind: Chart, values: &[f64], of: &str) -> Vec<[f64; 4]> {
        let made = ed.chart(kind, &Spreadsheet { title: None, labels: None, values: values.to_vec() }, "#111111", false);
        made.iter().filter(|e| e["type"] == of).map(|e| ["x", "y", "width", "height"].map(|k| e[k].as_f64().unwrap())).collect()
    }

    #[test]
    fn bars_stand_on_the_axis_and_negative_ones_hang() {
        let ed = editor();
        assert_eq!(boxes(&ed, Chart::Bar, &[50.0, 100.0, -25.0], "rectangle"), [[12., -140., 32., 128.], [56., -268., 32., 256.], [100., -12., 32., 64.]]);
        // Nothing above zero, and nothing at all.
        assert_eq!(boxes(&ed, Chart::Bar, &[-10.0, -5.0], "rectangle"), [[12., -12., 32., 256.], [56., -12., 32., 128.]]);
        assert_eq!(boxes(&ed, Chart::Bar, &[0.0, 0.0], "rectangle")[1], [56., -12., 32., 0.]);
        // The dots, at the values.
        assert_eq!(boxes(&ed, Chart::Line, &[50.0, 100.0], "ellipse"), [[22., -146., 12., 12.], [66., -274., 12., 12.]]);
    }

    #[test]
    fn a_chart_goes_in_as_one_group_and_one_step() {
        let mut ed = editor();
        let s = Spreadsheet::parse("Month\tSales\nJan\t3\nSeptember\t1500\n\t2").unwrap();
        let made = ed.chart(Chart::Line, &s, "#eeeeee", true);
        // Title, two names, 0 and the top, the axes and the top line; the
        // line, and a drop and a dot for each.
        assert_eq!(made.len(), 1 + 2 + 2 + 3 + 1 + 3 + 3);
        let texts: Vec<_> = made.iter().filter_map(|e| e["text"].as_str()).collect();
        assert_eq!(texts, ["Sales", "Jan", "Septe...", "0", "1,500"]);
        assert!(made.iter().all(|e| e["strokeColor"] == "#eeeeee" && e["groupIds"] == made[0]["groupIds"]));
        assert!(LIGHT_COLORS.iter().any(|c| made[0]["backgroundColor"] == *c));
        ed.tool = Tool::Rectangle;
        assert!(ed.insert_chart(&made, [500.0, 300.0]));
        assert_eq!((ed.selection.len(), ed.tool), (made.len(), Tool::Selection));
        let c = crate::geometry::center(crate::geometry::bounds_of(ed.scene.visible()).unwrap());
        assert!((c[0] - 500.0).abs() < 1e-6 && (c[1] - 300.0).abs() < 1e-6, "{c:?}");
        ed.undo();
        assert_eq!(ed.scene.visible().count(), 0);
    }
}
