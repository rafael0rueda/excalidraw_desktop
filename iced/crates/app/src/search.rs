//! Ctrl+F: finding text in the drawing, in a panel down the right, as
//! Excalidraw's search. Every match is marked on the drawing; Enter and the
//! arrows go from one to the next, bringing it into view.

use crate::chrome::{self, small};
use crate::view::View;
use crate::{theme_editor, App, Message};
use editor::{geometry, Match};
use iced::widget::{button, column, container, operation, rich_text, row, scrollable, span, text, text_input, Space};
use iced::{Alignment, Border, Element, Length, Size, Task, Vector};

const FIELD: &str = "search";
const LIST: &str = "search-results";
/// `FONT_SIZE_LEGIBILITY_THRESHOLD`: smaller on screen, a match is zoomed to.
const LEGIBLE: f64 = 14.0;

#[derive(Debug, Clone)]
pub enum Msg {
    /// Ctrl+F: the panel opens, takes the typing again, or closes if it had it.
    Key,
    Open,
    Focused(bool),
    Close,
    Query(String),
    Next,
    Previous,
    Go(usize),
}

#[derive(Debug, Default)]
pub struct Search {
    pub query: String,
    pub matches: Vec<Match>,
    /// The match gone to.
    pub at: Option<usize>,
    /// The tab the matches are from.
    tab: String,
}

fn message(m: Msg) -> Message {
    Message::Search(m)
}

/// Where `m` is in the drawing: the middle of its first line, and its size.
fn place(e: &scene::Element, m: &Match) -> Option<([f64; 2], Size)> {
    let b = *m.boxes.first()?;
    Some((geometry::to_scene(e, geometry::center(b)), Size::new((b[2] - b[0]) as f32, (b[3] - b[1]) as f32)))
}

/// The view that shows a match of `size` (in the drawing) at `centre`, in
/// text `font` tall: as it is if the match can be seen and read in it.
fn showing(view: View, centre: [f64; 2], size: Size, font: f64, area: Size) -> View {
    let c = view.to_screen(centre);
    let (w, h) = (size.width * view.zoom / 2.0, size.height * view.zoom / 2.0);
    let seen = c.x - w >= 0.0 && c.x + w <= area.width && c.y - h >= 0.0 && c.y + h <= area.height;
    if seen && font * f64::from(view.zoom) >= LEGIBLE {
        return view;
    }
    let most = if font < LEGIBLE { (LEGIBLE / font * 10.0).round() / 10.0 } else { 1.0 };
    let fits = (area.width / size.width.max(1.0)).min(area.height / size.height.max(1.0));
    let zoom = (most as f32).min(fits).clamp(View::MIN_ZOOM, View::MAX_ZOOM);
    let middle = Vector::new(area.width / 2.0, area.height / 2.0);
    View { pan: middle - Vector::new(centre[0] as f32, centre[1] as f32) * zoom, zoom }
}

impl App {
    pub fn search_message(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Key if self.search.is_some() => return operation::is_focused(FIELD).map(|f| message(Msg::Focused(f))),
            Msg::Focused(true) | Msg::Close => {
                self.search = None;
                return Task::none();
            }
            Msg::Key | Msg::Open | Msg::Focused(false) => {
                if self.search.is_none() {
                    // One panel down the right at a time; an unsaved theme
                    // draft asks before it goes.
                    self.theme_edit(theme_editor::Edit::Close, false);
                    if self.panel.is_some() {
                        return Task::none();
                    }
                    self.library.open = false;
                    self.search = Some(Search::default());
                }
                self.tab_mut().doc.editor.finish_text();
                return Task::batch([operation::focus(FIELD), operation::select_all(FIELD)]);
            }
            Msg::Query(query) => {
                self.search = Some(Search { query, ..Search::default() });
                self.find_again();
                // The first one in view.
                let editor = &self.tab().doc.editor;
                let area = self.beside_search();
                let view = self.tab().view;
                let seen = |m: &Match| {
                    let Some((centre, _)) = editor.scene.by_id(&m.id).and_then(|e| place(e, m)) else { return false };
                    let p = view.to_screen(centre);
                    p.x >= 0.0 && p.y >= 0.0 && p.x <= area.width && p.y <= area.height
                };
                let first = self.search.as_ref().and_then(|s| s.matches.iter().position(seen));
                return first.map_or_else(Task::none, |i| self.go_to(i));
            }
            Msg::Next | Msg::Previous => {
                let Some(s) = &self.search else { return Task::none() };
                let n = s.matches.len();
                if n > 0 {
                    let i = match (s.at, m) {
                        (None, _) => 0,
                        (Some(i), Msg::Next) => (i + 1) % n,
                        (Some(i), _) => (i + n - 1) % n,
                    };
                    return self.go_to(i);
                }
            }
            Msg::Go(i) => return self.go_to(i),
        }
        Task::none()
    }

    /// What of the drawing the panel leaves in view.
    fn beside_search(&self) -> Size {
        Size::new((self.size.width - theme_editor::WIDTH).max(1.0), self.size.height)
    }

    /// Looks through the drawing in view again, after a change to it.
    pub fn find_again(&mut self) {
        let tab = &self.tabs[self.active];
        if let Some(s) = &mut self.search {
            s.matches = tab.doc.editor.find(&s.query);
            s.at = s.at.filter(|i| *i < s.matches.len() && s.tab == tab.id);
            s.tab.clone_from(&tab.id);
        }
    }

    /// Whether the matches are another tab's.
    pub fn search_is_elsewhere(&self) -> bool {
        self.search.as_ref().is_some_and(|s| s.tab != self.tab().id)
    }

    fn go_to(&mut self, i: usize) -> Task<Message> {
        let area = self.beside_search();
        let Some(s) = &mut self.search else { return Task::none() };
        let Some(m) = s.matches.get(i) else { return Task::none() };
        s.at = Some(i);
        let share = i as f32 / (s.matches.len() - 1).max(1) as f32;
        let tab = &self.tabs[self.active];
        let to = tab.doc.editor.scene.by_id(&m.id).and_then(|e| {
            let (centre, size) = place(e, m)?;
            Some(showing(tab.view, centre, size, e.text.as_ref()?.font_size, area))
        });
        if let Some(view) = to {
            self.set_view(view);
        }
        operation::snap_to(LIST, scrollable::RelativeOffset { x: 0.0, y: share })
    }
}

