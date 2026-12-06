//! Ediciones de texto del LSP (formateo, cambios de workspace): lectura del JSON del servidor y
//! aplicación sobre un texto. Las posiciones van en unidades UTF-16; aquí se convierten a bytes.
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Una edición de texto del LSP (posiciones desde 0, columnas en UTF-16).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextEdit {
    /// Línea de inicio (desde 0).
    pub line: u32,
    /// Columna de inicio en unidades UTF-16 (desde 0).
    pub character: u32,
    /// Línea de fin (desde 0).
    pub end_line: u32,
    /// Columna de fin en unidades UTF-16 (desde 0).
    pub end_character: u32,
    /// Texto que sustituye al rango.
    pub new_text: String,
}

/// Lee el array de `TextEdit` que devuelve el servidor. Un elemento incompleto se ignora.
pub fn parse_text_edits(v: &Value) -> Vec<TextEdit> {
    let Some(items) = v.as_array() else {
        return vec![];
    };
    items
        .iter()
        .filter_map(|e| {
            let start = e.get("range")?.get("start")?;
            let end = e.get("range")?.get("end")?;
            Some(TextEdit {
                line: campo_u32(start, "line")?,
                character: campo_u32(start, "character")?,
                end_line: campo_u32(end, "line")?,
                end_character: campo_u32(end, "character")?,
                new_text: e.get("newText")?.as_str()?.to_string(),
            })
        })
        .collect()
}

/// Lee un campo numérico que cabe en `u32`.
fn campo_u32(v: &Value, nombre: &str) -> Option<u32> {
    u32::try_from(v.get(nombre)?.as_u64()?).ok()
}

/// Desplazamiento en bytes de una posición LSP.
///
/// Si la línea no existe devuelve `text.len()`; si la columna pasa del final de la línea,
/// devuelve el final de esa línea (antes del `\n`).
pub fn offset_of(text: &str, line: u32, character: u32) -> usize {
    let mut inicio_linea = 0usize;
    for (n, segmento) in text.split('\n').enumerate() {
        if n as u64 == u64::from(line) {
            let mut unidades = 0u32;
            for (b, c) in segmento.char_indices() {
                if unidades >= character {
                    return inicio_linea + b;
                }
                unidades += c.len_utf16() as u32;
            }
            return inicio_linea + segmento.len();
        }
        inicio_linea += segmento.len() + 1;
    }
    text.len()
}

/// Aplica las ediciones; error si se solapan.
///
/// Las ediciones pueden venir en cualquier orden. Todas las posiciones se calculan sobre el
/// texto original antes de aplicar ninguna.
pub fn apply_edits(text: &str, edits: &[TextEdit]) -> Result<String, String> {
    let mut rangos: Vec<(usize, usize, &str)> = edits
        .iter()
        .map(|e| {
            let inicio = offset_of(text, e.line, e.character);
            let fin = offset_of(text, e.end_line, e.end_character);
            (inicio, fin, e.new_text.as_str())
        })
        .collect();
    if rangos.iter().any(|(inicio, fin, _)| fin < inicio) {
        return Err("ediciones solapadas".to_string());
    }
    rangos.sort_by_key(|(inicio, fin, _)| (*inicio, *fin));
    if rangos.windows(2).any(|par| par[1].0 < par[0].1) {
        return Err("ediciones solapadas".to_string());
    }
    let mut resultado = text.to_string();
    for (inicio, fin, nuevo) in rangos.iter().rev() {
        resultado.replace_range(*inicio..*fin, nuevo);
    }
    Ok(resultado)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parsea_ediciones_del_servidor() {
        let v = json!([
            {"range": {"start": {"line": 0, "character": 1}, "end": {"line": 0, "character": 2}},
             "newText": "x"},
            {"range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 0}}}
        ]);
        let ediciones = parse_text_edits(&v);
        assert_eq!(
            ediciones,
            vec![TextEdit {
                line: 0,
                character: 1,
                end_line: 0,
                end_character: 2,
                new_text: "x".to_string(),
            }]
        );
    }

    #[test]
    fn parsea_null_como_vacio() {
        assert!(parse_text_edits(&Value::Null).is_empty());
    }

    #[test]
    fn desplazamiento_utf16_con_emoji() {
        assert_eq!(offset_of("ñ😀x", 0, 3), 6);
    }

    #[test]
    fn columna_mas_alla_del_final_se_recorta() {
        assert_eq!(offset_of("ab\ncd", 0, 99), 2);
    }

    #[test]
    fn aplica_varias_ediciones_en_cualquier_orden() {
        let texto = "let a=1;\nlet  b=2;\nlet  c=3;\n";
        let ediciones = vec![
            TextEdit {
                line: 2,
                character: 3,
                end_line: 2,
                end_character: 5,
                new_text: " ".to_string(),
            },
            TextEdit {
                line: 1,
                character: 3,
                end_line: 1,
                end_character: 5,
                new_text: " ".to_string(),
            },
        ];
        assert_eq!(
            apply_edits(texto, &ediciones),
            Ok("let a=1;\nlet b=2;\nlet c=3;\n".to_string())
        );
    }

    #[test]
    fn ediciones_solapadas_se_rechazan() {
        let texto = "abcdef";
        let ediciones = vec![
            TextEdit {
                line: 0,
                character: 0,
                end_line: 0,
                end_character: 4,
                new_text: "X".to_string(),
            },
            TextEdit {
                line: 0,
                character: 2,
                end_line: 0,
                end_character: 5,
                new_text: "Y".to_string(),
            },
        ];
        assert_eq!(
            apply_edits(texto, &ediciones),
            Err("ediciones solapadas".to_string())
        );
    }
}
