//! The stats panel (Alt+/), as Excalidraw 0.18.1's: the drawing's size, and
//! the numbers of the selection, typed or dragged by their labels. What the
//! numbers are and what setting one does is the editor's (`editor::Stats`).

use crate::chrome::{chip, input, island, small};
use crate::{App, Message};
use editor::{Row, Stat};
use iced::keyboard::{key::Named, Key};
use iced::widget::{button, column, container, mouse_area, opaque, operation, row, stack, text, text_input, Space};
use iced::{mouse, Alignment, Element, Length, Point, Task};

const WIDTH: f32 = 190.0;
/// Below the tool bar, which is as wide as a small window.
const TOP: f32 = 60.0;
/// The grid step changes by one every this many pixels.
const GRID_PX: f32 = 8.0;

/// A number that can be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    GridStep,
    Shape(Stat),
}

impl Field {
    fn id(self) -> &'static str {
        match self {
            Field::GridStep => "stats-grid-step",
            Field::Shape(Stat::X) => "stats-x",
            Field::Shape(Stat::Y) => "stats-y",
            Field::Shape(Stat::Width) => "stats-width",
            Field::Shape(Stat::Height) => "stats-height",
            Field::Shape(Stat::Angle) => "stats-angle",
            Field::Shape(Stat::FontSize) => "stats-font-size",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Field::GridStep => "Grid step",
            Field::Shape(Stat::X) => "X",
            Field::Shape(Stat::Y) => "Y",
            Field::Shape(Stat::Width) => "Width",
            Field::Shape(Stat::Height) => "Height",
            Field::Shape(Stat::Angle) => "Angle °",
            Field::Shape(Stat::FontSize) => "Font size",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    Toggle,
    /// The drawing's part, or with true the selection's: folded or not.
    Fold(bool),
    /// A field pressed that was not being typed in.
    Press(Field),
    Typed(String),
    Submit,
    /// Escape in a field.
    GiveUp,
    /// A label pressed, and the pointer until the button is let go.
    Grab(Field),
    Drag(Point),
    Drop,
}

struct Drag {
    field: Field,
    /// Where the pointer was first seen.
    from: Option<f32>,
    /// The grid step it started from.
    grid_step: f64,
}

#[derive(Default)]
pub struct Stats {
    folded: [bool; 2],
    /// The field being typed in, and what has been typed.
    field: Option<Field>,
    draft: Option<String>,
    drag: Option<Drag>,
    /// The drawing's shapes and size, and whose they are.
    extent: (usize, [f64; 2]),
    tab: String,
}

impl Stats {
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }
}

fn message(m: Msg) -> Message {
    Message::Stats(m)
}

/// A number as typed, with a decimal point or a comma.
fn parse(typed: &str) -> Option<f64> {
    typed.trim().replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite())
}

/// Takes the keyboard from every field.
fn unfocus() -> Task<Message> {
    operation::focus(iced::widget::Id::unique())
}

/// What goes on by itself, or only passes over: it ends neither typing nor
/// a drag.
fn passes(m: &Message) -> bool {
    use crate::view::Input;
    matches!(
        m,
        Message::Stats(_) | Message::Key(_) | Message::Autosave(_) | Message::Autosaved(..) | Message::Blink(_) | Message::WindowState(..) | Message::Resized(_) | Message::Tick(_) | Message::Shot(_) | Message::SystemDark(_) | Message::Input(Input::Move(..)) | Message::Library(crate::library::Msg::Pictures(_) | crate::library::Msg::Hover(..))
    )
}

impl App {
    /// Shown: not in zen or view mode, which are for looking.
    pub fn stats_shown(&self) -> bool {
        self.stats.is_some() && !self.zen && !self.view_mode
    }

    /// What can be set now, in order.
    fn stats_fields(&self) -> Vec<Field> {
        let editor = &self.tab().doc.editor;
        let Some(s) = self.stats.as_ref().filter(|_| self.stats_shown()) else { return Vec::new() };
        let grid = (!s.folded[0] && editor.grid_size().is_some()).then_some(Field::GridStep);
        let rows = editor.stats().filter(|_| !s.folded[1]).map(|s| s.rows).unwrap_or_default();
        grid.into_iter().chain(rows.into_iter().filter(|r| r.editable).map(|r| Field::Shape(r.stat))).collect()
    }

    fn stats_value(&self, field: Field) -> Option<f64> {
        let editor = &self.tab().doc.editor;
        match field {
            Field::GridStep => Some(editor.grid_step()),
            Field::Shape(stat) => editor.stats()?.rows.into_iter().find(|r| r.stat == stat)?.value,
        }
    }

    /// Before any message: doing something else takes what was typed, as
    /// leaving a field does.
    pub fn stats_before(&mut self, m: &Message) {
        if self.stats.is_some() && !passes(m) {
            self.stats_leave();
        }
    }

