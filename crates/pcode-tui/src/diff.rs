//! Revisión de los cambios de un turno: lista de archivos y diff del archivo elegido.
//! Lógica pura, sin E/S: el diff llega como texto y quien ejecuta `Load` lo rellena.
use crate::i18n::{Lang, t};
use crate::markdown::wrap;
use crate::side::change_row;
use crate::theme::Theme;
use pcode_core::FileChange;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::text::{Line, Span};

/// Líneas que avanza una página en el diff.
const PAGE: u16 = 10;

/// Revisión de los cambios de un turno.
#[derive(Debug, Clone, PartialEq)]
pub struct DiffView {
    /// Turno (número del punto de control).
    pub turn: u64,
    /// Archivos que cambió.
    pub files: Vec<FileChange>,
    /// Archivo elegido.
    pub selected: usize,
    /// Diff del archivo elegido (lo rellena quien ejecuta `Load`).
    pub diff: String,
    /// Líneas desplazadas del diff.
    pub scroll: u16,
}

/// Lo que pide una tecla en la revisión.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffAction {
    /// La tecla no hace nada en la revisión.
    None,
    /// Cerrar la revisión.
    Close,
    /// Cargar el diff de la ruta indicada.
    Load(String),
    /// Revertir el archivo de la ruta indicada al estado del turno.
    Revert(String),
}

impl DiffView {
    /// Revisión nueva del turno `turn` con sus archivos, sin diff cargado y con el primero elegido.
    pub fn new(turn: u64, files: Vec<FileChange>) -> DiffView {
        DiffView {
            turn,
            files,
            selected: 0,
            diff: String::new(),
            scroll: 0,
        }
    }

    /// Procesa una tecla y devuelve la acción que pide. Cerrar funciona siempre.
    pub fn key(&mut self, k: KeyEvent) -> DiffAction {
        match k.code {
            KeyCode::Esc | KeyCode::Char('a') | KeyCode::Char('q') => DiffAction::Close,
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::PageDown => {
                self.scroll = self.scroll.saturating_add(PAGE);
                DiffAction::None
            }
            KeyCode::PageUp => {
                self.scroll = self.scroll.saturating_sub(PAGE);
                DiffAction::None
            }
            KeyCode::Char('r') => match self.files.get(self.selected) {
                Some(c) => DiffAction::Revert(c.path.clone()),
                None => DiffAction::None,
            },
            _ => DiffAction::None,
        }
    }

    /// Mueve la selección `delta` posiciones (−1 o 1) sin salirse de la lista.
    fn move_selection(&mut self, delta: isize) -> DiffAction {
        if self.files.is_empty() {
            return DiffAction::None;
        }
        let last = self.files.len() - 1;
        let next = if delta < 0 {
            self.selected.saturating_sub(1)
        } else {
            (self.selected + 1).min(last)
        };
        if next == self.selected {
            return DiffAction::None;
        }
        self.selected = next;
        self.scroll = 0;
        DiffAction::Load(self.files[next].path.clone())
    }

    /// Filas de la lista de archivos para un ancho `width`: `(texto, seleccionada)`.
    pub fn file_rows(&self, width: u16) -> Vec<(String, bool)> {
        let inner = width.saturating_sub(1);
        self.files
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let selected = i == self.selected;
                let mark = if selected { "\u{203a}" } else { " " };
                (format!("{mark}{}", change_row(c, inner)), selected)
            })
            .collect()
    }
}

