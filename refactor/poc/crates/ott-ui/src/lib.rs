//! Over-the-Top egui/eframe dashboard library.
//!
//! Exposes the app and its modules so both the binary (`main.rs`) and the
//! headless `egui_kittest` integration tests (`tests/`) share one module tree.

pub mod anim;
pub mod app;
pub mod format;
pub mod layout;
pub mod theme;
pub mod widgets;
