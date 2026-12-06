//! Modelo de texto del editor de PublicCode, sin interfaz (openspec `p2-editor-nucleo`, ADR-0013).
//!
//! | Módulo | Qué es |
//! |---|---|
//! | [`buffer`] | texto en cuerda con versión e índices carácter, byte, línea y UTF-16 |
//! | [`history`] | árbol de deshacer con agrupación por tiempo |
//! | [`selection`] | cursores y selecciones múltiples, ordenados y sin solapes |
//! | [`transaction`] | cambios a la vez sobre el buffer, con inversa y mapeo de posiciones y selecciones |
//!
//! Todas las posiciones son índices de **carácter** (no de byte) salvo que el nombre diga otra cosa.
pub mod buffer;
pub mod history;
pub mod selection;
pub mod transaction;
