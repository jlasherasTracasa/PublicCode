#![allow(dead_code)] // se usa en F8.23c
//! Exportación de conversaciones a Markdown y enmascarado de secretos y rutas (lógica pura, sin E/S).

use pcode_models::{Message, Role};

/// Longitud máxima de la salida de una tool en el Markdown.
const MAX_SALIDA: usize = 4000;

/// Palabras que, en el nombre de una variable, marcan un secreto.
const PISTAS: [&str; 5] = ["KEY", "TOKEN", "SECRET", "PASSWORD", "CLAVE"];

/// Longitud mínima de un valor para considerarlo secreto.
const MIN_SECRETO: usize = 8;

/// Valores del entorno que parecen secretos (por el nombre de la variable).
pub fn env_secrets(vars: impl Iterator<Item = (String, String)>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (nombre, valor) in vars {
        let mayus = nombre.to_uppercase();
        let parece = PISTAS.iter().any(|p| mayus.contains(p));
        if parece && valor.chars().count() >= MIN_SECRETO && !out.contains(&valor) {
            out.push(valor);
        }
    }
    out
}

/// Oculta los secretos (`•••`) y la carpeta personal (`~`).
pub fn mask(text: &str, home: Option<&str>, secrets: &[String]) -> String {
    let mut orden: Vec<&String> = secrets.iter().filter(|s| !s.is_empty()).collect();
    orden.sort_by_key(|s| std::cmp::Reverse(s.len()));
    let mut out = text.to_string();
    for s in orden {
        out = out.replace(s.as_str(), "•••");
    }
    if let Some(h) = home.filter(|h| !h.is_empty() && *h != "/") {
        out = out.replace(h, "~");
    }
    out
}

/// La conversación en Markdown, con las tools plegadas.
pub fn to_markdown(title: &str, model: &str, messages: &[Message]) -> String {
    let n = messages
        .iter()
        .filter(|m| matches!(m.role, Role::User | Role::Assistant))
        .count();
    let mut l: Vec<String> = vec![
        format!("# {title}"),
        String::new(),
        format!("_Modelo: {model} · {n} mensajes_"),
        String::new(),
    ];
    for m in messages {
        match m.role {
            Role::User => {
                l.push("## Usuario".into());
                l.push(String::new());
                l.push(m.content.clone());
                l.push(String::new());
            }
            Role::Assistant => {
                l.push("## Asistente".into());
                l.push(String::new());
                if !m.content.is_empty() {
                    l.push(m.content.clone());
                    l.push(String::new());
                }
                for call in &m.tool_calls {
                    l.push(format!("<details><summary>🔧 {}</summary>", call.name));
                    l.push(String::new());
                    l.push("````json".into());
                    l.push(
                        serde_json::to_string_pretty(&call.arguments)
                            .unwrap_or_else(|_| call.arguments.to_string()),
                    );
                    l.push("````".into());
                    l.push(String::new());
                    l.push("````".into());
                    l.push(salida_tool(messages, &call.id));
                    l.push("````".into());
                    l.push(String::new());
                    l.push("</details>".into());
                    l.push(String::new());
                }
            }
            Role::System | Role::Tool => {}
        }
    }
    l.join("\n")
}

/// Salida de la tool con ese id, recortada a `MAX_SALIDA` caracteres.
fn salida_tool(messages: &[Message], call_id: &str) -> String {
    let salida = messages
        .iter()
        .find(|m| m.role == Role::Tool && m.tool_call_id.as_deref() == Some(call_id));
    match salida {
        Some(m) if !m.content.is_empty() => {
            if m.content.chars().count() > MAX_SALIDA {
                let corto: String = m.content.chars().take(MAX_SALIDA).collect();
                format!("{corto}\n[… recortado]")
            } else {
                m.content.clone()
            }
        }
        _ => "(sin salida)".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcode_models::ToolCall;
    use serde_json::json;

    /// Conversación del ejemplo de la tarea.
    fn conversacion() -> Vec<Message> {
        let mut asistente = Message::assistant("");
        asistente.tool_calls.push(ToolCall {
            id: "1".into(),
            name: "escribir".into(),
            arguments: json!({"path": "a.txt"}),
        });
        vec![
            Message::system("sistema"),
            Message::user("crea a.txt"),
            asistente,
            Message::tool_result("1", "escrito"),
            Message::assistant("creado a.txt"),
        ]
    }

    #[test]
    fn markdown_con_tools() {
        let esperado = r##"# crea a.txt

_Modelo: m · 3 mensajes_

## Usuario

crea a.txt

## Asistente

<details><summary>🔧 escribir</summary>

````json
{
  "path": "a.txt"
}
````

````
escrito
````

</details>

## Asistente

creado a.txt"##;
        let md = to_markdown("crea a.txt", "m", &conversacion());
        assert_eq!(md, format!("{esperado}\n"));
    }

    #[test]
    fn markdown_salida_larga_se_recorta() {
        let mut asistente = Message::assistant("");
        asistente.tool_calls.push(ToolCall {
            id: "9".into(),
            name: "leer".into(),
            arguments: json!({}),
        });
        let mensajes = vec![asistente, Message::tool_result("9", "x".repeat(5000))];
        let md = to_markdown("t", "m", &mensajes);
        assert!(md.contains(&format!("{}\n[… recortado]", "x".repeat(4000))));
        assert!(!md.contains(&"x".repeat(4001)));
    }

    #[test]
    fn markdown_tool_sin_resultado() {
        let mut asistente = Message::assistant("");
        asistente.tool_calls.push(ToolCall {
            id: "7".into(),
            name: "leer".into(),
            arguments: json!({}),
        });
        let md = to_markdown("t", "m", &[asistente]);
        assert!(md.contains("(sin salida)"));
    }

    #[test]
    fn oculta_claves_del_entorno() {
        let vars = vec![
            (
                "OPENAI_API_KEY".to_string(),
                "sk-secreto-12345678".to_string(),
            ),
            ("HOME".to_string(), "/home/ana".to_string()),
            ("MI_TOKEN".to_string(), "corto".to_string()),
        ];
        let secretos = env_secrets(vars.into_iter());
        assert_eq!(secretos, vec!["sk-secreto-12345678".to_string()]);
        assert_eq!(
            mask(
                "clave sk-secreto-12345678 en /home/ana/p",
                Some("/home/ana"),
                &secretos
            ),
            "clave ••• en ~/p"
        );
    }

    #[test]
    fn mask_no_toca_la_raiz() {
        assert_eq!(mask("en /x/y", Some("/"), &[]), "en /x/y");
        assert_eq!(mask("en /x/y", Some(""), &[]), "en /x/y");
    }
}
