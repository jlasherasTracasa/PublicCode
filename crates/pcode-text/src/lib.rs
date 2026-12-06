//! Modelo de texto del editor de PublicCode, sin interfaz (openspec `p2-editor-nucleo`, ADR-0012).
//!
//! | Módulo | Qué es |
//! |---|---|
//! | [`buffer`] | texto en cuerda con versión e índices carácter, byte, línea y UTF-16 |
//! | [`selection`] | cursores y selecciones múltiples, ordenados y sin solapes |
//!
//! Todas las posiciones son índices de **carácter** (no de byte) salvo que el nombre diga otra cosa.
pub mod buffer;
pub mod selection;
