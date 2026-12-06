//! Reemplazo en el proyecto, línea a línea, con vista previa (F8.54a). Lógica pura, sin E/S.
//!
//! La búsqueda se construye igual que en `workspace::search`: texto literal o regex,
//! sin distinguir mayúsculas salvo que se pida.

/// Líneas de vista previa que se devuelven por archivo como mucho.
pub const MAX_PREVIEW_LINES: usize = 20;

/// Longitud máxima, en caracteres, de `before` y `after` en la vista previa.
const MAX_PREVIEW_CHARS: usize = 240;

/// Una línea antes y después del reemplazo.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ReplaceLine {
    /// Número de línea, desde 1.
    pub line: u32,
    /// Texto original de la línea, recortado.
    pub before: String,
    /// Texto de la línea tras el reemplazo, recortado.
    pub after: String,
}

/// Expresión de búsqueda (texto literal o regex).
///
/// Devuelve `Err` si la consulta está vacía o la expresión no es válida.
pub fn build_regex(
    query: &str,
    is_regex: bool,
    case_sensitive: bool,
) -> Result<regex::Regex, String> {
    if query.is_empty() {
        return Err("búsqueda vacía".into());
    }
    let pat = if is_regex {
        query.to_string()
    } else {
        regex::escape(query)
    };
    regex::RegexBuilder::new(&pat)
        .case_insensitive(!case_sensitive)
        .size_limit(1 << 20)
        .build()
        .map_err(|e| format!("expresión inválida: {e}"))
}

/// Reemplaza en `text`: (texto nuevo, número de coincidencias, líneas cambiadas) o `None` si no hay ninguna.
///
/// Con `expand` `true`, `replacement` admite `$1` y `${nombre}`; con `false` se escribe tal cual.
/// Los finales de línea (`\n` o `\r\n`) se conservan. La vista previa tiene como mucho
/// `MAX_PREVIEW_LINES` líneas, pero el total cuenta todas.
pub fn replace_text(
    re: &regex::Regex,
    text: &str,
    replacement: &str,
    expand: bool,
) -> Option<(String, u32, Vec<ReplaceLine>)> {
    let mut out = String::with_capacity(text.len());
    let mut total: u32 = 0;
    let mut lines: Vec<ReplaceLine> = Vec::new();
    for (idx, chunk) in text.split_inclusive('\n').enumerate() {
        let body_len = if chunk.ends_with("\r\n") {
            chunk.len() - 2
        } else if chunk.ends_with('\n') {
            chunk.len() - 1
        } else {
            chunk.len()
        };
        let (body, ending) = chunk.split_at(body_len);
        let n = re.find_iter(body).count();
        if n == 0 {
            out.push_str(chunk);
            continue;
        }
        total = total.saturating_add(u32::try_from(n).unwrap_or(u32::MAX));
        let new_body = if expand {
            re.replace_all(body, replacement).into_owned()
        } else {
            re.replace_all(body, regex::NoExpand(replacement))
                .into_owned()
        };
        if lines.len() < MAX_PREVIEW_LINES {
            lines.push(ReplaceLine {
                line: u32::try_from(idx + 1).unwrap_or(u32::MAX),
                before: recortar(body),
                after: recortar(&new_body),
            });
        }
        out.push_str(&new_body);
        out.push_str(ending);
    }
    if total == 0 {
        return None;
    }
    Some((out, total, lines))
}

/// Recorta espacios y limita la longitud a `MAX_PREVIEW_CHARS` caracteres.
fn recortar(s: &str) -> String {
    s.trim().chars().take(MAX_PREVIEW_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texto_literal_sin_distinguir_mayusculas() {
        let re = build_regex("foo", false, false).unwrap();
        let (nuevo, total, lineas) =
            replace_text(&re, "a foo\r\nb\nFoo foo\n", "bar", false).unwrap();
        assert_eq!(nuevo, "a bar\r\nb\nbar bar\n");
        assert_eq!(total, 3);
        assert_eq!(
            lineas,
            vec![
                ReplaceLine {
                    line: 1,
                    before: "a foo".into(),
                    after: "a bar".into()
                },
                ReplaceLine {
                    line: 3,
                    before: "Foo foo".into(),
                    after: "bar bar".into()
                },
            ]
        );
    }

    #[test]
    fn texto_sin_coincidencias_es_none() {
        let re = build_regex("foo", false, false).unwrap();
        assert!(replace_text(&re, "nada\n", "bar", false).is_none());
    }

    #[test]
    fn texto_regex_con_grupos() {
        let re = build_regex(r"(\w+)@(\w+)", true, true).unwrap();
        let (nuevo, total, _) = replace_text(&re, "ana@casa", "$2@$1", true).unwrap();
        assert_eq!(nuevo, "casa@ana");
        assert_eq!(total, 1);
    }

    #[test]
    fn texto_reemplazo_literal_no_expande() {
        let re = build_regex(r"(\w+)@(\w+)", true, true).unwrap();
        let (nuevo, total, _) = replace_text(&re, "ana@casa", "$2@$1", false).unwrap();
        assert_eq!(nuevo, "$2@$1");
        assert_eq!(total, 1);
    }

    #[test]
    fn texto_distingue_mayusculas_si_se_pide() {
        let re = build_regex("foo", false, true).unwrap();
        assert!(replace_text(&re, "Foo\n", "bar", false).is_none());
    }

    #[test]
    fn texto_busqueda_vacia_o_invalida() {
        assert_eq!(build_regex("", false, false).unwrap_err(), "búsqueda vacía");
        match build_regex("(", true, false) {
            Err(e) => assert!(e.starts_with("expresión inválida: "), "{e}"),
            Ok(_) => panic!("la expresión '(' debería ser inválida"),
        }
    }

    #[test]
    fn texto_vista_previa_limitada() {
        let re = build_regex("foo", false, true).unwrap();
        let texto = "foo\n".repeat(30);
        let (_, total, lineas) = replace_text(&re, &texto, "bar", false).unwrap();
        assert_eq!(total, 30);
        assert_eq!(lineas.len(), MAX_PREVIEW_LINES);
    }
}
