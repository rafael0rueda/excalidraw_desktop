//! The command palette (Ctrl+/ or Ctrl+Shift+P), as Excalidraw 0.18.1's
//! `CommandPalette`: everything the app can do just now, found by typing
//! some of its name. The one used last comes first.

use crate::chrome::{chip, input, island, small};
use crate::context_menu::Action;
use crate::exporting::{Choice, Kind};
use crate::properties::{self, Popup};
use crate::theme::Look;
use crate::zoom::Zoom;
use crate::{chrome, library, search, theme_editor, toolbar, App, Message, Prompt};
use editor::{Align, Axis, Tool};
use iced::widget::{button, column, container, mouse_area, opaque, operation, row, scrollable, text_input, Space};
use iced::{Alignment, Color, Element, Length, Task};

const FIELD: &str = "palette";
const LIST: &str = "palette-list";
const WIDTH: f32 = 560.0;
/// The list's height at most, and those of what is in it: known, to keep
/// the chosen command in view.
const HEIGHT: f32 = 420.0;
const ROW: f32 = 30.0;
const HEADING: f32 = 30.0;

const APP: &str = "App";
const EXPORT: &str = "Export";
const EDITOR: &str = "Editor";
const TOOLS: &str = "Tools";
const ELEMENTS: &str = "Elements";
const RECENT: &str = "Recently used";

#[derive(Debug, Clone)]
pub enum Msg {
    /// The shortcut: opens it, or closes it.
    Toggle,
    Close,
    Query(String),
    /// Down the list, or up.
    Step(bool),
    /// The pointer moved over a line.
    Point(usize),
    Run(usize),
    /// Enter: the chosen one.
    Enter,
    Scrolled(f32),
}

fn message(m: Msg) -> Message {
    Message::Palette(m)
}

/// What a command does.
#[derive(Debug, Clone)]
enum Does {
    Send(Message),
    Popup(Popup),
    Pick(Popup),
    FontSize(bool),
}

#[derive(Debug, Clone)]
struct Command {
    group: &'static str,
    label: String,
    keys: &'static str,
    /// Other words it is found by.
    words: &'static str,
    /// Something that is on, ticked.
    on: bool,
    does: Does,
}

#[derive(Debug, Default)]
pub struct Palette {
    query: String,
    /// What can be done, as it was when the palette opened.
    all: Vec<Command>,
    /// The lines shown: a heading's group, and an index into `all`.
    shown: Vec<(&'static str, usize)>,
    at: usize,
    last: Option<usize>,
    /// How far the list is scrolled.
    top: f32,
}

/// How well `typed` fits `text`, both in lower case; none if its letters are
/// not all there in order. The `fuzzy` package's score, where each letter in
/// a row counts for more than all before it, or that of the whole found in
/// one piece: `fuzzy` takes the first letter it sees, and so can miss that.
fn score(typed: &str, text: &str) -> Option<f64> {
    let (mut total, mut run) = (0.0, 0.0);
    let mut left = typed.chars().peekable();
    for c in text.chars() {
        if left.next_if_eq(&c).is_some() {
            run = 2.0 * run + 1.0;
        } else {
            run = 0.0;
        }
        total += run;
    }
    if left.peek().is_some() {
        return None;
    }
    let whole = if text.contains(typed) { (0..typed.chars().count()).fold((0.0, 0.0), |(t, r), _| (t + 2.0 * r + 1.0, 2.0 * r + 1.0)).0 } else { 0.0 };
    // Of two as good, one whose word starts so.
    let starts = if text.split(' ').any(|w| w.starts_with(typed)) { 0.5 } else { 0.0 };
    Some(f64::max(total, whole) + starts)
}

impl Command {
    fn score(&self, typed: &str) -> Option<f64> {
        let label = self.label.to_lowercase();
        // As typed, and as `fuzzy` is given it: without spaces and dashes.
        let bare: String = typed.chars().filter(|c| !"<>_| -".contains(*c)).collect();
        let text = format!("{label} {}", self.words);
        [score(typed, &text), score(&bare, &text)].into_iter().flatten().reduce(f64::max)
    }
}

impl Palette {
    fn new(all: Vec<Command>, last: Option<&str>) -> Self {
        let last = all.iter().position(|c| Some(c.label.as_str()) == last);
        let mut p = Self { all, last, ..Self::default() };
        p.find();
        p
    }

