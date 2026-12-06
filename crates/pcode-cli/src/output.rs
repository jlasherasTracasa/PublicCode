#![allow(dead_code)] // se usa en F5.06b

//! Formatos de salida de `pcode run`: construye valores JSON sin hacer E/S.

use pcode_core::{AgentEvent, FileChange, RunReport};
use serde_json::{Value, json};

/// Tamaño máximo del contenido de un resultado de tool en la salida JSON.
const MAX_CONTENIDO: usize = 8000;

/// Formato de salida de `pcode run`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunFormat {
    /// Texto legible para personas.
    Text,
    /// Un único objeto JSON al final.
    Json,
    /// Un objeto JSON por evento y, al final, el resumen.
    StreamJson,
}

impl RunFormat {
    /// `texto`, `json` o `stream-json`.
    pub fn parse(s: &str) -> Result<RunFormat, String> {
        match s {
            "texto" => Ok(RunFormat::Text),
            "json" => Ok(RunFormat::Json),
            "stream-json" => Ok(RunFormat::StreamJson),
            otro => Err(format!(
                "formato desconocido «{otro}»: usa texto, json o stream-json"
            )),
        }
    }
}

/// Un evento del agente como objeto JSON (una línea de `stream-json`).
pub fn event_json(e: &AgentEvent) -> Value {
    match e {
        AgentEvent::TextDelta(t) => json!({"tipo": "delta", "texto": t}),
        AgentEvent::Text(t) => json!({"tipo": "texto", "texto": t}),
        AgentEvent::Info(t) => json!({"tipo": "info", "texto": t}),
        AgentEvent::ToolCall { name, arguments } => {
            json!({"tipo": "tool", "nombre": name, "argumentos": arguments})
        }
        AgentEvent::ToolResult {
            name,
            is_error,
            content,
        } => {
            let cut: String = content.chars().take(MAX_CONTENIDO).collect();
            json!({"tipo": "resultado", "nombre": name, "error": is_error, "contenido": cut})
        }
    }
}

/// Objeto final de `pcode run --formato json` (y última línea de `stream-json`).
pub fn summary_json(
    label: &str,
    code: i32,
    text: &str,
    report: &RunReport,
    changes: &[FileChange],
) -> Value {
    let cambios: Vec<Value> = changes
        .iter()
        .map(|f| {
            json!({
                "ruta": f.path,
                "mas": f.added,
                "menos": f.removed,
                "creado": f.created,
                "borrado": f.deleted,
            })
        })
        .collect();
    json!({
        "tipo": "fin",
        "resultado": label,
        "codigo": code,
        "texto": text,
        "pasos": report.steps,
        "uso": {
            "entrada": report.usage.input_tokens,
            "salida": report.usage.output_tokens,
            "cache": report.usage.cached_input_tokens,
        },
        "cambios": cambios,
        "salida_acepta": report.acceptance_output,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcode_core::Outcome;
    use pcode_models::Usage;

    fn informe(acepta: Option<&str>) -> RunReport {
        RunReport {
            outcome: Outcome::Done {
                final_message: "listo".into(),
            },
            usage: Usage {
                input_tokens: 3,
                output_tokens: 2,
                cached_input_tokens: 0,
            },
            steps: 2,
            transcript: Vec::new(),
            acceptance_output: acepta.map(str::to_string),
        }
    }

    #[test]
    fn parse_acepta_los_tres_formatos() {
        assert_eq!(RunFormat::parse("texto"), Ok(RunFormat::Text));
        assert_eq!(RunFormat::parse("json"), Ok(RunFormat::Json));
        assert_eq!(RunFormat::parse("stream-json"), Ok(RunFormat::StreamJson));
        let err = RunFormat::parse("xml").unwrap_err();
        assert!(err.contains("formato desconocido"), "{err}");
    }

    #[test]
    fn evento_tool_y_resultado_recortado() {
        let tool = AgentEvent::ToolCall {
            name: "bash".into(),
            arguments: json!({"command": "ls"}),
        };
        assert_eq!(
            event_json(&tool),
            json!({"tipo": "tool", "nombre": "bash", "argumentos": {"command": "ls"}})
        );

        let largo = AgentEvent::ToolResult {
            name: "bash".into(),
            is_error: false,
            content: "x".repeat(9000),
        };
        let v = event_json(&largo);
        assert_eq!(v["tipo"], "resultado");
        assert_eq!(v["error"], false);
        assert_eq!(v["contenido"].as_str().unwrap().chars().count(), 8000);
    }

    #[test]
    fn resumen_tiene_todos_los_campos() {
        let v = summary_json("hecho", 0, "listo", &informe(None), &[]);
        assert_eq!(
            v,
            json!({"tipo":"fin","resultado":"hecho","codigo":0,"texto":"listo","pasos":2,
                   "uso":{"entrada":3,"salida":2,"cache":0},"cambios":[],"salida_acepta":null})
        );
    }

    #[test]
    fn resumen_incluye_cambios_y_salida_de_acepta() {
        let cambio = FileChange {
            path: "src/lib.rs".into(),
            added: 4,
            removed: 1,
            created: true,
            deleted: false,
        };
        let v = summary_json("hecho", 0, "listo", &informe(Some("ok")), &[cambio]);
        assert_eq!(v["cambios"][0]["ruta"], "src/lib.rs");
        assert_eq!(v["cambios"][0]["mas"], 4);
        assert_eq!(v["cambios"][0]["menos"], 1);
        assert_eq!(v["cambios"][0]["creado"], true);
        assert_eq!(v["cambios"][0]["borrado"], false);
        assert_eq!(v["salida_acepta"], "ok");
    }
}
