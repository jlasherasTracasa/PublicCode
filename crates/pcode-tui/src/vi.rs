//! Modo vi de la entrada: modos normal e inserción, como lógica pura sobre `text` y `cursor`.
//!
//! Solo implementa las órdenes de la lista de F10.37a. Se apoya en las funciones de [`crate::edit`].

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::edit;

/// Modo de vi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViMode {
    /// Inserción: las teclas escriben en la entrada.
    Insert,
    /// Normal: las teclas son órdenes de movimiento y edición.
    Normal,
}

/// Qué hizo vi con una tecla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViOutcome {
    /// Tratada: no hay nada más que hacer.
    Handled,
    /// No es de vi: que la trate la TUI.
    PassThrough,
    /// Enviar el mensaje.
    Submit,
}

/// Estado del modo vi de la entrada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vi {
    /// Modo actual.
    pub mode: ViMode,
    pending: Option<char>,
}

impl Vi {
    /// Empieza en modo inserción.
    pub fn new() -> Vi {
        Vi {
            mode: ViMode::Insert,
            pending: None,
        }
    }

    /// Trata una tecla sobre `text` con el cursor `cursor` (índice en bytes).
    pub fn key(&mut self, text: &mut String, cursor: &mut usize, k: KeyEvent) -> ViOutcome {
        match self.mode {
            ViMode::Insert => {
                if k.code == KeyCode::Esc {
                    self.mode = ViMode::Normal;
                    ViOutcome::Handled
                } else {
                    ViOutcome::PassThrough
                }
            }
            ViMode::Normal => self.normal(text, cursor, k),
        }
    }

    /// Tecla en modo normal.
    fn normal(&mut self, text: &mut String, cursor: &mut usize, k: KeyEvent) -> ViOutcome {
        let pendiente = self.pending.take();
        if k.modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return ViOutcome::PassThrough;
        }
        let c = match k.code {
            KeyCode::Enter => return ViOutcome::Submit,
            KeyCode::Char(c) => c,
            _ => return ViOutcome::PassThrough,
        };
        if pendiente == Some('d') && c == 'd' {
            borrar_linea(text, cursor);
            return ViOutcome::Handled;
        }
        match c {
            'd' => self.pending = Some('d'),
            'h' => edit::left(text, cursor),
            'l' => edit::right(text, cursor),
            'k' => {
                edit::up(text, cursor);
            }
            'j' => {
                edit::down(text, cursor);
            }
            '0' => edit::home(text, cursor),
            '$' => edit::end(text, cursor),
            'w' => edit::word_right(text, cursor),
            'b' => edit::word_left(text, cursor),
            'i' => self.mode = ViMode::Insert,
            'a' => {
                edit::right(text, cursor);
                self.mode = ViMode::Insert;
            }
            'I' => {
                edit::home(text, cursor);
                self.mode = ViMode::Insert;
            }
            'A' => {
                edit::end(text, cursor);
                self.mode = ViMode::Insert;
            }
            'o' => {
                edit::end(text, cursor);
                edit::insert(text, cursor, '\n');
                self.mode = ViMode::Insert;
            }
            'x' => edit::delete(text, cursor),
            'D' => edit::kill_to_end(text, cursor),
            _ => {}
        }
        ViOutcome::Handled
    }
}

impl Default for Vi {
    fn default() -> Self {
        Self::new()
    }
}

