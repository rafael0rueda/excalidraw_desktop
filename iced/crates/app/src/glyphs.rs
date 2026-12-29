//! Characters the drawing's fonts do not have: symbols, other scripts and
//! emoji. Another font installed on the system has them, picked by iced's
//! text shaping; what it cannot draw, an emoji in colour, is drawn here as a
//! picture. The exports are told which font was picked, and use the same.

use crate::{paint, Message};
use iced::advanced::graphics::text::cosmic_text::{self, fontdb, Fallback, PlatformFallback};
use iced::advanced::graphics::text::{font_system, to_attributes};
use iced::advanced::image::Renderer as _;
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{layout, mouse, renderer, Layout, Widget};
use iced::widget::image::Handle;
use iced::{Element, Font, Length, Point, Rectangle, Size};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, Mutex};

/// Where to look before anywhere else. The emoji font has plain symbols too
/// (♥, ⚠), so it comes after those that draw them in the text's colour, as a
/// browser does.
struct Fallbacks;

impl Fallback for Fallbacks {
    fn common_fallback(&self) -> &[&'static str] {
        &[
            // Hand-drawn, and with the CJK glyphs Excalidraw ships.
            "Excalifont",
            "Noto Sans",
            "Noto Sans Symbols",
            "Noto Sans Symbols2",
            "Noto Sans Symbols 2",
            "Noto Sans Math",
            "Adwaita Sans",
            "Noto Color Emoji",
            "DejaVu Sans",
            "FreeSans",
        ]
    }

    fn forbidden_fallback(&self) -> &[&'static str] {
        &[]
    }

    fn script_fallback(&self, script: unicode_script::Script, locale: &str) -> &[&'static str] {
        PlatformFallback.script_fallback(script, locale)
    }
}

/// Before any text is laid out: fonts are looked for in this order.
pub fn set_order(system: &mut cosmic_text::FontSystem) {
    let empty = cosmic_text::FontSystem::new_with_locale_and_db(String::new(), fontdb::Database::new());
    let (locale, db) = std::mem::replace(system, empty).into_locale_and_db();
    *system = cosmic_text::FontSystem::new_with_locale_and_db_and_fallback(locale, db, Fallbacks);
}

/// A glyph of a line, and whether another font than the line's draws it.
struct Run {
    range: Range<usize>,
    font: fontdb::ID,
    x: f32,
    other: bool,
}

struct Line {
    runs: Vec<Run>,
    width: f32,
    baseline: f32,
}

type Data = Arc<dyn AsRef<[u8]> + Send + Sync>;

/// Shapes a line as the canvas does: its glyphs from left to right.
fn shape(system: &mut cosmic_text::FontSystem, line: &str, font: Font, size: f32, height: f32) -> Line {
    let none = Line { runs: Vec::new(), width: 0.0, baseline: 0.0 };
    shape_all(system, line, font, size, height, None).into_iter().next().map_or(none, |l| l.1)
}

/// The lines a text makes when it is `width` wide, each with the part of the
/// text (a paragraph) its glyphs are of.
fn shape_all<'a>(system: &mut cosmic_text::FontSystem, text: &'a str, font: Font, size: f32, height: f32, width: Option<f32>) -> Vec<(&'a str, Line)> {
    let mut buffer = cosmic_text::Buffer::new(system, cosmic_text::Metrics::new(size.max(1.0), height.max(1.0)));
    buffer.set_size(system, width, None);
    let own = match font.family {
        iced::font::Family::Name(own) => own.to_owned(),
        _ => system.db().family_name(&fontdb::Family::SansSerif).to_owned(),
    };
    buffer.set_text(system, text, &to_attributes(font), cosmic_text::Shaping::Advanced, None);
    buffer.shape_until_scroll(system, false);
    let paragraphs: Vec<&str> = text.lines().collect();
    let mut all = Vec::new();
    for run in buffer.layout_runs() {
        let mut out = Line { runs: Vec::new(), width: run.line_w, baseline: run.line_y };
        for g in run.glyphs {
            let is_own = system.db().face(g.font_id).is_some_and(|f| f.families.iter().any(|(n, _)| *n == own));
            out.runs.push(Run { range: g.start..g.end, font: g.font_id, x: g.x, other: !is_own });
        }
        all.push((paragraphs.get(run.line_i).copied().unwrap_or(""), out));
    }
    all
}

