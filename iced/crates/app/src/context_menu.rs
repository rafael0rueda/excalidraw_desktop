//! The right-click menu, with Excalidraw 0.18.1's entries
//! (`getContextMenuItems`) for what this build does: one for the canvas,
//! one for the selection. A right click on something not selected selects
//! it first; on nothing, it clears the selection.

use crate::chrome::{chip, island, small};
use crate::{library, App, Message};
use editor::{Axis, Tool};
use iced::widget::{button, column, container, opaque, pin, row, Space};
use iced::{clipboard, Alignment, Background, Element, Length, Point, Task};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Cut,
    Copy,
    Paste,
    CopyPng,
    CopySvg,
    SelectInFrame,
    EmptyFrame,
    WrapInFrame,
    AutoResize,
    Crop,
    CopyStyles,
    PasteStyles,
    Group,
    Ungroup,
    UnbindText,
    BindText,
    WrapText,
    AddToLibrary,
    SendBackward,
    BringForward,
    SendToBack,
    BringToFront,
    FlipX,
    FlipY,
    Link,
    Duplicate,
    Lock,
    Delete,
    SelectAll,
    UnlockAll,
    ToggleGrid,
    ToggleStats,
    ToggleSnapping,
    ToggleZen,
    ToggleView,
}

/// The menu's width, and an entry's height, for keeping it on screen.
const WIDTH: f32 = 250.0;
const ENTRY: f32 = 27.0;

/// One entry, or a rule between groups.
enum Entry {
    Item(&'static str, &'static str, Action),
    Rule,
}

impl App {
    /// A right click at `p` in the drawing, `screen` in the window.
    pub fn open_context(&mut self, p: [f64; 2], screen: Point) {
        self.popup = None;
        self.pointer = p;
        let editor = &mut self.tabs[self.active].doc.editor;
        editor.finish_text();
        editor.tool = Tool::Selection;
        let hit = editor.element_at(p).map(|e| e.id.clone());
        match hit {
            Some(id) => {
                if !editor.selection.contains(&id) {
                    editor.select(vec![id]);
                }
            }
            None => editor.selection.clear(),
        }
        self.context = Some(screen);
    }