/// Borra la línea del cursor con su salto de línea. En la última línea borra el salto anterior.
/// Deja el cursor al principio de la línea que queda en su lugar.
fn borrar_linea(text: &mut String, cursor: &mut usize) {
    let mut ini = *cursor;
    edit::home(text, &mut ini);
    let mut fin = *cursor;
    edit::end(text, &mut fin);
    if fin < text.len() {
        // `fin` es el `\n` que cierra la línea: se borra la línea junto con él.
        text.replace_range(ini..=fin, "");
        *cursor = ini;
    } else if ini > 0 {
        // Última línea: `ini - 1` es el `\n` anterior; se borra desde ahí.
        let mut previo = ini - 1;
        edit::home(text, &mut previo);
        text.replace_range(ini - 1..fin, "");
        *cursor = previo;
    } else {
        text.clear();
        *cursor = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tecla(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
    }

    /// Lleva un `Vi` a modo normal con el texto y cursor dados.
    fn normal(text: &str, cursor: usize) -> (Vi, String, usize) {
        let mut vi = Vi::new();
        let mut t = String::from(text);
        let mut c = cursor;
        vi.key(
            &mut t,
            &mut c,
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
        );
        (vi, t, c)
    }

    #[test]
    fn vi_empieza_en_insercion_y_esc_pasa_a_normal() {
        let mut vi = Vi::new();
        assert_eq!(vi.mode, ViMode::Insert);
        let mut t = String::from("hola");
        let mut c = 0;
        assert_eq!(vi.key(&mut t, &mut c, tecla('x')), ViOutcome::PassThrough);
        assert_eq!(t, "hola");
        let esc = KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(vi.key(&mut t, &mut c, esc), ViOutcome::Handled);
        assert_eq!(vi.mode, ViMode::Normal);
    }

    #[test]
    fn vi_movimientos_en_normal() {
        let (mut vi, mut t, mut c) = normal("hola mundo", 10);
        vi.key(&mut t, &mut c, tecla('0'));
        assert_eq!(c, 0);
        vi.key(&mut t, &mut c, tecla('w'));
        assert_eq!(c, 5);
        vi.key(&mut t, &mut c, tecla('$'));
        assert_eq!(c, 10);
        vi.key(&mut t, &mut c, tecla('h'));
        assert_eq!(c, 9);
        vi.key(&mut t, &mut c, tecla('l'));
        assert_eq!(c, 10);
        assert_eq!(t, "hola mundo");
    }

    #[test]
    fn vi_x_borra_bajo_el_cursor() {
        let (mut vi, mut t, mut c) = normal("hola mundo", 10);
        vi.key(&mut t, &mut c, tecla('0'));
        vi.key(&mut t, &mut c, tecla('w'));
        vi.key(&mut t, &mut c, tecla('x'));
        assert_eq!(t, "hola undo");
        vi.key(&mut t, &mut c, tecla('$'));
        assert_eq!(c, 9);
    }

    // El nombre exacto de la tarea lleva una `A` mayúscula (la tecla `A`): se permite el lint.
    #[test]
    #[allow(non_snake_case)]
    fn vi_i_a_y_A_pasan_a_insercion() {
        let (mut vi, mut t, mut c) = normal("hola", 2);
        vi.key(&mut t, &mut c, tecla('i'));
        assert_eq!(c, 2);
        assert_eq!(vi.mode, ViMode::Insert);

        let (mut vi, mut t, mut c) = normal("hola", 2);
        vi.key(&mut t, &mut c, tecla('a'));
        assert_eq!(c, 3);
        assert_eq!(vi.mode, ViMode::Insert);

        let (mut vi, mut t, mut c) = normal("hola", 2);
        vi.key(&mut t, &mut c, tecla('A'));
        assert_eq!(c, 4);
        assert_eq!(vi.mode, ViMode::Insert);
    }

    #[test]
    fn vi_o_abre_linea_debajo() {
        let (mut vi, mut t, mut c) = normal("uno\ndos", 1);
        vi.key(&mut t, &mut c, tecla('o'));
        assert_eq!(t, "uno\n\ndos");
        assert_eq!(c, 4);
        assert_eq!(vi.mode, ViMode::Insert);
    }

    #[test]
    fn vi_dd_borra_la_linea() {
        let (mut vi, mut t, mut c) = normal("uno\ndos\ntres", 5);
        vi.key(&mut t, &mut c, tecla('d'));
        vi.key(&mut t, &mut c, tecla('d'));
        assert_eq!(t, "uno\ntres");
        assert_eq!(c, 4);

        let (mut vi, mut t, mut c) = normal("uno\ndos", 5);
        vi.key(&mut t, &mut c, tecla('d'));
        vi.key(&mut t, &mut c, tecla('d'));
        assert_eq!(t, "uno");
        assert_eq!(c, 0);

        let (mut vi, mut t, mut c) = normal("solo", 0);
        vi.key(&mut t, &mut c, tecla('d'));
        vi.key(&mut t, &mut c, tecla('d'));
        assert_eq!(t, "");
        assert_eq!(c, 0);
    }

    #[test]
    fn vi_d_suelta_se_cancela() {
        let (mut vi, mut t, mut c) = normal("hola mundo", 0);
        vi.key(&mut t, &mut c, tecla('d'));
        vi.key(&mut t, &mut c, tecla('w'));
        assert_eq!(t, "hola mundo");
        assert_eq!(c, 5);
    }

    #[test]
    fn vi_intro_envia_y_control_pasa() {
        let (mut vi, mut t, mut c) = normal("hola", 0);
        let intro = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(vi.key(&mut t, &mut c, intro), ViOutcome::Submit);
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(vi.key(&mut t, &mut c, ctrl_c), ViOutcome::PassThrough);
    }
}
