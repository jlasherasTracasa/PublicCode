//! Completado en línea: prompt para el modelo y limpieza de su respuesta. Lógica pura, sin E/S.

/// Líneas de contexto antes y después del cursor, y máximo de líneas de la propuesta.
pub const MAX_BEFORE: usize = 60;
pub const MAX_AFTER: usize = 20;
pub const MAX_LINES: usize = 8;

/// Parte el texto en la posición del cursor (unidades UTF-16). Devuelve `None` si el
/// desplazamiento pasa del final o cae en medio de un carácter.
pub fn split_at_utf16(content: &str, offset: usize) -> Option<(&str, &str)> {
    let mut acc = 0usize;
    for (i, c) in content.char_indices() {
        if acc == offset {
            return Some((&content[..i], &content[i..]));
        }
        acc += c.len_utf16();
    }
    if acc == offset {
        Some((content, ""))
    } else {
        None
    }
}

/// Prompt para pedir al modelo lo que falta en el cursor.
pub fn inline_prompt(path: &str, before: &str, after: &str) -> String {
    let parts: Vec<&str> = before.split('\n').collect();
    let start = parts.len().saturating_sub(MAX_BEFORE);
    let before_cut = parts[start..].join("\n");
    let after_cut: String = after
        .split('\n')
        .take(MAX_AFTER)
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "Completa el código en el punto marcado con <CURSOR>. Responde SOLO con el texto que falta (como mucho 8 líneas), sin explicaciones, sin repetir lo ya escrito y sin bloques de código.\n\
         Archivo: {path}\n\
         <ANTES>\n\
         {before_cut}<CURSOR>\n\
         </ANTES>\n\
         <DESPUES>\n\
         {after_cut}\n\
         </DESPUES>"
    )
}

/// Deja la respuesta del modelo lista para insertar tras el cursor.
pub fn clean_completion(raw: &str, before: &str) -> String {
    // a) y b) quitar espacios finales y las cercas de código.
    let mut lines: Vec<&str> = raw.trim_end().split('\n').collect();
    if lines.first().is_some_and(|l| l.starts_with("```")) {
        lines.remove(0);
    }
    if lines.last().is_some_and(|l| l.trim() == "```") {
        lines.pop();
    }
    let mut text = lines.join("\n");

    // c) quitar las marcas del cursor que el modelo haya repetido.
    text = text.replace("<CURSOR>", "");

    // d) quitar el solape con lo que ya hay en la línea actual.
    let linea = before.rsplit('\n').next().unwrap_or("");
    let solape = linea
        .char_indices()
        .map(|(i, _)| &linea[i..])
        .find(|s| s.chars().count() >= 3 && text.starts_with(s));
    if let Some(s) = solape {
        text = text[s.len()..].to_string();
    }

    // e) como mucho MAX_LINES líneas.
    let text: String = text.lines().take(MAX_LINES).collect::<Vec<_>>().join("\n");

    // f) solo espacios significa nada que insertar.
    if text.trim().is_empty() {
        String::new()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parte_por_unidades_utf16() {
        assert_eq!(split_at_utf16("ñ😀x", 3), Some(("ñ😀", "x")));
        assert_eq!(split_at_utf16("ñ😀x", 2), None);
        assert_eq!(split_at_utf16("ab", 9), None);
    }

    #[test]
    fn prompt_recorta_el_contexto() {
        let before: String = (1..=100)
            .map(|i| format!("linea {i:03}"))
            .collect::<Vec<_>>()
            .join("\n");
        let after: String = (1..=50)
            .map(|i| format!("linea {i:03}"))
            .collect::<Vec<_>>()
            .join("\n");
        let p = inline_prompt("src/a.rs", &before, &after);
        assert!(p.contains("linea 041"));
        assert!(!p.contains("linea 040"));
        assert!(p.contains("linea 020"));
        assert!(!p.contains("linea 021"));
    }

    #[test]
    fn prompt_lleva_ruta_y_marca() {
        let p = inline_prompt("src/a.rs", "fn f() {\n    let x = 1;", "}\n");
        assert!(p.contains("Archivo: src/a.rs"));
        assert!(p.contains("let x = 1;<CURSOR>"));
    }

    #[test]
    fn limpia_cercas_de_codigo() {
        let r = clean_completion("```rust\nlet x = 5;\n```\n", "fn f() {\n    ");
        assert_eq!(r, "let x = 5;");
    }

    #[test]
    fn quita_el_solape_con_la_linea_actual() {
        let r = clean_completion("let total = a + b;", "    let total = ");
        assert_eq!(r, "a + b;");
    }

    #[test]
    fn limita_las_lineas() {
        let raw: String = (1..=20)
            .map(|i| format!("l{i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let r = clean_completion(&raw, "");
        assert_eq!(r.lines().count(), MAX_LINES);
    }

    #[test]
    fn respuesta_en_blanco_es_vacia() {
        assert_eq!(clean_completion("   \n\n", "x"), "");
    }
}
