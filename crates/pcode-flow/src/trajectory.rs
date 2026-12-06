//! Puntuación estructural de trayectorias: foco, convergencia, redundancia y alineación de una
//! transcripción, en una sola pasada y sin llamar a ningún modelo.

use std::collections::{HashMap, HashSet};

use pcode_backends::TranscriptItem;

/// Partes de la puntuación de una trayectoria (cada una en [0, 1]; más alto es mejor).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TqsParts {
    /// Fracción de rutas leídas que después se editan o se citan en un texto posterior.
    pub focus: f32,
    /// Estabilidad: 1 menos la fracción de errores que caen en la segunda mitad de los resultados.
    pub convergence: f32,
    /// Ausencia de repeticiones: 1 menos la fracción de llamadas idénticas a una anterior.
    pub redundancy: f32,
    /// Fracción de llamadas precedidas de un texto que menciona la tool o su objetivo.
    pub alignment: f32,
}

/// Puntuación estructural de una trayectoria: (media, partes).
pub fn tqs(transcript: &[TranscriptItem]) -> (f32, TqsParts) {
    let parts = TqsParts {
        focus: focus(transcript),
        convergence: convergence(transcript),
        redundancy: redundancy(transcript),
        alignment: alignment(transcript),
    };
    let total = (parts.focus + parts.convergence + parts.redundancy + parts.alignment) / 4.0;
    (total, parts)
}

/// Ruta de una llamada (`input["path"]`), si es una cadena.
fn path_of(input: &serde_json::Value) -> Option<&str> {
    input.get("path").and_then(serde_json::Value::as_str)
}

/// Foco: de las rutas leídas distintas, fracción que después se edita o se cita en un texto.
fn focus(transcript: &[TranscriptItem]) -> f32 {
    // Primera posición de lectura de cada ruta distinta.
    let reads = transcript
        .iter()
        .enumerate()
        .filter_map(|(i, item)| match item {
            TranscriptItem::ToolCall { name, input } if name == "leer" => {
                path_of(input).map(|p| (p, i))
            }
            _ => None,
        });
    let mut first_read: HashMap<&str, usize> = HashMap::new();
    for (path, i) in reads {
        first_read.entry(path).or_insert(i);
    }
    if first_read.is_empty() {
        return 1.0;
    }
    let mut focused = 0usize;
    for (&path, &read_at) in &first_read {
        let used_later = transcript.iter().skip(read_at + 1).any(|item| match item {
            TranscriptItem::ToolCall { name, input } => {
                (name == "escribir" || name == "editar") && path_of(input) == Some(path)
            }
            TranscriptItem::Text(t) => t.contains(path),
            TranscriptItem::ToolResult { .. } => false,
        });
        if used_later {
            focused += 1;
        }
    }
    focused as f32 / first_read.len() as f32
}

/// Convergencia: 1 menos la fracción de errores que aparecen en la segunda mitad de los resultados.
fn convergence(transcript: &[TranscriptItem]) -> f32 {
    let results: Vec<bool> = transcript
        .iter()
        .filter_map(|item| match item {
            TranscriptItem::ToolResult { is_error, .. } => Some(*is_error),
            _ => None,
        })
        .collect();
    let total_errors = results.iter().filter(|e| **e).count();
    if total_errors == 0 {
        return 1.0;
    }
    // La segunda mitad son los últimos `n - n/2` resultados.
    let second_half_errors = results[results.len() / 2..].iter().filter(|e| **e).count();
    1.0 - second_half_errors as f32 / total_errors as f32
}

/// Redundancia: 1 menos la fracción de llamadas idénticas (nombre y entrada) a una anterior.
fn redundancy(transcript: &[TranscriptItem]) -> f32 {
    let mut seen: HashSet<(&str, String)> = HashSet::new();
    let mut calls = 0usize;
    let mut repeated = 0usize;
    for item in transcript {
        if let TranscriptItem::ToolCall { name, input } = item {
            calls += 1;
            if !seen.insert((name.as_str(), input.to_string())) {
                repeated += 1;
            }
        }
    }
    if calls == 0 {
        return 1.0;
    }
    1.0 - repeated as f32 / calls as f32
}

/// Alineación: fracción de llamadas precedidas de un texto que las menciona.
fn alignment(transcript: &[TranscriptItem]) -> f32 {
    let mut counted = 0usize;
    let mut aligned = 0usize;
    for pair in transcript.windows(2) {
        if let [
            TranscriptItem::Text(text),
            TranscriptItem::ToolCall { name, input },
        ] = pair
        {
            counted += 1;
            if mentions(text, name, input) {
                aligned += 1;
            }
        }
    }
    if counted == 0 {
        return 1.0;
    }
    aligned as f32 / counted as f32
}

