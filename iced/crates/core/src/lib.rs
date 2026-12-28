//! What Excalidraw Desktop keeps on disk, and the rules for writing it.
//!
//! No UI toolkit in it. It began in the Tauri app, which this one replaced in
//! 0.6.0, and both used it for a while (`docs/iced-port/PLAN.md`, phase 0).
//! The code here and elsewhere that is said to follow that app can be compared
//! with it at the tag `v0.5.7`, in `src/` and `src-tauri/`.

pub mod files;
pub mod import;
pub mod library;
pub mod recent;
pub mod scope;
pub mod session;
pub mod settings;
pub mod store;
