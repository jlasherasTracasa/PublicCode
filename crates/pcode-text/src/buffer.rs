//! Texto en cuerda con versión e índices (tarea F13.01).

use ropey::Rope;

/// Posición en el texto: línea y columna, empezando en 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    /// Número de línea, desde 0.
    pub line: usize,
    /// Columna dentro de la línea, en caracteres (o en unidades UTF-16 en las conversiones UTF-16).
    pub col: usize,
}

/// Fin de línea que usa el archivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    /// Salto de línea `\n`.
    Lf,
    /// Salto de línea `\r\n`.
    CrLf,
}

/// Texto del editor en una cuerda, con versión.
#[derive(Debug, Clone)]
pub struct Buffer {
    rope: Rope,
    version: u64,
    line_ending: LineEnding,
}

impl Buffer {
    /// Crea un buffer con `text`; el fin de línea es `\r\n` si el primer salto del texto lo es, si no `\n`.
    pub fn new(text: &str) -> Buffer {
        let crlf = match text.find(['\r', '\n']) {
            Some(i) => text[i..].starts_with("\r\n"),
            None => false,
        };
        let line_ending = if crlf {
            LineEnding::CrLf
        } else {
            LineEnding::Lf
        };
        Buffer {
            rope: Rope::from_str(text),
            version: 0,
            line_ending,
        }
    }