/// Indica si el texto menciona la tool, el nombre de archivo de su ruta o la primera palabra de su orden.
fn mentions(text: &str, name: &str, input: &serde_json::Value) -> bool {
    if !name.is_empty() && text.contains(name) {
        return true;
    }
    let by_file = path_of(input)
        .and_then(|p| p.rsplit('/').next())
        .is_some_and(|file| !file.is_empty() && text.contains(file));
    if by_file {
        return true;
    }
    input
        .get("command")
        .and_then(serde_json::Value::as_str)
        .and_then(|c| c.split_whitespace().next())
        .is_some_and(|word| text.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn call(name: &str, input: serde_json::Value) -> TranscriptItem {
        TranscriptItem::ToolCall {
            name: name.to_string(),
            input,
        }
    }

    fn ok() -> TranscriptItem {
        TranscriptItem::ToolResult {
            output: String::new(),
            is_error: false,
        }
    }

    fn err() -> TranscriptItem {
        TranscriptItem::ToolResult {
            output: "fallo".to_string(),
            is_error: true,
        }
    }

    fn text(s: &str) -> TranscriptItem {
        TranscriptItem::Text(s.to_string())
    }

    fn aprox(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn tqs_trayectoria_enfocada_alta() {
        let transcript = vec![
            text("Leo src/a.rs"),
            call("leer", json!({"path": "src/a.rs"})),
            ok(),
            text("Edito a.rs"),
            call(
                "editar",
                json!({"path": "src/a.rs", "old": "x", "new": "y"}),
            ),
            ok(),
        ];
        let (total, parts) = tqs(&transcript);
        assert!(aprox(total, 1.0), "total {total}");
        assert!(aprox(parts.focus, 1.0), "{parts:?}");
        assert!(aprox(parts.convergence, 1.0), "{parts:?}");
        assert!(aprox(parts.redundancy, 1.0), "{parts:?}");
        assert!(aprox(parts.alignment, 1.0), "{parts:?}");
    }

    #[test]
    fn tqs_redundante_baja() {
        let transcript = vec![
            call("leer", json!({"path": "x"})),
            ok(),
            call("leer", json!({"path": "x"})),
            err(),
        ];
        let (total, parts) = tqs(&transcript);
        assert!(aprox(parts.redundancy, 0.5), "{parts:?}");
        assert!(aprox(parts.focus, 0.0), "{parts:?}");
        assert!(aprox(parts.convergence, 0.0), "{parts:?}");
        assert!(aprox(total, 0.375), "total {total}");
    }

    #[test]
    fn tqs_vacia_es_uno() {
        let (total, parts) = tqs(&[]);
        assert!(aprox(total, 1.0), "total {total}");
        assert!(aprox(parts.focus, 1.0), "{parts:?}");
        assert!(aprox(parts.convergence, 1.0), "{parts:?}");
        assert!(aprox(parts.redundancy, 1.0), "{parts:?}");
        assert!(aprox(parts.alignment, 1.0), "{parts:?}");
    }

    #[test]
    fn tqs_errores_al_principio_convergen() {
        // Cuatro resultados: los dos primeros fallan, la segunda mitad (los dos últimos) va bien.
        let transcript = vec![err(), err(), ok(), ok()];
        let (_, parts) = tqs(&transcript);
        assert!(aprox(parts.convergence, 1.0), "{parts:?}");
        // Solo el primer error está en la primera mitad: convergencia perfecta.
        let transcript = vec![err(), ok(), ok(), ok()];
        let (_, parts) = tqs(&transcript);
        assert!(aprox(parts.convergence, 1.0), "{parts:?}");
    }

    #[test]
    fn tqs_alineacion_parcial() {
        let transcript = vec![
            text("Miro src/a.rs"),
            call("leer", json!({"path": "src/a.rs"})),
            ok(),
            text("Ahora hago algo"),
            call("buscar", json!({"query": "x"})),
            ok(),
        ];
        let (_, parts) = tqs(&transcript);
        assert!(aprox(parts.alignment, 0.5), "{parts:?}");
    }

    #[test]
    fn tqs_partes_en_rango() {
        let transcript: Vec<TranscriptItem> = (0..20)
            .map(|i| match i % 4 {
                0 => text(&format!("Leo f{i}.rs")),
                1 => call("leer", json!({"path": format!("f{}.rs", i - 1)})),
                2 => ok(),
                _ => err(),
            })
            .collect();
        let (total, parts) = tqs(&transcript);
        for value in [
            total,
            parts.focus,
            parts.convergence,
            parts.redundancy,
            parts.alignment,
        ] {
            assert!(
                (0.0..=1.0).contains(&value),
                "fuera de rango: {value} en {parts:?}"
            );
        }
    }
}
