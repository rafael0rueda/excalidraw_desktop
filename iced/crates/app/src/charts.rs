//! Cells pasted from a spreadsheet: the dialog asking which chart to make of
//! them, with a picture of each (Excalidraw's `PasteChartDialog`).

use crate::chrome::{island, secondary, small};
use crate::exporting::off_thread;
use crate::theme::Look;
use crate::{Answer, App, Message, Prompt};
use editor::{Chart, Spreadsheet};
use iced::widget::image::Handle;
use iced::widget::{button, column, container, image, row, text, Space};
use iced::{Border, Color, Element, Length, Task};
use serde_json::{json, Value};

/// A picture's place in the dialog.
const WIDTH: f32 = 212.0;
const HEIGHT: f32 = 148.0;

/// A picture as drawn: its width, height and RGBA.
type Drawn = (u32, u32, Vec<u8>);

#[derive(Clone, Debug)]
pub enum Msg {
    /// The arrow keys: the other of the two.
    Other,
    Enter,
    Pick(Chart),
    /// Not a chart: the text the cells are.
    Text,
    /// Both charts drawn on another thread, for the dialog with this id.
    Pictures(i64, Vec<Drawn>),
}

pub struct Choice {
    id: i64,
    text: String,
    kind: Chart,
    /// The bar chart, then the line chart.
    charts: [Vec<Value>; 2],
    pictures: Vec<Handle>,
}

#[cfg(test)]
impl Choice {
    pub fn kind(&self) -> Chart {
        self.kind
    }

    pub fn drawn(&self) -> bool {
        !self.pictures.is_empty()
    }
}

impl App {
    /// Asks which chart to make of `text`, which reads as `sheet`.
    pub fn offer_charts(&mut self, text: String, sheet: &Spreadsheet) -> Task<Message> {
        let theme = self.active_theme();
        let editor = &self.tab().doc.editor;
        // The canvas is the theme's, so Excalidraw's black may not show.
        let charts = [Chart::Bar, Chart::Line].map(|kind| editor.chart(kind, sheet, &theme.colors.stroke, theme.dark));
        let id = scene::edit::random_integer();
        let scenes: Vec<_> = charts.iter().filter_map(|c| scene::Scene::parse(&json!({ "type": "excalidraw", "elements": c }).to_string()).ok()).collect();
        self.prompt = Some(Prompt::Chart(Choice { id, text, kind: self.chart, charts, pictures: Vec::new() }));
        let canvas = theme.colors.canvas;
        Task::perform(
            off_thread(move || {
                // Twice the pixels, for a high-density screen; more would be
                // shrunk into jagged lines.
                let side = f64::from(HEIGHT - 20.0) * 2.0;
                scenes
                    .iter()
                    .filter_map(|scene| export::Export { scene, only: None, canvas: &canvas, transparent: true, font: &crate::paint::export_font, spare: &crate::glyphs::spare }.thumbnail(side, 2.0).ok())
                    .collect()
            }),
            move |drawn| Message::Chart(Msg::Pictures(id, drawn.unwrap_or_default())),
        )
    }

    pub fn chart_message(&mut self, m: Msg) {
        let Some(Prompt::Chart(c)) = &mut self.prompt else { return };
        let kind = match m {
            Msg::Pictures(id, drawn) => {
                // One missing would put the other in its place.
                if id == c.id && drawn.len() == c.charts.len() {
                    c.pictures = drawn.into_iter().map(|(w, h, rgba)| Handle::from_rgba(w, h, rgba)).collect();
                }
                return;
            }
            Msg::Other => {
                c.kind = if c.kind == Chart::Bar { Chart::Line } else { Chart::Bar };
                return;
            }
            Msg::Text => {
                let text = std::mem::take(&mut c.text);
                self.prompt = None;
                self.paste_as_text(&text, false);
                return;
            }
            Msg::Enter => c.kind,
            Msg::Pick(kind) => kind,
        };
        let elements = std::mem::take(&mut c.charts[kind as usize]);
        self.prompt = None;
        self.chart = kind;
        // In the middle of the view, as Excalidraw: the pointer was last
        // over the dialog.
        let at = self.view_centre(self.active);
        self.tab_mut().doc.editor.insert_chart(&elements, at);
    }
}

pub fn view<'a>(look: Look, c: &Choice) -> Element<'a, Message> {
    let choice = |kind: Chart, name: &'static str| {
        let face: Element<'a, Message> = match c.pictures.get(kind as usize) {
            Some(picture) => image(picture.clone()).width(WIDTH - 20.0).height(HEIGHT - 20.0).content_fit(iced::ContentFit::Contain).into(),
            None => small("…").color(look.muted).into(),
        };
        let chosen = c.kind == kind;
        let picture = button(container(face).center(Length::Fill)).on_press(Message::Chart(Msg::Pick(kind))).padding(0).width(WIDTH).height(HEIGHT).style(move |_, status| {
            let lit = chosen || matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(look.canvas.into()),
                border: Border { color: if lit { look.accent } else { look.surface_alt }, width: if chosen { 2.0 } else { 1.0 }, radius: 6.0.into() },
                text_color: look.text,
                ..button::Style::default()
            }
        });
        column![picture, small(name).color(if chosen { look.text } else { look.muted })].spacing(6).align_x(iced::Alignment::Center)
    };
    let buttons = row![
        small("←→ Select     Enter Confirm     Esc Close").size(11).color(look.muted),
        Space::new().width(Length::Fill),
        button(small("Paste as text")).on_press(Message::Chart(Msg::Text)).padding([6, 12]).style(secondary(look)),
        button(small("Cancel")).on_press(Message::Answer(Answer::Cancel)).padding([6, 12]).style(secondary(look)),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center);
    let charts = row![choice(Chart::Bar, "Bar chart"), choice(Chart::Line, "Line chart")].spacing(16);
    let card = container(column![text("Paste charts").size(15), charts, buttons].spacing(14).width(WIDTH * 2.0 + 16.0)).padding(20).style(island(look));
    container(card)
        .center(Length::Fill)
        .style(move |_| container::Style { background: Some(Color { a: 0.6, ..look.canvas }.into()), ..container::Style::default() })
        .into()
}