    /// Ends typing and dragging; both keep what they set.
    pub fn stats_leave(&mut self) {
        self.stats_take();
        if let Some(s) = &mut self.stats {
            s.field = None;
            if s.drag.take().is_some() {
                self.tab_mut().doc.editor.stat_end();
            }
        }
    }

    /// Sets the number typed, if it is one and another than it was.
    fn stats_take(&mut self) {
        let Some(s) = &mut self.stats else { return };
        let (Some(typed), Some(field)) = (s.draft.take(), s.field) else { return };
        let Some(value) = parse(&typed) else { return };
        if !self.stats_fields().contains(&field) || self.stats_value(field).is_some_and(|was| (was - value).abs() < 0.01) {
            return;
        }
        let editor = &mut self.tab_mut().doc.editor;
        match field {
            Field::GridStep => editor.set_grid_step(value),
            Field::Shape(stat) => editor.set_stat(stat, (value * 100.0).round() / 100.0),
        }
    }

    /// Goes to a field, all of it selected.
    fn stats_go(&mut self, field: Field) -> Task<Message> {
        self.stats_take();
        self.tab_mut().doc.editor.finish_text();
        if let Some(s) = &mut self.stats {
            s.field = Some(field);
        }
        Task::batch([operation::focus(field.id()), operation::select_all(field.id())])
    }

    pub fn stats_message(&mut self, m: Msg) -> Task<Message> {
        if let Msg::Toggle = m {
            self.stats_leave();
            self.stats = if self.stats.is_some() { None } else { Some(Stats::default()) };
            return Task::none();
        }
        let shift = self.shift;
        let grid_step = self.tab().doc.editor.grid_step();
        let editor = &mut self.tabs[self.active].doc.editor;
        let Some(s) = &mut self.stats else { return Task::none() };
        match m {
            Msg::Toggle => {}
            Msg::Fold(selection) => {
                self.stats_leave();
                if let Some(s) = &mut self.stats {
                    s.folded[usize::from(selection)] ^= true;
                }
            }
            Msg::Press(field) => return self.stats_go(field),
            Msg::Typed(typed) => s.draft = Some(typed),
            Msg::Submit => {
                self.stats_leave();
                return unfocus();
            }
            Msg::GiveUp => (s.draft, s.field) = (None, None),
            Msg::Grab(field) => {
                self.stats_leave();
                if let Field::Shape(stat) = field {
                    self.tab_mut().doc.editor.stat_start(stat);
                }
                if let Some(s) = &mut self.stats {
                    s.drag = Some(Drag { field, from: None, grid_step });
                }
                return unfocus();
            }
            Msg::Drag(p) => {
                let Some(d) = &mut s.drag else { return Task::none() };
                // The first is where it is, and nothing yet: a drag makes
                // the numbers whole.
                let Some(from) = d.from else {
                    d.from = Some(p.x);
                    return Task::none();
                };
                let change = p.x - from;
                match d.field {
                    Field::Shape(_) => editor.stat_drag(f64::from(change), shift),
                    Field::GridStep => {
                        let steps = f64::from((change / GRID_PX).trunc());
                        editor.set_grid_step(if shift { ((d.grid_step + steps) / 5.0).round() * 5.0 } else { d.grid_step + steps });
                    }
                }
            }
            Msg::Drop => self.stats_leave(),
        }
        Task::none()
    }

    /// The keys that are the panel's while it is typed in or dragged; none
    /// if this is not one.
    pub fn stats_key(&mut self, key: &Key, back: bool, ctrl: bool) -> Option<Task<Message>> {
        let s = self.stats.as_mut()?;
        if s.drag.is_some() {
            if *key == Key::Named(Named::Escape) {
                s.drag = None;
                self.tab_mut().doc.editor.cancel_gesture();
            }
            return Some(Task::none());
        }
        let field = s.field?;
        match key {
            Key::Named(Named::Tab) if !ctrl => {
                let fields = self.stats_fields();
                let n = fields.len();
                let i = fields.iter().position(|f| *f == field)?;
                Some(self.stats_go(fields[if back { i + n - 1 } else { i + 1 } % n]))
            }
            // Not to the shapes, which they would move.
            Key::Named(Named::ArrowUp | Named::ArrowDown) => Some(Task::none()),
            _ => None,
        }
    }

    /// After every message, `changed` if the drawing did.
    pub fn refresh_stats(&mut self, changed: bool) {
        let tab = &self.tabs[self.active];
        if let Some(s) = self.stats.as_mut().filter(|s| changed || s.tab != tab.id) {
            s.extent = tab.doc.editor.extent();
            s.tab.clone_from(&tab.id);
        }
    }
}