    /// The commands for what is typed, the best first, each under its group;
    /// the groups in the order of their best.
    fn find(&mut self) {
        let typed = self.query.trim().to_lowercase();
        let mut found: Vec<(f64, usize)> = if typed.is_empty() {
            (0..self.all.len()).filter(|i| Some(*i) != self.last).map(|i| (0.0, i)).collect()
        } else {
            self.all.iter().enumerate().filter_map(|(i, c)| Some((c.score(&typed)?, i))).collect()
        };
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut groups: Vec<&str> = Vec::new();
        for (_, i) in &found {
            if !groups.contains(&self.all[*i].group) {
                groups.push(self.all[*i].group);
            }
        }
        self.shown = self.last.filter(|_| typed.is_empty()).map(|i| (RECENT, i)).into_iter().collect();
        for g in groups {
            self.shown.extend(found.iter().filter(|(_, i)| self.all[*i].group == g).map(|(_, i)| (g, *i)));
        }
        (self.at, self.top) = (0, 0.0);
    }

    /// Whether line `i` has its group's name over it.
    fn heads(&self, i: usize) -> bool {
        i == 0 || self.shown[i - 1].0 != self.shown[i].0
    }

    /// Scrolls the least that shows the chosen line, and its heading.
    fn follow(&mut self) -> Task<Message> {
        let above: f32 = (0..self.at).map(|i| ROW + if self.heads(i) { HEADING } else { 0.0 }).sum();
        let own = ROW + if self.heads(self.at) { HEADING } else { 0.0 };
        let to = self.top.min(above).max(above + own - HEIGHT);
        if (to - self.top).abs() < 0.5 {
            return Task::none();
        }
        self.top = to;
        operation::scroll_to(LIST, scrollable::AbsoluteOffset { x: 0.0, y: to })
    }
}

impl App {
    pub fn palette_message(&mut self, m: Msg) -> Task<Message> {
        let Some(Prompt::Palette(p)) = &mut self.prompt else {
            // Never in place of a question.
            return if matches!(m, Msg::Toggle) && self.prompt.is_none() { self.open_palette() } else { Task::none() };
        };
        match m {
            Msg::Toggle | Msg::Close => self.prompt = None,
            Msg::Query(q) => {
                p.query = q;
                p.find();
                return operation::scroll_to(LIST, scrollable::AbsoluteOffset { x: 0.0, y: 0.0 });
            }
            Msg::Step(down) if !p.shown.is_empty() => {
                let n = p.shown.len();
                p.at = (p.at + if down { 1 } else { n - 1 }) % n;
                return p.follow();
            }
            Msg::Step(_) => {}
            Msg::Point(i) => p.at = i,
            Msg::Scrolled(y) => p.top = y,
            Msg::Enter => {
                let i = p.at;
                return self.run_command(i);
            }
            Msg::Run(i) => return self.run_command(i),
        }
        Task::none()
    }

    fn open_palette(&mut self) -> Task<Message> {
        (self.menu, self.popup, self.context) = (None, None, None);
        let editor = &mut self.tab_mut().doc.editor;
        editor.finish_text();
        editor.finish_open();
        self.prompt = Some(Prompt::Palette(Palette::new(self.commands(), self.last_command.as_deref())));
        operation::focus(FIELD)
    }

    fn run_command(&mut self, i: usize) -> Task<Message> {
        let Some(Prompt::Palette(p)) = &self.prompt else { return Task::none() };
        let Some(c) = p.shown.get(i).map(|(_, i)| p.all[*i].clone()) else { return Task::none() };
        self.prompt = None;
        self.last_command = Some(c.label);
        match c.does {
            Does::Send(m) => return self.handle(m),
            Does::Popup(p) => self.open_popup(p),
            Does::Pick(p) => return self.pick_colour_after_redraw(p),
            Does::FontSize(larger) => self.tab_mut().doc.editor.step_font_size(larger),
        }
        Task::none()
    }

    /// Everything that can be done now. Of two found as well, the one listed
    /// first is offered first, so the eyedroppers come after changing a colour.
    fn commands(&self) -> Vec<Command> {
        let mut all = self.listed();
        if !self.view_mode {
            // As their keys: with nothing selected, for what is drawn next.
            for (label, keys, which) in [("Eyedropper: pick the stroke colour", "Shift+S", Popup::Stroke), ("Eyedropper: pick the background colour", "I", Popup::Background)] {
                all.push(Command { group: ELEMENTS, label: label.into(), keys, words: "color fill window", on: false, does: Does::Pick(which) });
            }
        }
        all
    }

