//! `pcode-tui`: interfaz de terminal a pantalla completa.
//!
//! Diseño (AGENTS.md §6.3): todo el estado vive en [`App`]; [`App::update`] es puro y devuelve
//! [`Command`]s, y [`render`] dibuja sin efectos. La E/S (teclado, agente, aprobaciones) está en
//! [`run_tui`], que traduce lo que pasa a [`Event`]s y ejecuta los [`Command`]s.
pub mod app;
pub mod commands;
pub mod diff;
pub mod edit;
pub mod editor;
pub mod history;
pub mod i18n;
pub mod keys;
pub mod markdown;
pub mod osc;
pub mod picker;
pub mod render;
pub mod run;
pub mod side;
pub mod status;
pub mod theme;
pub mod tree;
pub mod vi;

pub use app::{App, Command, Entry, Event, ToolState};
pub use i18n::{Lang, t};
pub use keys::{Action, KeyMap};
pub use render::render;
pub use run::{OnTurn, TuiOptions, run_tui};
pub use theme::Theme;
