//! The eyedropper, as Excalidraw 0.18.1's: Shift+S picks the stroke colour
//! from anywhere in the window, I or Shift+G the background, and so does
//! the button in a colour popup (there also I, or Alt while it is held).
//! A swatch by the pointer shows the colour under it; pressing shows it on
//! the selection, letting go takes it, Escape or a right click gives up.
//! With the shortcuts, Alt picks the other of the two colours.
//!
//! The colours are read from one picture of the window, taken at the start:
//! nothing under the eyedropper can change while it is out.

use crate::chrome::TAB_BAR;
use crate::library;
use crate::properties::Popup;
use crate::view::Input;
use crate::{App, Message};
use editor::Prop;
use iced::widget::{container, mouse_area, opaque, pin, stack, Space};
use iced::window::{self, Screenshot};
use iced::{mouse, Color, Element, Length, Point, Task};

#[derive(Debug, Clone)]
pub enum Msg {
    /// From a colour popup's button.
    Toggle(Popup),
    /// A frame was drawn, while waiting for some.
    Frame,
    Picture(Screenshot),
    Move(Point),
    Press,
    Release,
    Cancel,
    /// The wheel: the drawing stays where it is.
    Ignore,
}

pub struct Eyedropper {
    /// `Stroke` or `Background`.
    which: Popup,
    picture: Option<Screenshot>,
    /// The pointer, in the window; not known when started from a button.
    at: Option<Point>,
    held: bool,
    /// Alt is down.
    alt: bool,
    /// Started by a shortcut: Alt picks the other colour.
    swaps: bool,
    /// Started by holding Alt: it stays out until that is let go.
    while_alt: bool,
    /// Frames still to be drawn before the picture is taken.
    frames: u8,
}

impl Eyedropper {
    pub fn waits_for_frames(&self) -> bool {
        self.frames > 0
    }
}

/// The preview's side and its distance from the pointer.
const SWATCH: f32 = 48.0;
const AWAY: f32 = 20.0;

/// The colour of `picture` at `at` in the window, as Excalidraw writes it.
fn colour_at(picture: &Screenshot, at: Point) -> Option<String> {
    let (x, y) = ((at.x * picture.scale_factor) as i64, (at.y * picture.scale_factor) as i64);
    let (w, h) = (i64::from(picture.size.width), i64::from(picture.size.height));
    if !(0..w).contains(&x) || !(0..h).contains(&y) {
        return None;
    }
    let i = usize::try_from((y * w + x) * 4).ok()?;
    let p = picture.rgba.get(i..i + 3)?;
    Some(format!("#{:02x}{:02x}{:02x}", p[0], p[1], p[2]))
}

impl Eyedropper {
    fn colour(&self) -> Option<String> {
        colour_at(self.picture.as_ref()?, self.at?)
    }

    fn prop(&self, colour: String) -> Prop {
        if (self.which == Popup::Stroke) != (self.swaps && self.alt) {
            Prop::StrokeColor(colour)
        } else {
            Prop::BackgroundColor(colour)
        }
    }
}

/// What may happen while the eyedropper is out without ending it.
fn passes(message: &Message) -> bool {
    matches!(
        message,
        Message::Eyedropper(_)
            | Message::Key(_)
            | Message::Autosave(_)
            | Message::Autosaved(..)
            | Message::Blink(_)
            | Message::WindowState(..)
            | Message::Input(Input::Move(..))
            | Message::Library(library::Msg::Pictures(_) | library::Msg::Hover(..))
    )
}

impl App {
    /// Shift+S, I, Shift+G.
    pub fn pick_colour(&mut self, which: Popup) -> Task<Message> {
        let at = self.tab().view.to_screen(self.pointer);
        self.take_out(which, Some(Point::new(at.x, at.y + self.bar)), true, false)
    }

    /// Alt pressed with a colour popup open: until it is let go.
    pub fn pick_while_alt(&mut self) -> Task<Message> {
        match self.popup {
            Some(which @ (Popup::Stroke | Popup::Background)) if self.eyedropper.is_none() => self.take_out(which, None, false, true),
            _ => Task::none(),
        }
    }

    fn take_out(&mut self, which: Popup, at: Option<Point>, swaps: bool, while_alt: bool) -> Task<Message> {
        if self.tab().doc.editor.is_busy() {
            return Task::none();
        }
        self.context = None;
        self.eyedropper = Some(Eyedropper { which, picture: None, at, held: false, alt: false, swaps, while_alt, frames: 0 });
        Self::take_picture()
    }