/// A font's family and its file.
fn source(system: &cosmic_text::FontSystem, id: fontdb::ID) -> Option<(String, Data)> {
    let face = system.db().face(id)?;
    let data: Data = match &face.source {
        fontdb::Source::Binary(data) | fontdb::Source::SharedFile(_, data) => data.clone(),
        fontdb::Source::File(path) => Arc::new(std::fs::read(path).ok()?),
    };
    Some((face.families.first()?.0.clone(), data))
}

/// Whether any of a line could be in another font: a quick no for most.
fn may_lack(line: &str) -> bool {
    line.chars().any(|c| c >= '\u{180}')
}

/// The same for emoji, whose lines are shaped once more each time they are
/// drawn: not for accents, dashes or CJK.
fn may_have_emoji(line: &str) -> bool {
    line.chars().any(|c| matches!(c, '\u{20e3}' | '\u{2100}'..='\u{2bff}' | '\u{fe0f}' | '\u{1f000}'..='\u{1ffff}'))
}

/// A line as the canvas draws it, for the exports (`export::SpareOf`).
pub fn spare(line: &str, family: f64) -> (Vec<export::Piece>, f64) {
    const SIZE: f32 = 100.0;
    let none = (Vec::new(), 0.0);
    if !may_lack(line) {
        return none;
    }
    let Ok(mut system) = font_system().write() else { return none };
    let system = system.raw();
    let shaped = shape(system, line, paint::font(family), SIZE, SIZE);
    if shaped.runs.iter().all(|r| !r.other) {
        return none;
    }
    // Next to each other in the text too, forwards or backwards.
    let mut joined: Vec<Run> = Vec::new();
    for r in shaped.runs {
        match joined.last_mut() {
            Some(l) if l.font == r.font && r.range.start <= l.range.end && l.range.start <= r.range.end => {
                l.range = l.range.start.min(r.range.start)..l.range.end.max(r.range.end);
            }
            _ => joined.push(r),
        }
    }
    let mut fonts: HashMap<fontdb::ID, Option<export::Spare>> = HashMap::new();
    let pieces = joined
        .into_iter()
        .map(|r| {
            let font = fonts.entry(r.font).or_insert_with(|| source(system, r.font).map(|(family, data)| export::Spare { family, data }));
            export::Piece { x: f64::from(r.x / SIZE), spare: font.clone().filter(|_| r.other), range: r.range }
        })
        .collect();
    (pieces, f64::from(shaped.width / SIZE))
}

/// An emoji to be drawn over the gap its glyph leaves: its place in the line
/// (from the line's left end and top), and its picture.
pub struct Picture {
    pub at: [f32; 2],
    pub size: [f32; 2],
    pub handle: Handle,
}

