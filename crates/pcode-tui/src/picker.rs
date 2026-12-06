//! Lista seleccionable con búsqueda difusa (lógica pura, sin E/S ni dibujo).
//!
//! El filtrado reutiliza [`crate::app::fuzzy_score`]. El dibujo de las filas lo hará la capa de
//! render; aquí solo se calculan las filas como texto.
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Un elemento de la lista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickItem {
    /// Lo que se devuelve al elegirlo.
    pub id: String,
    /// Texto principal (sobre el que se busca).
    pub label: String,
    /// Texto secundario.
    pub detail: String,
}

/// Lista con búsqueda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picker {
    /// Título de la ventana.
    pub title: String,
    /// Elementos.
    pub items: Vec<PickItem>,
    /// Lo escrito para filtrar.
    pub query: String,
    /// Índice elegido dentro de `filtered()`.
    pub selected: usize,
}

/// Qué pasó con una tecla.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerOutcome {
    /// La tecla no cierra la lista.
    Pending,
    /// Se eligió el elemento con este `id`.
    Chosen(String),
    /// La lista se cerró sin elegir.
    Closed,
}

impl Picker {
    /// Crea una lista con su título y sus elementos, sin búsqueda y con la primera fila seleccionada.
    pub fn new(title: impl Into<String>, items: Vec<PickItem>) -> Picker {
        Picker {
            title: title.into(),
            items,
            query: String::new(),
            selected: 0,
        }
    }

    /// Elementos que casan con `query`, del más al menos puntuado; sin `query`, todos en orden.
    pub fn filtered(&self) -> Vec<&PickItem> {
        if self.query.is_empty() {
            return self.items.iter().collect();
        }
        let mut scored: Vec<(i32, &PickItem)> = self
            .items
            .iter()
            .filter_map(|it| {
                crate::app::fuzzy_score(&self.query, &it.label).map(|score| (score, it))
            })
            .collect();
        // `sort_by` es estable: a igual puntuación se conserva el orden original.
        scored.sort_by_key(|b| std::cmp::Reverse(b.0));
        scored.into_iter().map(|(_, it)| it).collect()
    }

    /// Procesa una tecla y dice si la lista sigue abierta, si se eligió algo o si se cerró.
    pub fn key(&mut self, k: KeyEvent) -> PickerOutcome {
        let len = self.filtered().len();
        match k.code {
            KeyCode::Up => {
                self.selected = self.selected.saturating_sub(1);
                PickerOutcome::Pending
            }
            KeyCode::Down => {
                if self.selected + 1 < len {
                    self.selected += 1;
                }
                PickerOutcome::Pending
            }
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                self.query.push(c);
                self.selected = 0;
                PickerOutcome::Pending
            }
            KeyCode::Backspace => {
                self.query.pop();
                self.selected = 0;
                PickerOutcome::Pending
            }
            KeyCode::Enter => match self.filtered().get(self.selected) {
                Some(item) => PickerOutcome::Chosen(item.id.clone()),
                None => PickerOutcome::Pending,
            },
            KeyCode::Esc => PickerOutcome::Closed,
            _ => PickerOutcome::Pending,
        }
    }

    /// Filas de texto visibles: como mucho `max`, con la seleccionada siempre dentro, recortadas a
    /// `width` caracteres. La seleccionada lleva `›` y `true` como segundo valor.
    pub fn rows(&self, width: u16, max: usize) -> Vec<(String, bool)> {
        if max == 0 {
            return Vec::new();
        }
        let filtered = self.filtered();
        let start = self.selected.saturating_sub(max - 1);
        filtered
            .iter()
            .enumerate()
            .skip(start)
            .take(max)
            .map(|(i, it)| {
                let is_sel = i == self.selected;
                let prefix = if is_sel { "› " } else { "  " };
                let line = if it.detail.is_empty() {
                    format!("{prefix}{}", it.label)
                } else {
                    format!("{prefix}{}  {}", it.label, it.detail)
                };
                (line.chars().take(width as usize).collect(), is_sel)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn item(id: &str, label: &str, detail: &str) -> PickItem {
        PickItem {
            id: id.into(),
            label: label.into(),
            detail: detail.into(),
        }
    }

    fn ejemplo() -> Picker {
        Picker::new(
            "modelos",
            vec![
                item("1", "claude-sonnet", ""),
                item("2", "gpt-mini", "openai"),
                item("3", "glm-4", ""),
            ],
        )
    }

    #[test]
    fn selector_filtra_y_elige() {
        let mut p = ejemplo();
        assert_eq!(p.key(key(KeyCode::Char('g'))), PickerOutcome::Pending);
        assert_eq!(p.key(key(KeyCode::Char('p'))), PickerOutcome::Pending);
        let ids: Vec<&str> = p.filtered().iter().map(|i| i.label.as_str()).collect();
        assert_eq!(ids, vec!["gpt-mini"]);
        assert_eq!(p.selected, 0);
        assert_eq!(
            p.key(key(KeyCode::Enter)),
            PickerOutcome::Chosen("2".into())
        );
    }

    #[test]
    fn selector_flechas_no_se_salen() {
        let mut p = ejemplo();
        for _ in 0..3 {
            p.key(key(KeyCode::Down));
        }
        assert_eq!(p.selected, 2);
        for _ in 0..4 {
            p.key(key(KeyCode::Up));
        }
        assert_eq!(p.selected, 0);
    }

    #[test]
    fn selector_esc_cierra_sin_elegir() {
        let mut p = ejemplo();
        assert_eq!(p.key(key(KeyCode::Esc)), PickerOutcome::Closed);
    }

    #[test]
    fn selector_intro_sin_resultados_no_elige() {
        let mut p = ejemplo();
        for c in "zzz".chars() {
            p.key(key(KeyCode::Char(c)));
        }
        assert!(p.rows(40, 10).is_empty());
        assert_eq!(p.key(key(KeyCode::Enter)), PickerOutcome::Pending);
    }

    #[test]
    fn selector_filas_con_detalle_y_recorte() {
        let p = ejemplo();
        assert_eq!(
            p.rows(40, 10),
            vec![
                ("› claude-sonnet".to_string(), true),
                ("  gpt-mini  openai".to_string(), false),
                ("  glm-4".to_string(), false),
            ]
        );
        assert_eq!(p.rows(8, 10)[0].0.chars().count(), 8);
    }

    #[test]
    fn selector_ventana_sigue_a_la_seleccion() {
        let items: Vec<PickItem> = (0..20)
            .map(|i| item(&i.to_string(), &format!("item-{i:02}"), ""))
            .collect();
        let mut p = Picker::new("ventana", items);
        p.selected = 15;
        let rows = p.rows(40, 5);
        assert_eq!(rows.len(), 5);
        let last = rows.last().expect("hay filas");
        assert!(last.1);
        assert!(last.0.contains("item-15"));
    }
}
