//! Putting things on the canvas from outside it: the image tool (a file
//! from the desktop's picker, in the middle of the view), and Ctrl+V of
//! Excalidraw shapes, cells (`charts.rs`), a Mermaid diagram, plain text or
//! an image.

use crate::exporting::off_thread;
use crate::{images, App, Message};
use editor::ImageFile;
use iced::{clipboard, Point, Task};
use std::path::PathBuf;

const TAB_CLOSED: &str = "The image was not added: its drawing was closed";

impl App {
    /// Where the middle of the view of tab `i` is in its drawing.
    pub fn view_centre(&self, i: usize) -> [f64; 2] {
        self.tabs[i].view.to_scene(Point::new(self.size.width / 2.0, self.size.height / 2.0))
    }

    /// The image tool (9): picks a file.
    pub fn pick_image(&mut self) -> Task<Message> {
        self.tab_mut().doc.editor.finish_text();
        let tab = self.tab().id.clone();
        Task::perform(
            async {
                rfd::AsyncFileDialog::new()
                    .add_filter("Image", &images::EXTENSIONS)
                    .pick_file()
                    .await
                    .map(|f| f.path().to_path_buf())
            },
            move |path| Message::ImagePicked(tab.clone(), path),
        )
    }

    /// The file is picked for `tab`: read and prepared on a thread of its own.
    pub fn image_picked(&mut self, tab: String, path: Option<PathBuf>) -> Task<Message> {
        let Some(path) = path else { return Task::none() };
        let Some(i) = self.position(&tab) else {
            self.status = Some(TAB_CLOSED.into());
            return Task::none();
        };
        let at = self.view_centre(i);
        self.status = Some("Adding the image…".into());
        Task::perform(
            off_thread(move || {
                use std::io::Read;
                let file = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let mut bytes = Vec::new();
                file.take(images::MAX_READ + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
                if bytes.len() as u64 > images::MAX_READ {
                    return Err("The file is too large to be an image for a drawing.".to_owned());
                }
                images::prepare(bytes)
            }),
            move |r| Message::ImageReady(tab.clone(), r.unwrap_or_else(|| Err("reading the image stopped".into())), at, false),
        )
    }

    /// The image is ready: on the canvas of `tab`, the one it was asked for
    /// in, whichever is in view by now, centred on `at`. A paste that found
    /// nothing says so in a message over the drawing rather than a dialog.
    pub fn image_ready(&mut self, tab: &str, result: Result<ImageFile, String>, at: [f64; 2], pasted: bool) {
        self.status = None;
        match result {
            Ok(file) => {
                let Some(i) = self.position(tab) else {
                    self.status = Some(TAB_CLOSED.into());
                    return;
                };
                // `initializeImageDimensions`: no taller than about half the view.
                let zoom = f64::from(self.tabs[i].view.zoom);
                let h = f64::from(self.size.height);
                let max = (h - 120.0).max(160.0).min((h * 0.5).floor() / zoom);
                self.tabs[i].doc.editor.insert_image(&file, at, max);
                self.changed_behind(i);
            }
            Err(e) if pasted => self.status = Some(e),
            Err(e) => self.report_error(e),
        }
    }

    /// Only the tab in view is brought up to date (and marked for autosave)
    /// after each message: this does it for `i`, changed out of view.
    fn changed_behind(&mut self, i: usize) {
        if i != self.active {
            let active = std::mem::replace(&mut self.active, i);
            let _ = self.sync();
            self.active = active;
        }
    }

    /// A large diagram takes seconds to lay out: on a thread of its own.
    fn lay_out(&mut self, diagram: editor::Diagram, text: String) -> Task<Message> {
        let (tab, at) = (self.tab().id.clone(), self.pointer);
        // The canvas is the theme's, so Excalidraw's black may not show.
        let stroke = self.active_theme().colors.stroke.clone();
        self.status = Some("Drawing the diagram…".into());
        Task::perform(off_thread(move || diagram.draw(&stroke)), move |made| {
            Message::DiagramReady(tab.clone(), made.filter(|m| !m.is_empty()).ok_or_else(|| text.clone()), at)
        })
    }

    /// The diagram is ready: on the canvas of the tab it was pasted in,
    /// centred on where the pointer was.
    pub fn diagram_ready(&mut self, tab: &str, result: Result<Vec<serde_json::Value>, String>, at: [f64; 2]) {
        self.status = None;
        let Some(i) = self.position(tab) else {
            self.status = Some("The diagram was not added: its drawing was closed".into());
            return;
        };
        match result {
            Ok(elements) => {
                self.tabs[i].doc.editor.insert_chart(&elements, at);
                self.changed_behind(i);
            }
            Err(text) => {
                if i == self.active {
                    self.paste_as_text(&text, false);
                }
                self.status = Some("The diagram could not be drawn".into());
            }
        }
    }

    /// `addTextFromPaste`: half the view wide, within 200 to 800.
    pub fn paste_as_text(&mut self, text: &str, plain: bool) {
        let at = self.pointer;
        let max = (f64::from(self.size.width / self.tab().view.zoom) * 0.5).clamp(200.0, 800.0);
        self.tab_mut().doc.editor.paste_text(text, at, max, plain);
    }

    /// Ctrl+Shift+V: one text, whatever the clipboard's text is.
    pub fn paste_plain(&mut self, text: Option<&str>) {
        match text.filter(|t| !t.trim().is_empty()) {
            Some(text) => self.paste_as_text(text, true),
            None => self.status = Some("There is no text on the clipboard to paste.".into()),
        }
    }

    /// Ctrl+V: Excalidraw shapes, else cells as a chart, else a
    /// Mermaid diagram, else text, else an image on the clipboard.
    pub fn paste(&mut self, text: Option<String>) -> Task<Message> {
        let at = self.pointer;
        let text = text.unwrap_or_default();
        let editor = &mut self.tabs[self.active].doc.editor;
        if editor.paste(&text, at) {
            return Task::none();
        }
        if let Some(sheet) = editor::Spreadsheet::parse(&text) {
            return self.offer_charts(text, &sheet);
        }
        match editor.diagram(&text) {
            Ok(diagram) => return self.lay_out(diagram, text),
            Err(editor::DiagramError::NotAChart) => {}
            Err(e) => {
                self.paste_as_text(&text, false);
                self.status = Some(match e {
                    editor::DiagramError::Line(n) => format!("Pasted as text: line {n} of the diagram could not be read"),
                    _ => "Pasted as text: the diagram is too large".into(),
                });
                return Task::none();
            }
        }
        if !text.trim().is_empty() {
            self.paste_as_text(&text, false);
            if let Some(kind) = editor::other_diagram(&text) {
                self.status = Some(format!("Pasted as text: {kind} diagrams are not supported. Supported: flowchart, sequence, class, entity relationship and state"));
            }
            return Task::none();
        }
        let tab = self.tab().id.clone();
        Task::perform(
            off_thread(|| {
                let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
                let image = clipboard.get_image().map_err(|_| "There is nothing on the clipboard to paste.".to_owned())?;
                images::from_rgba(image.width as u32, image.height as u32, image.bytes.into_owned())
            }),
            move |r| Message::ImageReady(tab.clone(), r.unwrap_or_else(|| Err("the paste stopped".into())), at, true),
        )
    }
}

/// Reads the clipboard's text for a paste.
pub fn read_clipboard() -> Task<Message> {
    clipboard::read().map(Message::Paste)
}
