//! Autocompletado del LSP: lee la respuesta de `textDocument/completion` y la convierte en
//! propuestas listas para el editor. Es lógica pura, sin E/S ni red.
use serde::Serialize;
use serde_json::Value;

/// Máximo de propuestas que se devuelven al editor.
pub const MAX_ITEMS: usize = 200;

/// Una propuesta de autocompletado lista para el editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionItem {
    /// Texto que se muestra en la lista.
    pub label: String,
    /// Tipo de propuesta (`function`, `variable`, `keyword`…).
    pub kind: String,
    /// Información adicional (firma, tipo…); vacía si el servidor no la da.
    pub detail: String,
    /// Texto que se inserta al aceptar la propuesta, sin marcadores de snippet.
    pub insert_text: String,
    /// Columnas UTF-16 de la línea del cursor que se sustituyen (None = solo la palabra ya escrita).
    pub replace_start: Option<u32>,
    /// Columna UTF-16 final del rango que se sustituye (None = solo la palabra ya escrita).
    pub replace_end: Option<u32>,
    /// Clave de orden que da el servidor (si no, la etiqueta).
    pub sort_text: String,
}

/// Nombre del tipo de propuesta a partir del número del LSP.
pub fn kind_name(kind: u64) -> &'static str {
    match kind {
        2 => "method",
        3 => "function",
        4 => "constructor",
        5 => "field",
        6 => "variable",
        7 => "class",
        8 => "interface",
        9 => "module",
        10 => "property",
        13 => "enum",
        14 => "keyword",
        15 => "snippet",
        21 => "constant",
        22 => "struct",
        _ => "text",
    }
}

/// Quita los marcadores de snippet (`$0`, `${1:nombre}`).
pub fn strip_snippet(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && chars.get(i + 1) == Some(&'$') {
            // `\$` es un dólar literal.
            out.push('$');
            i += 2;
        } else if c == '$' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit()) {
            // `$N`: tabulador sin texto.
            i += 1;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
        } else if c == '$' && chars.get(i + 1) == Some(&'{') {
            let mut j = i + 2;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            let has_digits = j > i + 2;
            if has_digits && chars.get(j) == Some(&':') {
                // `${N:texto}`: se conserva el texto.
                let mut k = j + 1;
                while k < chars.len() && chars[k] != '}' {
                    out.push(chars[k]);
                    k += 1;
                }
                i = k + 1;
            } else if has_digits && chars.get(j) == Some(&'}') {
                // `${N}`: sin texto.
                i = j + 1;
            } else {
                out.push(c);
                i += 1;
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Columnas `(inicio, fin)` de un `range` (o `replace`) de un `textEdit`, solo si está en una línea.
fn columnas_del_rango(te: &Value) -> Option<(u32, u32)> {
    let rango = te.get("range").or_else(|| te.get("replace"))?;
    let inicio = &rango["start"];
    let fin = &rango["end"];
    if inicio["line"].as_u64()? != fin["line"].as_u64()? {
        return None;
    }
    Some((
        inicio["character"].as_u64()? as u32,
        fin["character"].as_u64()? as u32,
    ))
}

/// Convierte un item JSON del LSP; `None` si no tiene `label`.
fn parse_item(item: &Value) -> Option<CompletionItem> {
    let label = item.get("label")?.as_str()?.to_string();
    let detail = item
        .get("detail")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let kind = item
        .get("kind")
        .and_then(Value::as_u64)
        .map(kind_name)
        .unwrap_or("text")
        .to_string();
    let sort_text = item
        .get("sortText")
        .and_then(Value::as_str)
        .unwrap_or(&label)
        .to_string();
    let text_edit = item.get("textEdit");
    let texto = text_edit
        .and_then(|te| te.get("newText"))
        .and_then(Value::as_str)
        .or_else(|| item.get("insertText").and_then(Value::as_str))
        .unwrap_or(&label);
    let insert_text = if item.get("insertTextFormat").and_then(Value::as_u64) == Some(2) {
        strip_snippet(texto)
    } else {
        texto.to_string()
    };
    let (replace_start, replace_end) = match text_edit.and_then(columnas_del_rango) {
        Some((inicio, fin)) => (Some(inicio), Some(fin)),
        None => (None, None),
    };
    Some(CompletionItem {
        label,
        kind,
        detail,
        insert_text,
        replace_start,
        replace_end,
        sort_text,
    })
}

/// Lee la respuesta del servidor (array, `{items}` o `null`).
pub fn parse_completion(v: &Value) -> Vec<CompletionItem> {
    let lista: &[Value] = match v {
        Value::Array(a) => a,
        Value::Object(_) => v
            .get("items")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]),
        _ => &[],
    };
    let mut items: Vec<CompletionItem> = lista.iter().filter_map(parse_item).collect();
    // `sort_by` es estable: los empates conservan el orden del servidor.
    items.sort_by(|a, b| a.sort_text.cmp(&b.sort_text));
    items.truncate(MAX_ITEMS);
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lee_un_array_y_un_objeto_con_items() {
        let item = json!({"label": "doble", "kind": 3, "detail": "fn(u32) -> u32"});
        let como_array = parse_completion(&json!([item.clone()]));
        let como_objeto = parse_completion(&json!({"items": [item]}));
        assert_eq!(como_array.len(), 1);
        assert_eq!(como_array, como_objeto);
    }

    #[test]
    fn respeta_text_edit() {
        let v = json!([{
            "label": "doble",
            "textEdit": {
                "range": {
                    "start": {"line": 2, "character": 4},
                    "end": {"line": 2, "character": 7}
                },
                "newText": "doble"
            }
        }]);
        let items = parse_completion(&v);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].replace_start, Some(4));
        assert_eq!(items[0].replace_end, Some(7));
        assert_eq!(items[0].insert_text, "doble");
    }

    #[test]
    fn quita_marcadores_de_snippet() {
        assert_eq!(strip_snippet("doble(${1:x})$0"), "doble(x)");
        assert_eq!(strip_snippet("\\$a"), "$a");
        assert_eq!(strip_snippet("f(${2})"), "f()");
        assert_eq!(strip_snippet("sin marcas"), "sin marcas");
    }

    #[test]
    fn ordena_por_sort_text_y_limita() {
        let v: Vec<Value> = (0..300)
            .map(|i| json!({"label": format!("item{i}"), "sortText": format!("{:04}", 300 - i)}))
            .collect();
        let items = parse_completion(&Value::Array(v));
        assert_eq!(items.len(), 200);
        // El de sortText menor es el último creado (i = 299, sortText "0001").
        assert_eq!(items[0].label, "item299");
    }

    #[test]
    fn null_da_vacio() {
        assert!(parse_completion(&Value::Null).is_empty());
    }

    #[test]
    fn kind_desconocido_es_text() {
        assert_eq!(kind_name(3), "function");
        assert_eq!(kind_name(999), "text");
    }

    #[test]
    fn ejemplo_de_la_tarea() {
        let v = json!({"items": [{
            "label": "doble", "kind": 3, "detail": "fn(u32) -> u32",
            "insertText": "doble($1)", "insertTextFormat": 2
        }]});
        assert_eq!(
            parse_completion(&v),
            vec![CompletionItem {
                label: "doble".into(),
                kind: "function".into(),
                detail: "fn(u32) -> u32".into(),
                insert_text: "doble()".into(),
                replace_start: None,
                replace_end: None,
                sort_text: "doble".into(),
            }]
        );
    }
}