    /// Devuelve el texto completo tal cual está guardado.
    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    /// Devuelve la versión: sube en 1 cada vez que el texto cambia.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Devuelve el fin de línea detectado al crear el buffer.
    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    /// Devuelve el número de caracteres del texto.
    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    /// Devuelve el número de líneas (un texto que acaba en salto tiene una línea vacía al final; "" tiene 1).
    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }

    /// Devuelve la línea `line` sin su salto (`\r\n`, `\n` o `\r`); fuera de rango, cadena vacía.
    pub fn line(&self, line: usize) -> String {
        if line >= self.len_lines() {
            return String::new();
        }
        self.line_text(line)
    }

    /// Devuelve los caracteres de `start` a `end` (recortados al texto); vacía si `start >= end`.
    pub fn slice(&self, start: usize, end: usize) -> String {
        let len = self.len_chars();
        let start = start.min(len);
        let end = end.min(len);
        if start >= end {
            return String::new();
        }
        self.rope.slice(start..end).to_string()
    }

    /// Inserta `text` en la posición de carácter `at` (recortada al final); no hace nada si `text` está vacío.
    pub fn insert(&mut self, at: usize, text: &str) {
        if text.is_empty() {
            return;
        }
        let at = at.min(self.len_chars());
        self.rope.insert(at, text);
        self.version += 1;
    }

    /// Borra los caracteres de `start` a `end` (recortados al texto); no hace nada si `start >= end`.
    pub fn remove(&mut self, start: usize, end: usize) {
        let len = self.len_chars();
        let start = start.min(len);
        let end = end.min(len);
        if start >= end {
            return;
        }
        self.rope.remove(start..end);
        self.version += 1;
    }

    /// Convierte un índice de carácter en línea y columna (en caracteres).
    pub fn char_to_pos(&self, ch: usize) -> Pos {
        let ch = ch.min(self.len_chars());
        let line = self.rope.char_to_line(ch);
        Pos {
            line,
            col: ch - self.rope.line_to_char(line),
        }
    }

    /// Convierte línea y columna (en caracteres) en índice de carácter, recortando a la línea y a su final sin salto.
    pub fn pos_to_char(&self, pos: Pos) -> usize {
        let line = pos.line.min(self.len_lines() - 1);
        let start = self.rope.line_to_char(line);
        let content = self.line_text(line).chars().count();
        start + pos.col.min(content)
    }

    /// Convierte un índice de carácter en línea y columna en unidades UTF-16.
    pub fn char_to_utf16_pos(&self, ch: usize) -> Pos {
        let pos = self.char_to_pos(ch);
        let start = self.rope.line_to_char(pos.line);
        let col = self
            .rope
            .slice(start..start + pos.col)
            .chars()
            .map(|c| c.len_utf16())
            .sum();
        Pos {
            line: pos.line,
            col,
        }
    }

    /// Convierte línea y columna en unidades UTF-16 en índice de carácter; una columna dentro de un par sustituto
    /// se redondea al carácter siguiente.
    pub fn utf16_pos_to_char(&self, pos: Pos) -> usize {
        let line = pos.line.min(self.len_lines() - 1);
        let start = self.rope.line_to_char(line);
        let mut units = 0usize;
        let mut idx = 0usize;
        for c in self.line_text(line).chars() {
            if units >= pos.col {
                break;
            }
            units += c.len_utf16();
            idx += 1;
        }
        start + idx
    }

    /// Convierte un índice de carácter en índice de byte (recortado al texto).
    pub fn char_to_byte(&self, ch: usize) -> usize {
        self.rope.char_to_byte(ch.min(self.len_chars()))
    }

    /// Convierte un índice de byte en índice de carácter (recortado al texto).
    pub fn byte_to_char(&self, byte: usize) -> usize {
        self.rope.byte_to_char(byte.min(self.rope.len_bytes()))
    }

    /// Texto de la línea `line` sin su salto; la línea debe existir.
    fn line_text(&self, line: usize) -> String {
        self.rope
            .line(line)
            .to_string()
            .trim_end_matches(['\r', '\n'])
            .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_crlf_se_conserva() {
        let b = Buffer::new("a\r\nb");
        assert_eq!(b.line_ending(), LineEnding::CrLf);
        assert_eq!(b.text(), "a\r\nb");
        assert_eq!(b.line(0), "a");
    }

    #[test]
    fn buffer_insertar_y_borrar_sube_version() {
        let mut b = Buffer::new("abc");
        assert_eq!(b.version(), 0);
        b.insert(1, "x");
        assert_eq!(b.version(), 1);
        b.insert(0, "");
        assert_eq!(b.version(), 1);
        b.remove(2, 2);
        assert_eq!(b.version(), 1);
        b.remove(0, 1);
        assert_eq!(b.version(), 2);
        assert_eq!(b.text(), "xbc");
    }

    #[test]
    fn buffer_linea_sin_salto() {
        let b = Buffer::new("a\nb\r\nc\rd");
        assert_eq!(b.len_lines(), 4);
        assert_eq!(b.line(0), "a");
        assert_eq!(b.line(1), "b");
        assert_eq!(b.line(2), "c");
        assert_eq!(b.line(3), "d");
        assert_eq!(b.line(4), "");
        assert_eq!(b.line(99), "");
    }

    #[test]
    fn buffer_posiciones_ida_y_vuelta() {
        let b = Buffer::new("ñandú\njamón\ncañón");
        for c in 0..b.len_chars() {
            assert_eq!(b.pos_to_char(b.char_to_pos(c)), c, "carácter {c}");
        }
    }

    #[test]
    fn buffer_utf16_cuenta_emoji_como_dos() {
        let b = Buffer::new("a😀b");
        assert_eq!(b.char_to_utf16_pos(2), Pos { line: 0, col: 3 });
        assert_eq!(b.utf16_pos_to_char(Pos { line: 0, col: 3 }), 2);
        // La columna 2 cae dentro del par sustituto: se redondea al carácter siguiente.
        assert_eq!(b.utf16_pos_to_char(Pos { line: 0, col: 2 }), 2);
    }

    #[test]
    fn buffer_recorta_fuera_de_rango() {
        let mut b = Buffer::new("abc");
        b.insert(1000, "Z");
        assert_eq!(b.text(), "abcZ");
        b.remove(5, 1000);
        assert_eq!(b.text(), "abcZ");
        b.remove(1, 1000);
        assert_eq!(b.text(), "a");
        assert_eq!(b.slice(0, usize::MAX), "a");
        assert_eq!(
            b.pos_to_char(Pos {
                line: usize::MAX,
                col: usize::MAX
            }),
            1
        );
        assert_eq!(b.char_to_pos(usize::MAX), Pos { line: 0, col: 1 });
    }

    #[test]
    fn buffer_bytes_y_caracteres() {
        let b = Buffer::new("ñx");
        assert_eq!(b.char_to_byte(1), 2);
        assert_eq!(b.byte_to_char(2), 1);
    }
}