    /// `pick_colour` from the command palette. The picture is of the last
    /// frame drawn, which still has the palette on it: two later.
    pub fn pick_colour_after_redraw(&mut self, which: Popup) -> Task<Message> {
        let task = self.pick_colour(which);
        let Some(e) = &mut self.eyedropper else { return task };
        e.frames = 2;
        Task::none()
    }

    fn take_picture() -> Task<Message> {
        window::latest().and_then(window::screenshot).map(|p| Message::Eyedropper(Msg::Picture(p)))
    }

    /// Put away, with nothing picked.
    pub fn put_away(&mut self) {
        if self.eyedropper.take().is_some() {
            self.tab_mut().doc.editor.drop_preview();
        }
    }

    /// Before any message: most things end the picking.
    pub fn eyedropper_before(&mut self, message: &Message) {
        if self.eyedropper.is_some() && !passes(message) {
            self.put_away();
        }
    }

    /// Alt went down or up while picking.
    pub fn eyedropper_alt(&mut self, alt: bool) {
        let Some(e) = &mut self.eyedropper else { return };
        if e.while_alt && !alt {
            self.put_away();
        } else if e.alt != alt {
            e.alt = alt;
            self.show_picked();
        }
    }

    /// While the button is held: the colour on the selection.
    fn show_picked(&mut self) {
        let Some(e) = self.eyedropper.as_ref().filter(|e| e.held) else { return };
        if let Some(prop) = e.colour().map(|c| e.prop(c)) {
            self.tab_mut().doc.editor.preview_prop(prop);
        }
    }

    pub fn eyedropper_message(&mut self, m: Msg) -> Task<Message> {
        if let Msg::Toggle(which) = m {
            if self.eyedropper.is_some() {
                self.put_away();
                return Task::none();
            }
            return self.take_out(which, None, false, false);
        }
        let Some(e) = &mut self.eyedropper else { return Task::none() };
        match m {
            Msg::Frame if e.frames > 0 => {
                e.frames -= 1;
                if e.frames == 0 {
                    return Self::take_picture();
                }
            }
            Msg::Frame => {}
            Msg::Picture(p) => e.picture = Some(p),
            Msg::Move(at) => {
                e.at = Some(at);
                self.show_picked();
            }
            Msg::Press => {
                e.held = true;
                self.show_picked();
            }
            Msg::Release if e.held => {
                e.held = false;
                let Some(colour) = e.colour() else { return Task::none() };
                let prop = e.prop(colour.clone());
                if !e.while_alt {
                    self.eyedropper = None;
                }
                let editor = &mut self.tab_mut().doc.editor;
                editor.drop_preview();
                editor.set_prop(prop);
                self.hex = colour.trim_start_matches('#').to_owned();
            }
            Msg::Cancel => self.put_away(),
            Msg::Release | Msg::Ignore | Msg::Toggle(_) => {}
        }
        Task::none()
    }
}

/// Over the whole window: the swatch, and what takes the pointer.
pub fn view(app: &App) -> Option<Element<'_, Message>> {
    let e = app.eyedropper.as_ref()?;
    let look = app.look();
    let msg = Message::Eyedropper;
    let all = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
        .on_move(move |p| msg(Msg::Move(p)))
        .on_press(msg(Msg::Press))
        .on_release(msg(Msg::Release))
        .on_right_press(msg(Msg::Cancel))
        .on_scroll(move |_| msg(Msg::Ignore))
        .interaction(mouse::Interaction::Crosshair);
    let mut layers = stack![opaque(all)];
    if let (Some(at), Some(colour)) = (e.at, e.colour()) {
        let c = render::color::parse(&colour);
        let swatch = container(Space::new().width(SWATCH).height(SWATCH)).style(move |_| container::Style {
            background: Some(Color::from_rgb(c.r, c.g, c.b).into()),
            border: iced::Border { color: look.surface_alt, width: 1.0, radius: 16.0.into() },
            ..container::Style::default()
        });
        // On the near side of the pointer where the far one is off screen.
        let beside = |at: f32, end: f32| if at + AWAY + SWATCH > end { at - AWAY - SWATCH } else { at + AWAY };
        let (x, y) = (beside(at.x, app.size.width), beside(at.y, app.size.height + TAB_BAR));
        layers = layers.push(pin(swatch).x(x).y(y));
    }
    Some(layers.into())
}