    fn entries(&self) -> Vec<Entry> {
        use Action::*;
        use Entry::{Item, Rule};
        let editor = &self.tab().doc.editor;
        let grid = Item(if editor.grid_size().is_some() { "Hide grid" } else { "Show grid" }, "Ctrl+'", ToggleGrid);
        let zen = Item(if self.zen { "Exit zen mode" } else { "Zen mode" }, "Alt+Z", ToggleZen);
        let view = Item(if self.view_mode { "Exit view mode" } else { "View mode" }, "Alt+R", ToggleView);
        if self.view_mode {
            let copies = [Item("Copy to clipboard as PNG", "Ctrl+Shift+C", CopyPng), Item("Copy to clipboard as SVG", "", CopySvg)];
            let mut v = Vec::new();
            if !editor.selection.is_empty() {
                v.push(Item("Copy", "Ctrl+C", Copy));
            }
            v.extend(copies);
            v.extend([Rule, grid, zen, view]);
            return v;
        }
        if editor.selection.is_empty() {
            let mut v = vec![Item("Paste", "Ctrl+V", Paste), Rule, Item("Copy to clipboard as PNG", "Ctrl+Shift+C", CopyPng), Item("Copy to clipboard as SVG", "", CopySvg), Rule, Item("Select all", "Ctrl+A", SelectAll)];
            if editor.any_locked() {
                v.push(Item("Unlock all", "", UnlockAll));
            }
            v.extend([Rule, grid]);
            v.push(Item(if self.snapping { "Stop snapping to objects" } else { "Snap to objects" }, "Alt+S", ToggleSnapping));
            v.extend([zen, view, Item(if self.stats.is_some() { "Hide the properties panel" } else { "Drawing and shape properties" }, "Alt+/", ToggleStats)]);
            return v;
        }
        let selected = editor.selection.len();
        let grouped = editor.can_ungroup();
        let mut v = vec![Item("Cut", "Ctrl+X", Cut), Item("Copy", "Ctrl+C", Copy), Item("Paste", "Ctrl+V", Paste), Rule];
        if editor.selected_frame().is_some() {
            v.extend([Item("Select all elements in frame", "", SelectInFrame), Item("Remove all elements from frame", "", EmptyFrame), Rule]);
        } else if editor.can_wrap_in_frame() {
            v.extend([Item("Wrap selection in frame", "", WrapInFrame), Rule]);
        }
        v.extend([Item("Copy to clipboard as PNG", "Ctrl+Shift+C", CopyPng), Item("Copy to clipboard as SVG", "", CopySvg), Rule, Item("Copy styles", "Ctrl+Alt+C", CopyStyles), Item("Paste styles", "Ctrl+Alt+V", PasteStyles), Rule]);
        if selected > 1 {
            v.push(Item("Group selection", "Ctrl+G", Group));
        }
        if grouped {
            v.push(Item("Ungroup selection", "Ctrl+Shift+G", Ungroup));
        }
        if selected > 1 || grouped {
            v.push(Rule);
        }
        let texts = v.len();
        if editor.can_unbind_text() {
            v.push(Item("Unbind text", "", UnbindText));
        }
        if editor.can_bind_text() {
            v.push(Item("Bind text to the container", "", BindText));
        }
        if editor.can_auto_resize() {
            v.push(Item("Enable text auto-resizing", "", AutoResize));
        }
        if editor.croppable().is_some() {
            v.push(Item("Crop image", "Enter", Crop));
        }
        if editor.can_wrap_text() {
            v.push(Item("Wrap text in a container", "", WrapText));
        }
        if v.len() > texts {
            v.push(Rule);
        }
        v.extend([
            Item("Add to library", "", AddToLibrary),
            Rule,
            Item("Send backward", "Ctrl+[", SendBackward),
            Item("Bring forward", "Ctrl+]", BringForward),
            Item("Send to back", "Ctrl+Shift+[", SendToBack),
            Item("Bring to front", "Ctrl+Shift+]", BringToFront),
            Rule,
            Item("Flip horizontal", "Shift+H", FlipX),
            Item("Flip vertical", "Shift+V", FlipY),
            Rule,
        ]);
        if editor.link_target().is_some() {
            v.extend([Item("Link", "Ctrl+K", Link), Rule]);
        }
        let locked = editor.selection_locked();
        v.extend([
            Item("Duplicate", "Ctrl+D", Duplicate),
            Item(if locked { "Unlock" } else { "Lock" }, "Ctrl+Shift+L", Lock),
            Rule,
            Item("Delete", "Delete", Delete),
        ]);
        v
    }

    /// What the menu has for the selection itself, for the command palette,
    /// which lists the rest whatever is selected.
    pub fn element_actions(&self) -> Vec<(&'static str, &'static str, Action)> {
        use Action::*;
        let elsewhere = [Paste, CopyPng, CopySvg, SelectAll, UnlockAll, ToggleGrid, ToggleSnapping, ToggleZen, ToggleView, ToggleStats];
        let items = self.entries().into_iter().filter_map(|e| if let Entry::Item(label, keys, action) = e { Some((label, keys, action)) } else { None });
        items.filter(|(_, _, action)| !elsewhere.contains(action)).collect()
    }

