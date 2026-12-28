//! Cropping an image: a double click on it, Enter, or its right-click menu.
//! `editor::crop` does the work; here are the picture's size, which it needs,
//! and the rest of the picture, shown faintly behind.

use crate::{images, App};
use iced::widget::image::Handle;

impl App {
    /// Starts cropping the selected image. False if none is, or its file
    /// cannot be read.
    pub fn start_crop(&mut self) -> bool {
        let doc = &mut self.tab_mut().doc;
        let Some(e) = doc.editor.croppable() else { return false };
        let Some(whole) = images::whole(&doc.editor.scene, e) else { return false };
        let natural = images::natural_size(&doc.editor.scene, e, &whole);
        let flipped = e.image.as_ref().map(|i| images::shown(&scene::Image { crop: None, ..i.clone() }, whole.clone()));
        doc.layers.cropping = Some((e.id.clone(), whole));
        doc.editor.start_crop(natural);
        self.crop_ghost = flipped;
        true
    }

    /// The faint picture, while an image is being cropped.
    pub fn crop_ghost(&self) -> Option<&Handle> {
        self.crop_ghost.as_ref().filter(|_| self.tab().doc.editor.cropping().is_some())
    }

    /// Lets go of the picture once the cropping is over.
    pub fn end_crop(&mut self) {
        let doc = &mut self.tab_mut().doc;
        if doc.layers.cropping.is_some() && doc.editor.cropping().is_none() {
            doc.layers.cropping = None;
            self.crop_ghost = None;
        }
    }
}
