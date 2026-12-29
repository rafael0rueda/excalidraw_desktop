//! View mode (Alt+R) and zen mode (Alt+Z), as Excalidraw 0.18.1 has them.
//!
//! In view mode the drawing is only looked at: any drag pans (but with the
//! laser pointer), links are followed, what changes the drawing is hidden or does nothing. Zen mode
//! hides everything beside the drawing but the tools, and draws snap lines
//! as their crosses only. Both are the app's, not a drawing's, and are not
//! remembered.

use crate::chrome::{chip, island, small};
use crate::{App, Message};
use editor::Tool;
use iced::keyboard::{key::Named, Key, Modifiers};
use iced::widget::{button, container, opaque};
use iced::{Element, Length};

impl App {
    /// Alt+R and the right-click menu.
    pub fn toggle_view_mode(&mut self) {
        self.view_mode = !self.view_mode;
        self.status = None;
        if !self.view_mode {
            return;
        }
        self.popup = None;
        self.library.open = false;
        self.library.drag = None;
        self.view_only();
        self.status = Some("View mode: Alt+R, or a right click, to edit again".into());
    }

    /// The drawing in view, with nothing half done and nothing selected.
    pub fn view_only(&mut self) {
        let editor = &mut self.tab_mut().doc.editor;
        editor.finish_text();
        editor.finish_open();
        // A crop ends as it is; anything else under way goes back.
        if editor.cropping().is_some() {
            editor.key(editor::Key::Escape, editor::Modifiers::default());
        }
        editor.cancel_gesture();
        if editor.tool != Tool::Laser {
            editor.tool = Tool::Selection;
        }
        editor.select(Vec::new());
    }

    /// Alt+Z, the right-click menu and "Exit zen mode".
    pub fn toggle_zen(&mut self) {
        self.zen = !self.zen;
        if self.zen {
            self.popup = None;
            self.library.open = false;
            self.library.drag = None;
        }
    }

    /// A click in view mode: a link is followed, else the selection (from
    /// a right click) let go.
    pub fn view_click(&mut self, p: [f64; 2]) {
        if self.context.take().is_some() {
            return;
        }
        match self.tab().doc.editor.link_at(p) {
            Some(link) => self.follow_link(&link),
            None => self.tab_mut().doc.editor.select(Vec::new()),
        }
    }
}

/// Whether a key still works in view mode: what looks, copies, exports or
/// is about tabs and files, and not what changes the drawing.
pub fn works_viewing(key: &Key, shortcut: &str, typed: &str, m: Modifiers) -> bool {
    let (ctrl, shift, alt) = (m.command(), m.shift(), m.alt());
    match shortcut {
        _ if typed == "?" && !ctrl => true,
        "PageUp" | "PageDown" => true,
        // The laser pointer, out and away.
        "k" => !ctrl && !shift && !alt,
        _ if *key == Key::Named(Named::Escape) => true,
        _ if *key == Key::Named(Named::Tab) => true,
        "r" | "z" => alt && !ctrl && !shift,
        "1" | "2" | "!" | "@" if !ctrl => shift,
        // Ctrl+Shift+comma is smaller text; without Shift, the themes.
        "," => ctrl && !shift && !alt,
        "s" | "o" | "n" | "t" | "w" | "q" | "c" | "=" | "+" | "-" | "_" | "0" | "'" => ctrl && !alt,
        "f" => ctrl && !shift,
        "e" => ctrl && shift,
        d if d.len() == 1 && ("1"..="9").contains(&d) => ctrl,
        _ => false,
    }
}

/// "Exit zen mode", at the bottom right.
pub fn exit_zen(app: &App) -> Option<Element<'_, Message>> {
    let look = app.look();
    let b = button(small("Exit zen mode")).on_press(Message::Context(crate::context_menu::Action::ToggleZen)).padding([6, 10]).style(chip(look, false));
    let b = container(opaque(container(b).padding(3).style(island(look))));
    app.zen.then(|| b.align_right(Length::Fill).align_bottom(Length::Fill).padding(12).into())
}