    /// All but the eyedroppers, in Excalidraw's order of groups.
    fn listed(&self) -> Vec<Command> {
        let editor = &self.tab().doc.editor;
        let editing = !self.view_mode;
        let selected = !editor.selection.is_empty();
        let mut all = Vec::new();
        // Whether it can be done, then what it is.
        let mut add = |can: bool, group, label: &str, keys, words, on, does| {
            if can {
                all.push(Command { group, label: label.to_owned(), keys, words, on, does });
            }
        };
        let send = Does::Send;
        let act = |a: Action| Does::Send(Message::Context(a));

        add(true, APP, "New tab", "Ctrl+N", "drawing file", false, send(Message::NewTab));
        add(true, APP, "Open…", "Ctrl+O", "drawing file load", false, send(Message::Open));
        add(true, APP, "Save", "Ctrl+S", "drawing file", false, send(Message::Save));
        add(true, APP, "Save as…", "Ctrl+Shift+S", "drawing file", false, send(Message::SaveAs));
        add(true, APP, "Close tab", "Ctrl+W", "drawing file", false, send(Message::CloseTab(self.tab().id.clone())));
        add(editing && !self.zen, APP, "Library", "", "shapes items panel", self.library.open, send(Message::Library(library::Msg::Toggle)));
        add(true, APP, "Find…", "Ctrl+F", "search text", false, send(Message::Search(search::Msg::Open)));
        add(true, APP, "Keyboard shortcuts", "?", "help keys", false, send(Message::Shortcuts));
        add(true, APP, "Customise themes…", "Ctrl+,", "colors colours editor", false, send(Message::Theme(theme_editor::Edit::Open)));
        add(true, APP, "Reload user themes", "", "", false, send(Message::ReloadThemes));
        let chosen = &self.themes.settings.theme;
        let system = crate::theme::SYSTEM;
        add(true, APP, "Theme: follow the system", "", "dark light", chosen == system, send(Message::SelectTheme(system.into())));
        for t in self.themes.all() {
            add(true, APP, &format!("Theme: {}", t.name), "", "", *chosen == t.id, send(Message::SelectTheme(t.id.clone())));
        }
        for r in &self.recent {
            add(true, APP, &format!("Open recent: {}", r.name), "", "", false, send(Message::OpenPath(r.path.clone().into())));
        }
        add(true, APP, "Quit", "Ctrl+Q", "exit close", false, send(Message::Quit));

        let p = &self.export_prefs;
        add(true, EXPORT, "Export PNG…", "Ctrl+Shift+E", "image picture", false, send(Message::Export(Kind::Png)));
        add(selected, EXPORT, "Export selection as PNG…", "", "image picture", false, send(Message::Export(Kind::PngSelection)));
        add(true, EXPORT, "Export SVG…", "", "image picture", false, send(Message::Export(Kind::Svg)));
        add(true, EXPORT, "Copy to clipboard as PNG", "Ctrl+Shift+C", "image picture", false, act(Action::CopyPng));
        add(true, EXPORT, "Copy to clipboard as SVG", "", "image picture", false, act(Action::CopySvg));
        add(true, EXPORT, "Transparent background in exports", "", "image png svg", p.transparent, send(Message::ExportChoice(Choice::Transparent)));
        add(true, EXPORT, "Embed drawing in exported files", "", "image png svg scene", p.embed_scene, send(Message::ExportChoice(Choice::Embed)));

        add(editing && editor.can_undo(), EDITOR, "Undo", "Ctrl+Z", "", false, send(Message::Undo));
        add(editing && editor.can_redo(), EDITOR, "Redo", "Ctrl+Shift+Z", "", false, send(Message::Redo));
        add(true, EDITOR, "Zoom in", "Ctrl++", "larger", false, send(Message::Zoom(Zoom::In)));
        add(true, EDITOR, "Zoom out", "Ctrl+−", "smaller", false, send(Message::Zoom(Zoom::Out)));
        add(true, EDITOR, "Zoom to 100%", "Ctrl+0", "reset", false, send(Message::Zoom(Zoom::Reset)));
        add(true, EDITOR, "Zoom to the whole drawing", "Shift+1", "fit all", false, send(Message::Zoom(Zoom::Fit)));
        add(true, EDITOR, "Zen mode", "Alt+Z", "", self.zen, act(Action::ToggleZen));
        add(true, EDITOR, "View mode", "Alt+R", "read only presentation", self.view_mode, act(Action::ToggleView));
        add(true, EDITOR, "Grid", "Ctrl+'", "show hide snap", editor.grid_size().is_some(), act(Action::ToggleGrid));
        add(editing && !self.zen, EDITOR, "Drawing and shape properties", "Alt+/", "stats size width height position angle", self.stats.is_some(), act(Action::ToggleStats));
        add(editing, EDITOR, "Snap to objects", "Alt+S", "", self.snapping, act(Action::ToggleSnapping));
        add(editing, EDITOR, "Paste", "Ctrl+V", "clipboard", false, act(Action::Paste));
        add(editing, EDITOR, "Select all", "Ctrl+A", "", false, act(Action::SelectAll));
        add(editing && editor.any_locked(), EDITOR, "Unlock all", "", "", false, act(Action::UnlockAll));
        add(editing, EDITOR, "Reset the canvas", "Ctrl+Delete", "clear destroy", false, send(Message::ClearCanvas));

        for (tool, _, name, letter, _) in toolbar::TOOLS {
            add(editing, TOOLS, name, letter, "toolbar", editor.tool == tool, send(Message::Tool(tool)));
        }
        add(editing, TOOLS, "Insert image", "9", "toolbar picture", false, send(Message::InsertImage));
        add(editing, TOOLS, "Frame", "F", "toolbar", editor.tool == Tool::Frame, send(Message::Tool(Tool::Frame)));
        add(editing, TOOLS, "Eraser", "E", "toolbar", editor.tool == Tool::Eraser, send(Message::Tool(Tool::Eraser)));
        // Out and away again: view mode has no tool bar.
        let laser = editor.tool == Tool::Laser;
        add(true, TOOLS, "Laser pointer", "K", "toolbar presentation", laser, send(Message::Tool(if laser { Tool::Selection } else { Tool::Laser })));
        add(editing, TOOLS, "Keep the tool after drawing", "Q", "toolbar lock", editor.tool_locked, send(Message::ToggleLock));

        if !selected {
            return all;
        }
        for (label, keys, action) in self.element_actions() {
            add(true, ELEMENTS, label, keys, "", false, act(action));
        }
        add(true, ELEMENTS, "Zoom to the selection", "Shift+2", "fit", false, send(Message::Zoom(Zoom::Selection)));
        let several = editing && editor.can_align();
        for (label, keys, to) in [
            ("Align left", "Ctrl+Shift+←", Align::Left),
            ("Align right", "Ctrl+Shift+→", Align::Right),
            ("Align top", "Ctrl+Shift+↑", Align::Top),
            ("Align bottom", "Ctrl+Shift+↓", Align::Bottom),
            ("Centre horizontally", "", Align::CenterX),
            ("Centre vertically", "", Align::CenterY),
        ] {
            add(several, ELEMENTS, label, keys, "align center middle", false, send(Message::Props(properties::Msg::Align(to))));
        }
        add(several, ELEMENTS, "Distribute horizontally", "Alt+H", "space", false, send(Message::Props(properties::Msg::Distribute(Axis::X))));
        add(several, ELEMENTS, "Distribute vertically", "Alt+V", "space", false, send(Message::Props(properties::Msg::Distribute(Axis::Y))));
        let Some(panel) = editor.panel().filter(|_| editing) else { return all };
        let (stroke, background, font) = (panel.stroke_color.is_some(), panel.background_color.is_some(), panel.font_family.is_some());
        // The popups are the side panel's, which zen mode hides.
        add(stroke && !self.zen, ELEMENTS, "Change the stroke colour", "S", "color outline", false, Does::Popup(Popup::Stroke));
        add(background && !self.zen, ELEMENTS, "Change the background colour", "G", "color fill", false, Does::Popup(Popup::Background));
        add(font && !self.zen, ELEMENTS, "Change the font", "Shift+F", "text family", false, Does::Popup(Popup::Fonts));
        add(font, ELEMENTS, "Larger text", "Ctrl+Shift+>", "font size increase", false, Does::FontSize(true));
        add(font, ELEMENTS, "Smaller text", "Ctrl+Shift+<", "font size decrease", false, Does::FontSize(false));
        all
    }
}

pub fn view<'a>(look: Look, p: &Palette) -> Element<'a, Message> {
    let field = text_input("Search menus, commands, and discover hidden gems", &p.query)
        .id(FIELD)
        .on_input(|q| message(Msg::Query(q)))
        .on_submit(message(Msg::Enter))
        .size(14)
        .padding([8, 10])
        .style(input(look));
    let mut list = column![].width(Length::Fill);
    for (i, (group, c)) in p.shown.iter().enumerate() {
        if p.heads(i) {
            list = list.push(container(small(*group).size(12).color(look.accent)).height(HEADING).align_y(iced::alignment::Vertical::Bottom).padding([4, 10]));
        }
        let c = &p.all[*c];
        let line = row![crate::glyphs::label(c.label.clone(), 13.0, small(c.label.clone()).wrapping(iced::widget::text::Wrapping::None)), Space::new().width(Length::Fill), small(if c.on { "✓" } else { "" }), small(c.keys).size(12).color(look.muted)];
        let line = button(container(line.spacing(10).align_y(Alignment::Center)).center_y(Length::Fill))
            .on_press(message(Msg::Run(i)))
            .width(Length::Fill)
            .height(ROW)
            .padding([0, 10])
            .clip(true)
            .style(chip(look, i == p.at));
        // Moved over, not merely under the pointer: the list scrolls there.
        list = list.push(mouse_area(line).on_move(move |_| message(Msg::Point(i))));
    }
    if p.shown.is_empty() {
        list = list.push(container(small("No matching commands…").color(look.muted)).center_x(Length::Fill).padding(24));
    }
    // Beside the scroll bar, not under it.
    let list = list.padding(iced::Padding { right: 14.0, ..iced::Padding::ZERO });
    let list = container(scrollable(list).id(LIST).on_scroll(|v| message(Msg::Scrolled(v.absolute_offset().y)))).max_height(HEIGHT);
    let hint = small("↑↓ Select     Enter Confirm     Esc Close").size(11).color(look.muted);
    let card = container(column![field, list, hint].spacing(10).width(WIDTH)).padding(14).style(island(look));
    // From the same place down, however long the list is.
    let behind = container(opaque(card))
        .center_x(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding { top: chrome::TAB_BAR + 40.0, right: 16.0, bottom: 16.0, left: 16.0 })
        .style(move |_| container::Style { background: Some(Color { a: 0.6, ..look.canvas }.into()), ..container::Style::default() });
    mouse_area(behind).on_press(message(Msg::Close)).into()
}

/// Escape, which the field takes for itself.
pub fn keys() -> iced::Subscription<Message> {
    use iced::keyboard::{key::Named, Event, Key};
    iced::event::listen_with(|event, status, _| match (event, status) {
        (iced::Event::Keyboard(Event::KeyPressed { key: Key::Named(Named::Escape), .. }), iced::event::Status::Captured) => Some(message(Msg::Close)),
        _ => None,
    })
}

#[cfg(test)]
impl Palette {
    /// The labels in the list, in order, and the chosen one.
    pub fn labels(&self) -> (Vec<&str>, &str) {
        let labels: Vec<&str> = self.shown.iter().map(|(_, i)| self.all[*i].label.as_str()).collect();
        let at = labels.get(self.at).copied().unwrap_or("");
        (labels, at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(label: &str, words: &'static str) -> Command {
        Command { group: APP, label: label.into(), keys: "", words, on: false, does: Does::FontSize(true) }
    }

    #[test]
    fn commands_are_found_by_some_of_their_letters() {
        let best = |typed: &str, labels: &[&str]| {
            let mut p = Palette::new(labels.iter().map(|l| command(l, "")).collect(), None);
            p.query = typed.into();
            p.find();
            p.labels().1.to_owned()
        };
        assert_eq!(best("grid", &["Bring forward", "Going to the grid", "Group"]), "Going to the grid");
        assert_eq!(best("bf", &["Undo", "Bring forward"]), "Bring forward");
        assert_eq!(best("bring front", &["Bring forward", "Bring to front"]), "Bring to front");
        assert_eq!(best("GROUP", &["Ungroup selection", "Group selection"]), "Group selection");
        assert_eq!(best("xyz", &["Undo"]), "");
        assert!(command("Eraser", "toolbar").score("tool").is_some());
    }
}