pub fn view<'a>(app: &'a App, s: &'a Search) -> Element<'a, Message> {
    let look = app.look();
    let field = text_input("Find on canvas…", &s.query)
        .id(FIELD)
        .on_input(|q| message(Msg::Query(q)))
        .on_submit(message(Msg::Next))
        .size(14)
        .padding([6, 8])
        .style(chrome::input(look));
    let n = s.matches.len();
    let results = if n == 1 { "result" } else { "results" };
    let count = match s.at {
        _ if s.query.trim().is_empty() => String::new(),
        _ if n == 0 => "No matches found…".into(),
        Some(i) => format!("{} / {n} {results}", i + 1),
        None => format!("{n} {results}"),
    };
    let go = |label: &'static str, m: Msg| button(small(label)).on_press_maybe((n > 0).then_some(message(m))).padding([4, 10]).style(chrome::chip(look, false));
    let counted = row![small(count).color(look.muted), Space::new().width(Length::Fill), go("↓", Msg::Next), go("↑", Msg::Previous)].align_y(Alignment::Center);
    let mut list = column![].spacing(4).width(Length::Fill);
    for (i, m) in s.matches.iter().enumerate() {
        let [before, found, after] = &m.preview;
        let line = rich_text![span(before.as_str()), span(found.as_str()).color(look.accent).underline(true), span(after.as_str())].on_link_click(iced::never).size(13);
        let line = crate::glyphs::label(m.preview.concat(), 13.0, line);
        list = list.push(button(line).on_press(message(Msg::Go(i))).width(Length::Fill).padding([8, 10]).style(chrome::chip(look, s.at == Some(i))));
    }
    let header = row![
        text("Find").size(16).color(look.text),
        Space::new().width(Length::Fill),
        button(small("×")).on_press(message(Msg::Close)).style(chrome::chip(look, false))
    ]
    .align_y(Alignment::Center);
    let card = column![header, field, counted, scrollable(list).id(LIST).spacing(2).height(Length::Fill)].spacing(12).padding([10, 16]);
    let look_of = move |t: &iced::Theme| container::Style { border: Border { radius: 0.0.into(), ..chrome::island(look)(t).border }, ..chrome::island(look)(t) };
    let card = container(card).width(theme_editor::WIDTH).height(Length::Fill).style(look_of);
    container(iced::widget::opaque(card)).align_right(Length::Fill).into()
}

/// Keys the field takes for itself that mean something here: Escape, which
/// only leaves the field.
pub fn keys() -> iced::Subscription<Message> {
    use iced::keyboard::{key::Named, Event, Key};
    iced::event::listen_with(|event, status, _| match (event, status) {
        (iced::Event::Keyboard(Event::KeyPressed { key: Key::Named(Named::Escape), .. }), iced::event::Status::Captured) => Some(message(Msg::Close)),
        _ => None,
    })
}

/// Up and Down go through the matches from the field, and otherwise do what
/// they always do.
pub fn arrow(event: iced::keyboard::Event, back: bool) -> Task<Message> {
    operation::is_focused(FIELD).map(move |focused| {
        if focused {
            message(if back { Msg::Previous } else { Msg::Next })
        } else {
            Message::KeyPast(event.clone())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Point;

    #[test]
    fn a_match_in_view_and_legible_stays_put() {
        let area = Size::new(800.0, 600.0);
        let view = View { pan: Vector::new(0.0, 0.0), zoom: 1.0 };
        let word = Size::new(60.0, 25.0);
        assert_eq!(showing(view, [100.0, 100.0], word, 20.0, area), view);
        // Off to the right: into the middle.
        let moved = showing(view, [2000.0, 100.0], word, 20.0, area);
        assert_eq!((moved.zoom, moved.to_screen([2000.0, 100.0])), (1.0, Point::new(400.0, 300.0)));
        // Too small to read: zoomed until it can be.
        assert_eq!(showing(view, [100.0, 100.0], word, 7.0, area).zoom, 2.0);
        assert_eq!(showing(View { zoom: 0.5, ..view }, [100.0, 100.0], word, 20.0, area).zoom, 1.0);
    }
}
