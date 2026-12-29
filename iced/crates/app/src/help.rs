//! The keyboard shortcuts, in a list: "?" or the File menu.

use crate::chrome::{island, primary, small};
use crate::theme::Look;
use crate::{Answer, Message};
use iced::widget::{button, column, container, row, scrollable, text, Space};
use iced::{Color, Element, Length};

type Section = (&'static str, &'static [(&'static str, &'static str)]);

const LEFT: &[Section] = &[
    (
        "Tools",
        &[
            ("Hand", "H, or hold Space"),
            ("Selection", "V or 1"),
            ("Rectangle", "R or 2"),
            ("Diamond", "D or 3"),
            ("Ellipse", "O or 4"),
            ("Arrow", "A or 5"),
            ("Line", "L or 6"),
            ("Draw", "P or 7"),
            ("Text", "T or 8"),
            ("Insert image", "9"),
            ("Eraser", "E or 0"),
            ("Frame", "F"),
            ("Laser pointer", "K"),
            ("Keep the tool after drawing", "Q"),
        ],
    ),
    (
        "Drawing",
        &[
            ("Line or arrow with many points", "Click, click, …"),
            ("Finish it", "Escape or Enter"),
            ("Edit a line's points", "Double-click"),
            ("Let go of an elbow arrow's segment", "Double-click its handle"),
            ("Add a joined shape", "Ctrl+Arrow"),
            ("Go to a joined shape", "Alt+Arrow"),
            ("Add or edit text", "Double-click or Enter"),
            ("Finish typing", "Escape or Ctrl+Enter"),
            ("Crop an image", "Double-click or Enter"),
        ],
    ),
    (
        "View",
        &[
            ("Zoom", "Ctrl+Wheel, Ctrl++, Ctrl+−"),
            ("Zoom to 100%", "Ctrl+0"),
            ("Whole drawing", "Shift+1"),
            ("Selection", "Shift+2"),
            ("Move up or down a page", "PageUp, PageDown"),
            ("Move left or right a page", "Shift+PageUp, Shift+PageDown"),
            ("Grid", "Ctrl+'"),
            ("Snap to objects", "Alt+S, or hold Ctrl"),
            ("View mode", "Alt+R"),
            ("Zen mode", "Alt+Z"),
            ("Exact sizes and positions", "Alt+/"),
            ("Command palette", "Ctrl+/ or Ctrl+Shift+P"),
        ],
    ),
];

const RIGHT: &[Section] = &[
    (
        "Editing",
        &[
            ("Undo", "Ctrl+Z"),
            ("Redo", "Ctrl+Shift+Z or Ctrl+Y"),
            ("Cut, copy, paste", "Ctrl+X, Ctrl+C, Ctrl+V"),
            ("Select several library shapes", "Shift+Click"),
            ("Paste as plain text", "Ctrl+Shift+V"),
            ("Duplicate", "Ctrl+D or Alt+Drag"),
            ("Select all", "Ctrl+A"),
            ("Find text", "Ctrl+F"),
            ("Delete", "Delete"),
            ("Reset the canvas", "Ctrl+Delete"),
            ("Move", "Arrow keys, further with Shift"),
            ("Copy, paste styles", "Ctrl+Alt+C, Ctrl+Alt+V"),
            ("Stroke, background colour", "S, G"),
            ("Font", "Shift+F"),
            ("Pick the stroke colour from the window", "Shift+S"),
            ("Pick the background colour from the window", "I or Shift+G"),
            ("Smaller, larger text", "Ctrl+Shift+<, Ctrl+Shift+>"),
            ("Link", "Ctrl+K"),
            ("Lock or unlock", "Ctrl+Shift+L"),
        ],
    ),
    (
        "Arranging",
        &[
            ("Group, ungroup", "Ctrl+G, Ctrl+Shift+G"),
            ("Work inside a group", "Double-click"),
            ("Backward, forward", "Ctrl+[, Ctrl+]"),
            ("To back, to front", "Ctrl+Shift+[, Ctrl+Shift+]"),
            ("Align", "Ctrl+Shift+Arrow"),
            ("Distribute", "Alt+H, Alt+V"),
            ("Flip", "Shift+H, Shift+V"),
        ],
    ),
    (
        "Drawings",
        &[
            ("New tab, close tab", "Ctrl+N, Ctrl+W"),
            ("Next, previous tab", "Ctrl+Tab, Ctrl+Shift+Tab"),
            ("Go to a tab", "Ctrl+1 … Ctrl+9"),
            ("Open, save, save as", "Ctrl+O, Ctrl+S, Ctrl+Shift+S"),
            ("Export as PNG", "Ctrl+Shift+E"),
            ("Copy as an image", "Ctrl+Shift+C"),
            ("Customise themes", "Ctrl+,"),
            ("Quit", "Ctrl+Q"),
        ],
    ),
];

fn list<'a>(look: Look, sections: &[Section]) -> Element<'a, Message> {
    let mut col = column![].spacing(4).width(Length::Fill);
    for (i, (name, entries)) in sections.iter().enumerate() {
        if i > 0 {
            col = col.push(Space::new().height(8));
        }
        col = col.push(text(*name).size(14).color(look.accent));
        for (what, keys) in *entries {
            col = col.push(row![small(*what).width(Length::FillPortion(1)), small(*keys).color(look.text).width(Length::FillPortion(1))].spacing(8));
        }
    }
    col.into()
}

pub fn view<'a>(look: Look) -> Element<'a, Message> {
    let lists = row![list(look, LEFT), list(look, RIGHT)].spacing(28).padding(iced::Padding { right: 14.0, ..iced::Padding::ZERO });
    let ok = button(small("Close")).on_press(Message::Answer(Answer::Cancel)).padding([6, 12]).style(primary(look));
    let card = column![text("Keyboard shortcuts").size(16), container(scrollable(lists)).max_height(560), row![Space::new().width(Length::Fill), ok]];
    let card = container(card.spacing(14).width(820)).padding(20).style(island(look));
    container(card)
        .center(Length::Fill)
        .padding(16)
        .style(move |_| container::Style { background: Some(Color { a: 0.6, ..look.canvas }.into()), ..container::Style::default() })
        .into()
}

#[cfg(test)]
mod tests {
    /// The README repeats this list; neither may change without the other.
    #[test]
    fn the_readme_lists_the_same_shortcuts() {
        let readme = include_str!("../../../../README.md");
        let section = readme.split("## Keyboard shortcuts").nth(1).and_then(|s| s.split("\n## ").next()).unwrap();
        let mut rows = section.lines().filter(|l| l.starts_with("| ") && !l.starts_with("| Action"));
        for (what, keys) in super::LEFT.iter().chain(super::RIGHT).flat_map(|(_, entries)| *entries) {
            assert_eq!(rows.next(), Some(format!("| {what} | {keys} |").as_str()));
        }
        assert_eq!(rows.next(), None);
    }
}
