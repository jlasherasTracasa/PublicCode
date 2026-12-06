//! Exportación de conversaciones a Markdown y enmascarado de secretos y rutas (lógica pura, sin E/S).

use pcode_models::{Message, Role};
use pcode_store::Store;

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

/// Estilo en línea de la página HTML: tema oscuro y tema claro con `prefers-color-scheme`.
const ESTILO_HTML: &str = r##"
body { background: #0b1220; color: #d3e3fd; font-family: system-ui, sans-serif; max-width: 52rem; margin: 2rem auto; padding: 0 1rem; }
h1, h2, summary { color: #8ab4f8; }
.meta { opacity: 0.8; }
pre { white-space: pre-wrap; overflow-wrap: anywhere; background: #182b46; padding: 0.75rem; border-radius: 6px; }
.msg { margin-bottom: 1.5rem; }
@media (prefers-color-scheme: light) {
  body { background: #ffffff; color: #041e49; }
  h1, h2, summary { color: #0b57d0; }
  pre { background: #eaf2fd; }
}
"##;

/// Escapa texto para meterlo en HTML.
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// La conversación como una página HTML que no carga nada de fuera.
pub fn to_html(title: &str, model: &str, messages: &[Message]) -> String {
    let n = messages
        .iter()
        .filter(|m| matches!(m.role, Role::User | Role::Assistant))
        .count();
    let mut h = String::new();
    h.push_str("<!doctype html>\n<html lang=\"es\">\n<head>\n<meta charset=\"utf-8\">\n");
    h.push_str(&format!("<title>{}</title>\n", escape_html(title)));
    h.push_str(&format!("<style>{ESTILO_HTML}</style>\n"));
    h.push_str("</head>\n<body>\n");
    h.push_str(&format!("<h1>{}</h1>\n", escape_html(title)));
    h.push_str(&format!(
        "<p class=\"meta\">Modelo: {} · {n} mensajes</p>\n",
        escape_html(model)
    ));
    for m in messages {
        match m.role {
            Role::User => {
                h.push_str("<section class=\"msg user\"><h2>Usuario</h2>");
                h.push_str(&format!("<pre>{}</pre>", escape_html(&m.content)));
                h.push_str("</section>\n");
            }
            Role::Assistant => {
                h.push_str("<section class=\"msg assistant\"><h2>Asistente</h2>");
                if !m.content.is_empty() {
                    h.push_str(&format!("<pre>{}</pre>", escape_html(&m.content)));
                }
                for call in &m.tool_calls {
                    let args = serde_json::to_string_pretty(&call.arguments)
                        .unwrap_or_else(|_| call.arguments.to_string());
                    h.push_str(&format!(
                        "<details class=\"tool\"><summary>🔧 {}</summary><pre>{}</pre><pre>{}</pre></details>",
                        escape_html(&call.name),
                        escape_html(&args),
                        escape_html(&salida_tool(messages, &call.id)),
                    ));
                }
                h.push_str("</section>\n");
            }
            Role::System | Role::Tool => {}
        }
    }
    h.push_str("</body>\n</html>\n");
    h
}

/// Argumentos de `pcode exportar`.
#[derive(Debug, clap::Args)]
pub struct ExportArgs {
    /// Número de sesión (por defecto, la última de este proyecto).
    pub session: Option<i64>,
    /// `md` (por defecto) o `html`.
    #[arg(long = "formato", default_value = "md")]
    pub format: String,
    /// Archivo de salida (por defecto, la salida estándar).
    #[arg(long = "salida")]
    pub output: Option<std::path::PathBuf>,
}

/// Ejecuta `pcode exportar` y devuelve el código de salida.
pub fn export(a: ExportArgs) -> anyhow::Result<i32> {
    let cwd = std::env::current_dir()?;
    let store = Store::open(&cwd.join(".pcode/pcode.db"))?;
    let sesiones = store.sessions(u32::MAX)?;
    let elegida = match a.session {
        Some(id) => sesiones.into_iter().find(|s| s.id == id),
        None => sesiones.into_iter().next(),
    };
    let Some(row) = elegida else {
        match a.session {
            Some(id) => eprintln!("no existe la sesión {id}"),
            None => eprintln!("no hay ninguna sesión guardada en este proyecto"),
        }
        return Ok(2);
    };
    let msgs: Vec<Message> = store
        .events(row.id)?
        .into_iter()
        .filter(|e| e.kind == "mensaje")
        .filter_map(|e| serde_json::from_value::<Message>(e.payload).ok())
        .collect();
    let texto = match a.format.as_str() {
        "md" => to_markdown(&row.task, &row.model, &msgs),
        "html" => to_html(&row.task, &row.model, &msgs),
        otro => anyhow::bail!("formato desconocido «{otro}»: usa md o html"),
    };
    let home = std::env::var("HOME").ok();
    let mut secretos = env_secrets(std::env::vars());
    if a.format == "html" {
        // En HTML el texto ya va escapado: se ocultan también las claves en su forma escapada.
        let escapados: Vec<String> = secretos.iter().map(|s| escape_html(s)).collect();
        secretos.extend(escapados);
    }
    let texto = mask(&texto, home.as_deref(), &secretos);
    match a.output {
        Some(ruta) => {
            std::fs::write(&ruta, texto)?;
            eprintln!("exportado a {}", ruta.display());
        }
        None => println!("{texto}"),
    }
    Ok(0)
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

    #[test]
    fn html_escapa_el_contenido() {
        assert_eq!(
            escape_html("a < b && \"c\""),
            "a &lt; b &amp;&amp; &quot;c&quot;"
        );
        let html = to_html("t", "m", &[Message::user("<script>alert(1)</script>")]);
        assert!(html.contains("<pre>&lt;script&gt;alert(1)&lt;/script&gt;</pre>"));
        assert!(!html.contains("<script"));
    }

    #[test]
    fn html_sin_recursos_externos() {
        let html = to_html("crea a.txt", "m", &conversacion());
        assert!(!html.contains("<link"));
        assert!(!html.contains("<script"));
        assert!(!html.contains("<img"));
        assert!(!html.contains("http"));
    }

    #[test]
    fn html_es_un_documento_completo() {
        let html = to_html("crea a.txt", "m", &conversacion());
        assert!(html.starts_with("<!doctype html>"));
        assert!(html.contains("<meta charset=\"utf-8\">"));
        assert_eq!(html.matches("<style>").count(), 1);
        assert!(html.trim_end().ends_with("</html>"));
    }

    #[test]
    fn html_tools_plegadas() {
        let html = to_html("crea a.txt", "m", &conversacion());
        assert!(html.contains("<details class=\"tool\"><summary>🔧 escribir</summary>"));
        assert!(html.contains("escrito"));
    }
}
