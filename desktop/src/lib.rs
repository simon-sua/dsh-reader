//! Reader desktop — shared parsing engine and the cross-platform egui application.
//!
//! The EPUB/ZIP/PDF/Word parsers are independent of any GUI toolkit; only
//! [`gui`] depends on `eframe`. Command-line inspection modes in `main.rs`
//! never initialise a window, so they can run headlessly for tests and CI.

pub mod epub;
pub mod flat;
pub mod fonts;
pub mod gui;
pub mod html;
pub mod inflate;
pub mod pdftext;
pub mod state;
pub mod xml;
pub mod zip;
