//! Single characters as pictures: emoji in the colour font format (COLR 1)
//! that iced's text does not draw, and resvg does.

use crate::{escape, straight, Spare};
use resvg::usvg::{fontdb, Options, Tree};
use std::sync::Arc;

pub struct Painter {
    family: String,
    fonts: Arc<fontdb::Database>,
}

impl Painter {
    /// The picture around a character, in font sizes: how far it reaches to
    /// the left and above the baseline, its width and its height.
    pub const BOX: [f64; 4] = [0.125, 1.125, 1.5, 1.5];

    /// None for a font iced draws itself.
    pub fn new(font: Spare) -> Option<Self> {
        let face = ttf_parser::RawFace::parse((*font.data).as_ref(), 0).ok()?;
        let colors = face.table(ttf_parser::Tag::from_bytes(b"COLR"))?;
        if colors.get(..2)? == [0, 0] {
            return None;
        }
        let mut fonts = fontdb::Database::new();
        fonts.load_font_source(fontdb::Source::Binary(font.data));
        Some(Self { family: font.family, fonts: Arc::new(fonts) })
    }

    /// `text`, one character, at this font size in pixels: width, height, RGBA.
    pub fn picture(&self, text: &str, size: u32) -> Option<(u32, u32, Vec<u8>)> {
        let size = f64::from(size);
        let [left, up, w, h] = Self::BOX.map(|d| d * size);
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><text x="{left}" y="{up}" font-family="'{}'" font-size="{size}px">{}</text></svg>"#,
            escape(&self.family),
            escape(text)
        );
        let options = Options { fontdb: self.fonts.clone(), ..Options::default() };
        let tree = Tree::from_str(&svg, &options).ok()?;
        let mut pixmap = resvg::tiny_skia::Pixmap::new(w.ceil() as u32, h.ceil() as u32)?;
        resvg::render(&tree, resvg::tiny_skia::Transform::identity(), &mut pixmap.as_mut());
        Some(straight(pixmap))
    }
}
