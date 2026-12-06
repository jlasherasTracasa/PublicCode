//! Tablero compartido y acotado (F4.06b): los subagentes de un flujo se comunican por aquí en vez de
//! compartir todo su contexto, porque cada ronda cuesta tokens («The Collaboration Tax», EMNLP 2026).
//!
//! El tablero tiene límites de entradas y de caracteres, y se inyecta en cada ronda como un único
//! mensaje corto ([`Board::message`]). Clave y valor se guardan en una sola línea.
use std::collections::BTreeMap;

use pcode_models::Message;

/// Cabecera del texto que renderiza el tablero.
const HEADER: &str = "# Tablero compartido\n";

/// Tablero compartido y acotado entre subagentes.
#[derive(Debug, Clone)]
pub struct Board {
    /// Número máximo de entradas distintas.
    max_entries: usize,
    /// Número máximo de caracteres del texto renderizado.
    max_chars: usize,
    /// Entradas ordenadas por clave.
    entries: BTreeMap<String, String>,
}

/// Une los espacios en blanco de un texto en una sola línea.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Renderiza un mapa de entradas con el mismo formato que [`Board::render`].
fn render_entries(entries: &BTreeMap<String, String>) -> String {
    if entries.is_empty() {
        return String::new();
    }
    let mut out = String::from(HEADER);
    for (key, value) in entries {
        out.push_str(&format!("- {key}: {value}\n"));
    }
    out
}

impl Board {
    /// Tablero vacío con sus límites.
    pub fn new(max_entries: usize, max_chars: usize) -> Self {
        Board {
            max_entries,
            max_chars,
            entries: BTreeMap::new(),
        }
    }

    /// Guarda una entrada si cabe; `false` si no cabe (y no cambia nada).
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        let key = one_line(key);
        if key.is_empty() {
            return false;
        }
        let value = one_line(value);
        let is_new = !self.entries.contains_key(&key);
        if is_new && self.entries.len() >= self.max_entries {
            return false;
        }
        let mut candidate = self.entries.clone();
        candidate.insert(key, value);
        if render_entries(&candidate).chars().count() > self.max_chars {
            return false;
        }
        self.entries = candidate;
        true
    }

    /// Quita una entrada.
    pub fn remove(&mut self, key: &str) -> bool {
        self.entries.remove(&one_line(key)).is_some()
    }

    /// Número de entradas.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Si está vacío.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Texto compacto del tablero.
    pub fn render(&self) -> String {
        render_entries(&self.entries)
    }

    /// El tablero como mensaje para el inicio de una ronda.
    pub fn message(&self) -> Option<Message> {
        if self.is_empty() {
            None
        } else {
            Some(Message::user(self.render()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tablero_respeta_limites() {
        let mut b = Board::new(2, 80);
        assert!(b.set("api", "usar  parse_blame\n de blame.rs"));
        assert!(b.set("ci", "verde"));
        assert!(!b.set("otra", "x"), "ya hay 2 entradas");
        assert!(
            b.set("ci", "rojo"),
            "sustituir no cuenta como entrada nueva"
        );
        assert!(!b.set("ci", &"x".repeat(100)), "pasaría de 80 caracteres");
        assert_eq!(
            b.render(),
            "# Tablero compartido\n- api: usar parse_blame de blame.rs\n- ci: rojo\n"
        );
    }

    #[test]
    fn tablero_render_ordenado_y_en_una_linea() {
        let mut b = Board::new(2, 80);
        assert!(b.set("api", "usar  parse_blame\n de blame.rs"));
        assert!(b.set("ci", "verde"));
        let esperado = "# Tablero compartido\n- api: usar parse_blame de blame.rs\n- ci: verde\n";
        assert_eq!(b.render(), esperado);
        for (i, c) in esperado.chars().enumerate() {
            let rendered: Vec<char> = b.render().chars().collect();
            assert_eq!(rendered[i], c, "carácter {i}");
        }
    }

    #[test]
    fn tablero_vacio_sin_mensaje() {
        let b = Board::new(4, 200);
        assert!(b.is_empty());
        assert_eq!(b.len(), 0);
        assert_eq!(b.render(), "");
        assert!(b.message().is_none());
    }

    #[test]
    fn tablero_quita_entradas() {
        let mut b = Board::new(1, 200);
        assert!(b.set("ci", "verde"));
        assert!(!b.set("otra", "x"), "el tablero está lleno");
        assert!(b.remove("ci"));
        assert!(!b.remove("ci"));
        assert!(b.set("otra", "x"), "al quitar la entrada queda sitio");
        assert_eq!(b.len(), 1);
    }

    #[test]
    fn tablero_rechaza_clave_vacia() {
        let mut b = Board::new(4, 200);
        assert!(!b.set("   ", "valor"));
        assert!(b.is_empty());
    }
}