/// Líneas del diff con estilo, ajustadas a `width`.
pub fn diff_lines(diff: &str, width: u16, th: &Theme, lang: Lang) -> Vec<Line<'static>> {
    if diff.trim().is_empty() {
        return vec![Line::styled(t(lang, "diff_empty"), th.dimmed())];
    }
    let mut out = Vec::new();
    for raw in diff.lines() {
        let style = if raw.starts_with("+++") || raw.starts_with("---") {
            th.strong()
        } else if raw.starts_with("@@") {
            th.dimmed()
        } else if raw.starts_with('+') {
            th.good()
        } else if raw.starts_with('-') {
            th.bad()
        } else {
            th.text()
        };
        // El estilo va en el `Span` (no en la `Line`) para que sobreviva igual al partir la línea.
        out.extend(wrap(
            Line::from(Span::styled(raw.to_string(), style)),
            width,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::{KeyEvent, KeyModifiers};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn fc(path: &str, added: usize, removed: usize, created: bool) -> FileChange {
        FileChange {
            path: path.into(),
            added,
            removed,
            created,
            deleted: false,
        }
    }

    fn dos() -> DiffView {
        DiffView::new(3, vec![fc("a.rs", 3, 1, false), fc("b.rs", 2, 0, true)])
    }

    fn texts(lines: &[Line<'static>]) -> Vec<String> {
        lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect()
    }

    #[test]
    fn diff_flechas_cambian_de_archivo_y_piden_cargar() {
        let mut v = dos();
        assert_eq!(v.key(key(KeyCode::Down)), DiffAction::Load("b.rs".into()));
        assert_eq!(v.selected, 1);
        assert_eq!(v.key(key(KeyCode::Down)), DiffAction::None);
        assert_eq!(v.key(key(KeyCode::Up)), DiffAction::Load("a.rs".into()));
        assert_eq!(v.selected, 0);
        assert_eq!(v.key(key(KeyCode::Up)), DiffAction::None);
    }

    #[test]
    fn diff_r_revierte_el_seleccionado_y_esc_cierra() {
        let mut v = dos();
        assert_eq!(
            v.key(key(KeyCode::Char('r'))),
            DiffAction::Revert("a.rs".into())
        );
        assert_eq!(v.selected, 0);
        assert_eq!(v.key(key(KeyCode::Esc)), DiffAction::Close);
        assert_eq!(v.key(key(KeyCode::Char('a'))), DiffAction::Close);
        assert_eq!(v.key(key(KeyCode::Char('q'))), DiffAction::Close);
    }

    #[test]
    fn diff_filas_de_archivos_marcan_la_seleccion() {
        let v = dos();
        assert_eq!(
            v.file_rows(30),
            vec![
                ("\u{203a} M a.rs +3 \u{2212}1".to_string(), true),
                ("  A b.rs +2".to_string(), false),
            ]
        );
    }

    #[test]
    fn diff_lineas_conservan_prefijo_y_colorean() {
        let th = Theme::by_name("oscuro", false).unwrap();
        let input = "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-dos\n+DOS\n uno\n";
        let lines = diff_lines(input, 80, &th, Lang::Es);
        assert_eq!(lines.len(), 6);
        assert_eq!(texts(&lines).join("\n"), input.trim_end_matches('\n'));
        let plus = lines.iter().find(|l| l.spans[0].content == "+DOS").unwrap();
        assert_eq!(plus.spans[0].style.fg, Some(th.ok));
        let minus = lines.iter().find(|l| l.spans[0].content == "-dos").unwrap();
        assert_eq!(minus.spans[0].style.fg, Some(th.err));
    }

    #[test]
    fn diff_sin_color_mantiene_los_prefijos() {
        let th = Theme::by_name("oscuro", true).unwrap();
        let lines = diff_lines("-dos\n+DOS\n", 80, &th, Lang::Es);
        let t = texts(&lines);
        assert!(t[0].starts_with('-'));
        assert!(t[1].starts_with('+'));
    }

    #[test]
    fn diff_vacio_lo_dice() {
        let th = Theme::by_name("oscuro", false).unwrap();
        let lines = diff_lines("", 80, &th, Lang::Es);
        assert_eq!(texts(&lines), vec!["(sin diferencias)".to_string()]);
    }

    #[test]
    fn diff_pagina_desplaza() {
        let mut v = dos();
        assert_eq!(v.key(key(KeyCode::PageDown)), DiffAction::None);
        assert_eq!(v.scroll, 10);
        assert_eq!(v.key(key(KeyCode::PageUp)), DiffAction::None);
        assert_eq!(v.scroll, 0);
    }
}
