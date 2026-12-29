//! `--script FILE`: editor actions replayed at start-up, before the first
//! frame, so a `--screenshot` can show the app after edits. One action per
//! line, in scene coordinates:
//!
//!   tool rectangle|diamond|ellipse|arrow|line|draw|selection
//!   drag X0 Y0 X1 Y1 [shift] [alt]
//!   click X Y [shift]
//!   key K [ctrl] [shift]       K: a letter, delete, escape, left, right, up, down
//!   copy-paste X Y             copy the selection, paste it centred on X Y
//!   save PATH                  write the drawing as Ctrl+S does
//!   text X Y WORDS…            type new text at X Y (`\n` for a new line)
//!   dbl X Y WORDS…             double-click there, type, finish
//!   type X Y WORDS…            double-click there and type, still typing
//!   prop NAME VALUE            a properties panel change: stroke, background
//!                              (colours), fill, width, style, rough, round,
//!                              arrow-type (sharp, round, elbow), start, end (an arrowhead or none),
//!                              font, size, align, valign, opacity
//!   popup NAME                 the panel's popup open in the screenshot:
//!                              stroke, background, start, end, fonts
//!   context X Y                the right-click menu open at X Y
//!
//! Lines starting with `#` are comments.

use editor::{Editor, Key, Modifiers, Prop, Tool};

pub fn run(editor: &mut Editor, text: &str) -> Result<(), String> {
    for (n, line) in text.lines().enumerate().map(|(n, l)| (n + 1, l.trim())) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let flag = |name: &str| words.contains(&name);
        let m = Modifiers {
            shift: flag("shift"),
            alt: flag("alt"),
            ctrl: flag("ctrl"),
        };
        let num = |i: usize| -> Result<f64, String> {
            words
                .get(i)
                .and_then(|w| w.parse().ok())
                .ok_or_else(|| format!("line {n}: expected a number in {line:?}"))
        };
        match words[0] {
            // The app's, not the editor's.
            "popup" | "context" => {}
            "tool" => {
                editor.tool = match words.get(1).copied() {
                    Some("rectangle") => Tool::Rectangle,
                    Some("diamond") => Tool::Diamond,
                    Some("ellipse") => Tool::Ellipse,
                    Some("arrow") => Tool::Arrow,
                    Some("line") => Tool::Line,
                    Some("draw") => Tool::FreeDraw,
                    Some("eraser") => Tool::Eraser,
                    Some("frame") => Tool::Frame,
                    Some("laser") => Tool::Laser,
                    Some("selection") => Tool::Selection,
                    other => return Err(format!("line {n}: unknown tool {other:?}")),
                }
            }
            "prop" => {
                let value = words.get(2).copied().unwrap_or("");
                let f = || num(2);
                let head = || (value != "none").then(|| value.to_owned());
                editor.set_prop(match words.get(1).copied() {
                    Some("stroke") => Prop::StrokeColor(value.into()),
                    Some("background") => Prop::BackgroundColor(value.into()),
                    Some("fill") => Prop::FillStyle(value.into()),
                    Some("width") => Prop::StrokeWidth(f()?),
                    Some("style") => Prop::StrokeStyle(value.into()),
                    Some("rough") => Prop::Roughness(f()?),
                    Some("round") => Prop::Round(value == "true"),
                    Some("arrow-type") => Prop::ArrowType(match value {
                        "elbow" => editor::ArrowType::Elbow,
                        "round" => editor::ArrowType::Round,
                        _ => editor::ArrowType::Sharp,
                    }),
                    Some("start") => Prop::StartArrowhead(head()),
                    Some("end") => Prop::EndArrowhead(head()),
                    Some("font") => Prop::FontFamily(f()?),
                    Some("size") => Prop::FontSize(f()?),
                    Some("align") => Prop::TextAlign(value.into()),
                    Some("valign") => Prop::VerticalAlign(value.into()),
                    Some("opacity") => Prop::Opacity(f()?),
                    other => return Err(format!("line {n}: unknown property {other:?}")),
                });
            }
            "drag" => {
                let (a, b) = ([num(1)?, num(2)?], [num(3)?, num(4)?]);
                editor.pointer_down(a, m);
                for i in 1..=8 {
                    let t = f64::from(i) / 8.0;
                    editor.pointer_move([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], m);
                }
                editor.pointer_up(b, m);
            }
            "click" => {
                let p = [num(1)?, num(2)?];
                editor.pointer_down(p, m);
                editor.pointer_up(p, m);
            }
            "key" => {
                let key = match words.get(1).copied() {
                    Some("delete") => Key::Delete,
                    Some("escape") => Key::Escape,
                    Some("left") => Key::Left,
                    Some("right") => Key::Right,
                    Some("up") => Key::Up,
                    Some("down") => Key::Down,
                    Some(k) if k.chars().count() == 1 => Key::Char(k.chars().next().unwrap_or(' ')),
                    other => return Err(format!("line {n}: unknown key {other:?}")),
                };
                editor.key(key, m);
            }
            "copy-paste" => {
                let text = editor
                    .copy()
                    .ok_or_else(|| format!("line {n}: nothing selected to copy"))?;
                editor.paste(&text, [num(1)?, num(2)?]);
            }
            "type" => {
                editor.double_click([num(1)?, num(2)?]);
                editor.set_text(&words[3..].join(" ").replace("\\n", "\n"));
            }
            "text" | "dbl" => {
                let p = [num(1)?, num(2)?];
                let typed = words[3..].join(" ").replace("\\n", "\n");
                if words[0] == "text" {
                    editor.start_text(p);
                } else {
                    editor.double_click(p);
                }
                editor.set_text(&typed);
                editor.finish_text();
            }
            "save" => {
                let path = words
                    .get(1)
                    .ok_or_else(|| format!("line {n}: save needs a path"))?;
                excalidraw_desktop_core::files::write_atomic(
                    std::path::Path::new(path),
                    editor.scene.to_file_json().as_bytes(),
                )?;
            }
            other => return Err(format!("line {n}: unknown action {other:?}")),
        }
    }
    Ok(())
}