    pub fn context_action(&mut self, action: Action) -> Task<Message> {
        self.context = None;
        let editor = &mut self.tabs[self.active].doc.editor;
        match action {
            Action::Cut => {
                if let Some(text) = editor.cut() {
                    return clipboard::write(text);
                }
            }
            Action::Copy => {
                if let Some(text) = editor.copy() {
                    return clipboard::write(text);
                }
            }
            Action::Paste => return crate::inserting::read_clipboard(),
            Action::CopyPng => {
                let selection = !editor.selection.is_empty();
                return self.copy_image_of(selection);
            }
            Action::CopySvg => {
                let selection = !editor.selection.is_empty();
                return self.copy_svg_of(selection);
            }
            Action::SelectInFrame => editor.select_in_frame(),
            Action::EmptyFrame => editor.empty_frame(),
            Action::WrapInFrame => editor.wrap_in_frame(),
            Action::AutoResize => editor.enable_auto_resize(),
            Action::Crop => {
                self.start_crop();
            }
            Action::CopyStyles => {
                editor.copy_styles();
            }
            Action::PasteStyles => editor.paste_styles(),
            Action::Group => editor.group(),
            Action::Ungroup => editor.ungroup(),
            Action::UnbindText => editor.unbind_text(),
            Action::BindText => editor.bind_text(),
            Action::WrapText => editor.wrap_text(),
            Action::AddToLibrary => return self.handle(Message::Library(library::Msg::AddSelection)),
            Action::SendBackward => editor.send_backward(),
            Action::BringForward => editor.bring_forward(),
            Action::SendToBack => editor.send_to_back(),
            Action::BringToFront => editor.bring_to_front(),
            Action::FlipX => editor.flip(Axis::X),
            Action::FlipY => editor.flip(Axis::Y),
            Action::Link => return self.edit_link(),
            Action::Duplicate => editor.duplicate(),
            Action::Lock => editor.toggle_lock(),
            Action::Delete => editor.delete_selected(),
            Action::SelectAll => editor.select_all(),
            Action::UnlockAll => editor.unlock_all(),
            Action::ToggleGrid => self.toggle_grid(),
            Action::ToggleStats => return self.stats_message(crate::stats::Msg::Toggle),
            Action::ToggleSnapping => self.toggle_snapping(),
            Action::ToggleZen => self.toggle_zen(),
            Action::ToggleView => self.toggle_view_mode(),
        }
        Task::none()
    }
}

pub fn view(app: &App) -> Option<Element<'_, Message>> {
    let at = app.context?;
    let look = app.look();
    let entries = app.entries();
    let mut list = column![].spacing(0).width(WIDTH);
    for e in &entries {
        let entry: Element<'_, Message> = match e {
            Entry::Item(label, keys, action) => button(
                row![small(*label), Space::new().width(Length::Fill), small(*keys).size(12).color(look.muted)].align_y(Alignment::Center),
            )
            .on_press(Message::Context(*action))
            .width(Length::Fill)
            .padding([5, 10])
            .style(chip(look, false))
            .into(),
            Entry::Rule => container(Space::new().height(1))
                .width(Length::Fill)
                .style(move |_| container::Style { background: Some(Background::Color(look.surface_alt)), ..container::Style::default() })
                .padding([0, 4])
                .into(),
        };
        list = list.push(entry);
    }
    let items = entries.iter().filter(|e| matches!(e, Entry::Item(..))).count() as f32;
    let height = items * ENTRY + 16.0;
    // Kept inside the drawing area.
    let x = at.x.min(app.size.width - WIDTH - 12.0).max(4.0);
    let y = at.y.min(app.size.height - height - 4.0).max(4.0);
    let menu = container(list).padding(6).style(island(look));
    Some(pin(opaque(menu)).x(x).y(y).into())
}

impl App {
    /// Ctrl+' and the menu: the grid of the drawing in view.
    pub fn toggle_grid(&mut self) {
        self.tab_mut().doc.editor.toggle_grid();
    }

    /// Alt+S and the menu: shapes snap to each other, or stop.
    pub fn toggle_snapping(&mut self) {
        self.snapping = !self.snapping;
        self.tab_mut().doc.editor.snap_lines.clear();
        self.status = Some(if self.snapping { "Snapping to objects" } else { "Not snapping to objects" }.into());
    }
}
