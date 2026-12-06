//! Edición de texto con cursor: funciones puras sobre un `String` (sin E/S ni estado).
//!
//! El cursor es un índice en BYTES que siempre cae en un límite de carácter y está entre 0 y
//! `text.len()`. Cada función lo corrige antes de usarlo, así que nunca entra en pánico.

/// Lleva el cursor al límite de carácter válido más cercano por debajo, dentro del texto.
fn ajustar(text: &str, cursor: usize) -> usize {
    let mut c = cursor.min(text.len());
    while !text.is_char_boundary(c) {
        c -= 1;
    }
    c
}

/// Límite de carácter anterior a `pos` (0 si ya está al principio).
fn anterior(text: &str, pos: usize) -> usize {
    text[..pos].char_indices().next_back().map_or(0, |(i, _)| i)
}

/// Límite de carácter posterior a `pos` (el propio `pos` si ya está al final).
fn siguiente(text: &str, pos: usize) -> usize {
    text[pos..]
        .chars()
        .next()
        .map_or(pos, |c| pos + c.len_utf8())
}

/// Principio de la línea que contiene `pos`.
fn inicio_linea(text: &str, pos: usize) -> usize {
    text[..pos].rfind('\n').map_or(0, |i| i + 1)
}

/// Final de la línea que contiene `pos` (la posición del `\n`, o el final del texto).
fn fin_linea(text: &str, pos: usize) -> usize {
    text[pos..].find('\n').map_or(text.len(), |i| pos + i)
}

/// Columna de `pos` en caracteres desde el principio de su línea.
fn columna_de(text: &str, pos: usize) -> usize {
    text[inicio_linea(text, pos)..pos].chars().count()
}

/// Posición de la columna `col` (en caracteres) dentro de la línea `ini..fin`, o `fin` si es más corta.
fn en_columna(text: &str, ini: usize, fin: usize, col: usize) -> usize {
    text[ini..fin]
        .char_indices()
        .nth(col)
        .map_or(fin, |(i, _)| ini + i)
}

/// Inicio de la palabra anterior a `pos`: primero salta los espacios y luego la palabra.
fn palabra_anterior(text: &str, pos: usize) -> usize {
    let sin_espacios = text[..pos].trim_end_matches(char::is_whitespace);
    sin_espacios
        .trim_end_matches(|c: char| !c.is_whitespace())
        .len()
}

/// Final de la palabra siguiente a `pos`: primero avanza la palabra y luego los espacios.
fn palabra_siguiente(text: &str, pos: usize) -> usize {
    let tras_palabra = text[pos..].trim_start_matches(|c: char| !c.is_whitespace());
    let tras_espacios = tras_palabra.trim_start_matches(char::is_whitespace);
    text.len() - tras_espacios.len()
}

/// Inserta un carácter en el cursor.
pub fn insert(text: &mut String, cursor: &mut usize, c: char) {
    let mut buf = [0u8; 4];
    insert_str(text, cursor, c.encode_utf8(&mut buf));
}

/// Inserta una cadena en el cursor.
pub fn insert_str(text: &mut String, cursor: &mut usize, s: &str) {
    let pos = ajustar(text, *cursor);
    text.insert_str(pos, s);
    *cursor = pos + s.len();
}

/// Borra el carácter anterior al cursor.
pub fn backspace(text: &mut String, cursor: &mut usize) {
    let fin = ajustar(text, *cursor);
    let ini = anterior(text, fin);
    text.replace_range(ini..fin, "");
    *cursor = ini;
}

/// Borra el carácter bajo el cursor.
pub fn delete(text: &mut String, cursor: &mut usize) {
    let ini = ajustar(text, *cursor);
    let fin = siguiente(text, ini);
    text.replace_range(ini..fin, "");
    *cursor = ini;
}

/// Mueve el cursor un carácter a la izquierda.
pub fn left(text: &str, cursor: &mut usize) {
    *cursor = anterior(text, ajustar(text, *cursor));
}

/// Mueve el cursor un carácter a la derecha.
pub fn right(text: &str, cursor: &mut usize) {
    *cursor = siguiente(text, ajustar(text, *cursor));
}

/// Principio de la línea del cursor.
pub fn home(text: &str, cursor: &mut usize) {
    *cursor = inicio_linea(text, ajustar(text, *cursor));
}

/// Final de la línea del cursor.
pub fn end(text: &str, cursor: &mut usize) {
    *cursor = fin_linea(text, ajustar(text, *cursor));
}

/// Línea anterior, a la misma columna (o al final de esa línea si es más corta).
/// Devuelve `false`, sin mover el cursor, si no hay línea anterior.
pub fn up(text: &str, cursor: &mut usize) -> bool {
    let pos = ajustar(text, *cursor);
    let ini = inicio_linea(text, pos);
    if ini == 0 {
        return false;
    }
    let col = columna_de(text, pos);
    // `ini - 1` es el `\n` que cierra la línea anterior.
    let fin_anterior = ini - 1;
    let ini_anterior = inicio_linea(text, fin_anterior);
    *cursor = en_columna(text, ini_anterior, fin_anterior, col);
    true
}