/// Escape in a field, which keeps the key to itself.
pub fn keys() -> iced::Subscription<Message> {
    use iced::keyboard::Event;
    iced::event::listen_with(|event, status, _| match (event, status) {
        (iced::Event::Keyboard(Event::KeyPressed { key: Key::Named(Named::Escape), .. }), iced::event::Status::Captured) => Some(message(Msg::GiveUp)),
        _ => None,
    })
}

/// The pointer wherever it goes while a label is held.
pub fn pointer() -> iced::Subscription<Message> {
    iced::event::listen_with(|event, _, _| match event {
        iced::Event::Mouse(mouse::Event::CursorMoved { position }) => Some(message(Msg::Drag(position))),
        iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left) | mouse::Event::CursorLeft) | iced::Event::Window(iced::window::Event::Unfocused) => Some(message(Msg::Drop)),
        _ => None,
    })
}

pub fn view(app: &App) -> Option<Element<'_, Message>> {
    let s = app.stats.as_ref().filter(|_| app.stats_shown())?;
    let look = app.look();
    let editor = &app.tab().doc.editor;
    let plain = |label: &'static str, value: String| -> Element<'_, Message> { row![small(label).color(look.muted).width(Length::Fill), small(value)].padding([2, 0]).into() };
    let set = |field: Field, value: Option<f64>| -> Element<'_, Message> {
        let shown = value.map_or("Mixed".to_owned(), |v| v.to_string());
        let typing = s.field == Some(field);
        let typed = s.draft.as_ref().filter(|_| typing);
        let bad = typed.is_some_and(|t| !t.trim().is_empty() && parse(t).is_none());
        let line = text_input("", typed.unwrap_or(&shown)).id(field.id()).on_input(|t| message(Msg::Typed(t))).on_submit(message(Msg::Submit)).size(13).padding([3, 6]);
        let line = line.style(move |theme, status| {
            let mut style = input(look)(theme, status);
            if bad {
                style.border.color = look.danger;
            }
            style
        });
        // A field not yet typed in is pressed through this, to select all of it.
        let mut line = stack![line];
        if !typing {
            line = line.push(mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(message(Msg::Press(field))).interaction(mouse::Interaction::Text));
        }
        let label = container(small(field.label()).color(look.muted)).width(Length::Fill).padding([3, 0]);
        let label = mouse_area(label).on_press(message(Msg::Grab(field))).interaction(mouse::Interaction::ResizingHorizontally);
        row![label, container(line).width(84)].align_y(Alignment::Center).into()
    };
    let heading = |label: &'static str, selection: bool| {
        let folded = s.folded[usize::from(selection)];
        button(row![text(label).size(13).color(look.accent), Space::new().width(Length::Fill), small(if folded { "+" } else { "−" }).color(look.muted)])
            .on_press(message(Msg::Fold(selection)))
            .width(Length::Fill)
            .padding([3, 4])
            .style(chip(look, false))
    };
    let close = button(small("×")).on_press(message(Msg::Toggle)).padding([1, 7]).style(chip(look, false));
    let mut col = column![row![text("Properties").size(14), Space::new().width(Length::Fill), close].align_y(Alignment::Center), heading("Drawing", false)].spacing(4);
    if !s.folded[0] {
        let (shapes, [w, h]) = s.extent;
        col = col.push(column![plain("Shapes", shapes.to_string()), plain("Width", w.to_string()), plain("Height", h.to_string())].padding([0, 4]));
        if editor.grid_size().is_some() {
            col = col.push(container(set(Field::GridStep, Some(editor.grid_step()))).padding([0, 4]));
        }
    }
    if let Some(sel) = editor.stats() {
        col = col.push(heading(sel.kind.unwrap_or("Selection"), true));
        if !s.folded[1] {
            let mut rows = column![].spacing(4).padding([0, 4]);
            if sel.shapes > 1 {
                rows = rows.push(plain("Shapes", sel.shapes.to_string()));
            }
            if let Some([w, h]) = sel.uncropped {
                rows = rows.push(plain("Uncropped", format!("{w} × {h}")));
            }
            for Row { stat, value, editable } in sel.rows {
                let field = Field::Shape(stat);
                rows = rows.push(if editable { set(field, value) } else { plain(field.label(), value.map_or("Mixed".into(), |v| v.to_string())) });
            }
            col = col.push(rows);
        }
    }
    let panel = opaque(container(col).padding(10).width(WIDTH).style(island(look)));
    Some(container(panel).align_right(Length::Fill).padding(iced::Padding { top: TOP, right: 12.0, ..iced::Padding::ZERO }).into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn numbers_are_read_as_they_are_typed() {
        assert_eq!(super::parse(" 12.5 "), Some(12.5));
        assert_eq!(super::parse("-12,5"), Some(-12.5));
        for not in ["", "Mixed", "1.2.3", "inf", "NaN", "12px"] {
            assert_eq!(super::parse(not), None, "{not}");
        }
    }
}