/// Pictures kept, and the painters of the fonts they come from (None: iced
/// draws that one itself).
#[derive(Default)]
struct Kept {
    painters: HashMap<fontdb::ID, Option<Arc<export::Painter>>>,
    pictures: HashMap<(fontdb::ID, String, u32), Option<Handle>>,
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
/// More than any drawing has at once; past it, they are made again.
const MOST_KEPT: usize = 500;
/// The largest picture, in pixels.
const LARGEST: u32 = 512;

/// The emoji in a line of this size, seen at `zoom`, and the line's width.
pub fn pictures(line: &str, family: f64, size: f32, height: f32, zoom: f32) -> (Vec<Picture>, f32) {
    pictures_in(line, paint::font(family), size, height, zoom, None)
}

/// The same for a text of any font, and as many lines as it makes when it is
/// `width` wide; the width of the first.
fn pictures_in(text: &str, font: Font, size: f32, height: f32, zoom: f32, width: Option<f32>) -> (Vec<Picture>, f32) {
    let none = (Vec::new(), 0.0);
    if !may_have_emoji(text) {
        return none;
    }
    let Ok(mut kept) = KEPT.lock() else { return none };
    let kept = kept.get_or_insert_default();
    // The painters first: the fonts are let go of before they paint.
    let lines = {
        let Ok(mut system) = font_system().write() else { return none };
        let system = system.raw();
        let lines = shape_all(system, text, font, size, height, width);
        for r in lines.iter().flat_map(|l| &l.1.runs).filter(|r| r.other) {
            let make = || source(system, r.font).and_then(|(family, data)| export::Painter::new(export::Spare { family, data })).map(Arc::new);
            kept.painters.entry(r.font).or_insert_with(make);
        }
        lines
    };
    // As many pixels as it is seen in, on a dense screen too. A power of
    // two, so that zooming does not make one for every step.
    let pixels = ((size * zoom * 1.5) as u32).clamp(16, LARGEST).next_power_of_two();
    let mut out = Vec::new();
    for (paragraph, line) in &lines {
        for r in line.runs.iter().filter(|r| r.other) {
            let Some(Some(painter)) = kept.painters.get(&r.font) else { continue };
            let Some(text) = paragraph.get(r.range.clone()) else { continue };
            if kept.pictures.len() > MOST_KEPT {
                kept.pictures.clear();
            }
            let handle = kept
                .pictures
                .entry((r.font, text.to_owned(), pixels))
                .or_insert_with(|| painter.picture(text, pixels).map(|(w, h, rgba)| Handle::from_rgba(w, h, rgba)))
                .clone();
            let Some(handle) = handle else { continue };
            let [left, up, w, h] = export::Painter::BOX.map(|d| d as f32 * size);
            out.push(Picture { at: [r.x - left, line.baseline - up], size: [w, h], handle });
        }
    }
    (out, lines.first().map_or(0.0, |l| l.1.width))
}

/// A text of the window, `shown` drawing it at `size` from its left side:
/// with its emoji in colour, if there are any.
pub fn label<'a>(text: impl Into<String>, size: f32, shown: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let text = text.into();
    let shown = shown.into();
    if may_have_emoji(&text) { Element::new(Label { text, size, shown }) } else { shown }
}

struct Label<'a> {
    text: String,
    size: f32,
    shown: Element<'a, Message>,
}