/// Línea siguiente, a la misma columna (o al final de esa línea si es más corta).
/// Devuelve `false`, sin mover el cursor, si no hay línea siguiente.
pub fn down(text: &str, cursor: &mut usize) -> bool {
    let pos = ajustar(text, *cursor);
    let fin = fin_linea(text, pos);
    if fin == text.len() {
        return false;
    }
    let col = columna_de(text, pos);
    let ini_siguiente = fin + 1;
    let fin_siguiente = fin_linea(text, ini_siguiente);
    *cursor = en_columna(text, ini_siguiente, fin_siguiente, col);
    true
}

/// Palabra anterior.
pub fn word_left(text: &str, cursor: &mut usize) {
    *cursor = palabra_anterior(text, ajustar(text, *cursor));
}

/// Palabra siguiente.
pub fn word_right(text: &str, cursor: &mut usize) {
    *cursor = palabra_siguiente(text, ajustar(text, *cursor));
}

/// Borra la palabra anterior al cursor.
pub fn delete_word_back(text: &mut String, cursor: &mut usize) {
    let fin = ajustar(text, *cursor);
    let ini = palabra_anterior(text, fin);
    text.replace_range(ini..fin, "");
    *cursor = ini;
}

/// Borra hasta el final de la línea (sin el `\n`).
pub fn kill_to_end(text: &mut String, cursor: &mut usize) {
    let ini = ajustar(text, *cursor);
    let fin = fin_linea(text, ini);
    text.replace_range(ini..fin, "");
    *cursor = ini;
}

/// Fila y columna (en caracteres) del cursor.
pub fn row_col(text: &str, cursor: usize) -> (usize, usize) {
    let pos = ajustar(text, cursor);
    (text[..pos].matches('\n').count(), columna_de(text, pos))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insertar_y_borrar_con_acentos() {
        let mut t = String::from("año");
        let mut c = t.len();
        backspace(&mut t, &mut c);
        assert_eq!(t, "añ");
        assert_eq!(c, 3);
        left(&t, &mut c);
        assert_eq!(c, 1);

        let mut t = String::from("hola mundo");
        let mut c = 4;
        insert(&mut t, &mut c, '!');
        assert_eq!(t, "hola! mundo");
        assert_eq!(c, 5);
    }

    #[test]
    fn inicio_y_fin_de_linea() {
        let t = "uno\ndos tres\nx";
        let mut c = 8;
        home(t, &mut c);
        assert_eq!(c, 4);
        end(t, &mut c);
        assert_eq!(c, 12);
    }

    #[test]
    fn arriba_y_abajo_conservan_la_columna() {
        let t = "uno\ndos tres\nx";
        let mut c = 8;
        assert!(up(t, &mut c));
        assert_eq!(c, 3);

        let mut c = 8;
        assert!(down(t, &mut c));
        assert_eq!(c, 14);

        let mut c = 2;
        assert!(!up(t, &mut c));
        assert_eq!(c, 2);
    }

    #[test]
    fn palabras_a_izquierda_y_derecha() {
        let t = "git  commit -m";
        let mut c = 14;
        word_left(t, &mut c);
        assert_eq!(c, 12);
        word_left(t, &mut c);
        assert_eq!(c, 5);

        let mut c = 0;
        word_right(t, &mut c);
        assert_eq!(c, 5);
    }

    #[test]
    fn borrar_palabra_y_hasta_fin_de_linea() {
        let mut t = String::from("git  commit -m");
        let mut c = 11;
        delete_word_back(&mut t, &mut c);
        assert_eq!(t, "git   -m");
        assert_eq!(c, 5);

        let mut t = String::from("a b\nc");
        let mut c = 1;
        kill_to_end(&mut t, &mut c);
        assert_eq!(t, "a\nc");
        assert_eq!(c, 1);
    }

    #[test]
    fn limites_no_fallan() {
        let mut t = String::from("ab");
        let mut c = 0;
        left(&t, &mut c);
        assert_eq!(c, 0);
        backspace(&mut t, &mut c);
        assert_eq!(t, "ab");
        assert_eq!(c, 0);

        let mut c = t.len();
        right(&t, &mut c);
        assert_eq!(c, 2);
        delete(&mut t, &mut c);
        assert_eq!(t, "ab");
        assert_eq!(c, 2);
    }

    #[test]
    fn fila_y_columna() {
        assert_eq!(row_col("uno\ndos", 6), (1, 2));
        assert_eq!(row_col("", 0), (0, 0));
    }
}