impl Widget<Message, iced::Theme, iced::Renderer> for Label<'_> {
    fn size(&self) -> Size<Length> {
        self.shown.as_widget().size()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.shown)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.shown));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let inner = self.shown.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(inner.size(), vec![inner])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        if let Some(inner) = layout.children().next() {
            self.shown.as_widget_mut().operate(&mut tree.children[0], inner, renderer, operation);
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &iced::Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let Some(inner) = layout.children().next() else { return };
        self.shown.as_widget().draw(&tree.children[0], renderer, theme, style, inner, cursor, viewport);
        let bounds = layout.bounds();
        // As iced's texts are, when nothing is said of it.
        let height = self.size * 1.3;
        // A line that is cut short was not wrapped. Some room is for rounding.
        let width = (bounds.height > height * 1.5).then_some(bounds.width + 0.5);
        for p in pictures_in(&self.text, Font::DEFAULT, self.size, height, 1.0, width).0 {
            let at = Rectangle::new(Point::new(bounds.x + p.at[0], bounds.y + p.at[1]), Size::new(p.size[0], p.size[1]));
            if let Some(clip) = bounds.intersection(viewport) {
                renderer.draw_image(iced::advanced::image::Image::new(p.handle), at, clip.expand(2.0));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// None where there is no colour emoji font: CI.
    fn emoji() -> Option<Vec<Picture>> {
        crate::load_fonts();
        let has = font_system().write().unwrap().raw().db().faces().any(|f| f.families.iter().any(|(n, _)| n == "Noto Color Emoji"));
        let there = pictures("1 😀", 5.0, 20.0, 25.0, 1.0).0;
        (has && !there.is_empty()).then_some(there)
    }

    #[test]
    fn plain_text_is_left_alone() {
        crate::load_fonts();
        assert!(spare("Hello, wörld 123 ł", 5.0).0.is_empty());
        assert!(pictures("Hello, wörld 123", 5.0, 20.0, 25.0, 1.0).0.is_empty());
    }

    #[test]
    fn an_emoji_is_a_picture_where_it_belongs() {
        let Some(there) = emoji() else { return eprintln!("no colour emoji font; skipped") };
        assert_eq!(there.len(), 1);
        assert!(there[0].at[0] > 5.0, "after the 1");
        let Handle::Rgba { width, height, pixels, .. } = &there[0].handle else { panic!() };
        let seen = pixels.chunks(4).filter(|p| p[3] > 200).count();
        assert!(seen > (width * height / 5) as usize, "{seen} of {width}×{height}");
        assert!(pixels.chunks(4).any(|p| p[3] > 200 && p[0] > p[2].saturating_add(80)), "yellow");
        // Several characters, one picture; a plain symbol, none.
        assert_eq!(pictures("👨‍👩‍👧🇪🇸", 5.0, 20.0, 25.0, 1.0).0.len(), 2);
    }

    #[test]
    fn a_wrapped_text_has_them_on_its_lines() {
        if emoji().is_none() {
            return eprintln!("no colour emoji font; skipped");
        }
        let of = |width| pictures_in("one 😀 two three four 🎉\nfive 😀", Font::DEFAULT, 13.0, 17.0, 1.0, width).0.iter().map(|p| (p.at[1] / 17.0).round() as i32).collect::<Vec<_>>();
        let (free, narrow) = (of(None), of(Some(70.0)));
        assert_eq!((free[0], free[1], free[2] - free[0]), (free[0], free[0], 1));
        assert!(narrow.len() == 3 && narrow[1] > narrow[0] && narrow[2] > narrow[1], "{narrow:?}");
    }

    #[test]
    fn a_line_is_split_by_font_in_order() {
        if emoji().is_none() {
            return eprintln!("no colour emoji font; skipped");
        }
        let line = "a 😀😀 b عربي c";
        let (pieces, width) = spare(line, 5.0);
        let texts: Vec<&str> = pieces.iter().map(|p| line[p.range.clone()].trim()).collect();
        assert_eq!((texts[0], texts[1], pieces[0].spare.is_none(), pieces[1].spare.is_some()), ("a", "😀😀", true, true));
        // All of it, each piece after the last.
        assert_eq!(pieces.iter().map(|p| p.range.len()).sum::<usize>(), line.len());
        assert!(pieces.windows(2).all(|p| p[0].x < p[1].x) && pieces.last().unwrap().x < width);
    }

    #[test]
    fn any_line_is_drawn_in_a_png() {
        crate::load_fonts();
        // usvg panics on the like of these in one element.
        let text = "a ♥ ⚠ ☎ → ✓ ✅ ⭐ 1😀2 👨‍👩‍👧🇪🇸 عربي한 b\nשלום 😀 abc\né ﷺ กำ 😀\n한글";
        let elements: Vec<_> = [1, 2, 3, 5, 6, 7, 8]
            .iter()
            .map(|f| serde_json::json!({ "type": "text", "id": f.to_string(), "x": 0, "y": f * 130, "width": 600, "height": 100, "text": text, "fontSize": 20, "fontFamily": f, "lineHeight": 1.25, "strokeColor": "#1971c2", "seed": 1 }))
            .collect();
        let scene = scene::Scene::parse(&serde_json::json!({ "type": "excalidraw", "elements": elements }).to_string()).unwrap();
        let x = export::Export { scene: &scene, only: None, canvas: "#ffffff", transparent: true, font: &paint::export_font, spare: &spare };
        let (_, _, px) = x.rgba(1.0).unwrap();
        assert!(px.chunks(4).any(|p| p[3] > 0) || crate::FONTS.is_empty());
        if emoji().is_none() {
            return;
        }
        // As faint as its text.
        let e = serde_json::json!({ "type": "text", "id": "e", "x": 0, "y": 0, "width": 40, "height": 25, "text": "😀", "fontSize": 20, "fontFamily": 5, "opacity": 40, "seed": 1 });
        let scene = scene::Scene::parse(&serde_json::json!({ "type": "excalidraw", "elements": [e] }).to_string()).unwrap();
        let (_, _, px) = export::Export { scene: &scene, ..x }.rgba(1.0).unwrap();
        let most = px.chunks(4).map(|p| p[3]).max().unwrap();
        assert!((95..=110).contains(&most), "{most}");
    }
}
