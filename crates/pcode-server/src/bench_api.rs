//! Resumen de los resultados del banco (`bench/resultados/*.jsonl`) por backend.

use crate::workspace::WsResult;
use std::path::Path;

/// Resumen de una ejecución del banco.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendSummary {
    /// Nombre del backend, sacado del nombre del archivo.
    pub backend: String,
    /// Nombre del archivo de resultados.
    pub file: String,
    /// Número de tareas (líneas JSON válidas).
    pub tasks: u32,
    /// Tareas aceptadas a la primera.
    pub ok_first: u32,
    /// Tareas aceptadas al final.
    pub ok_final: u32,
    /// Suma de tokens de todas las tareas.
    pub tokens: u64,
    /// Suma de milisegundos de todas las tareas.
    pub ms: u64,
}

/// Saca el nombre del backend de un archivo `<fecha>-<backend>.jsonl`.
///
/// Quita la extensión `.jsonl` y, si el nombre empieza por una fecha `AAAA-MM-DD-`, devuelve lo que sigue.
pub fn backend_of(file_name: &str) -> String {
    let stem = file_name.strip_suffix(".jsonl").unwrap_or(file_name);
    if is_date_prefix(stem) {
        stem[11..].to_string()
    } else {
        stem.to_string()
    }
}

/// Indica si `s` empieza por una fecha con la forma `AAAA-MM-DD-`.
fn is_date_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 11
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit)
        && b[10] == b'-'
}

/// Resume el contenido JSONL de una ejecución; las líneas que no son JSON válido se ignoran.
pub fn summarize(file_name: &str, jsonl: &str) -> BackendSummary {
    let mut tasks: u32 = 0;
    let mut ok_first: u32 = 0;
    let mut ok_final: u32 = 0;
    let mut tokens: u64 = 0;
    let mut ms: u64 = 0;
    for line in jsonl.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        tasks = tasks.saturating_add(1);
        if v["ok_primera"].as_bool().unwrap_or(false) {
            ok_first = ok_first.saturating_add(1);
        }
        if v["ok_final"].as_bool().unwrap_or(false) {
            ok_final = ok_final.saturating_add(1);
        }
        tokens = tokens.saturating_add(v["tokens"].as_u64().unwrap_or(0));
        ms = ms.saturating_add(v["ms"].as_u64().unwrap_or(0));
    }
    BackendSummary {
        backend: backend_of(file_name),
        file: file_name.to_string(),
        tasks,
        ok_first,
        ok_final,
        tokens,
        ms,
    }
}

/// Un resumen por archivo de `bench/resultados/*.jsonl`, ordenados por nombre.
///
/// Si el directorio no existe devuelve una lista vacía.
pub fn summary(root: &Path) -> WsResult<Vec<BackendSummary>> {
    let dir = root.join("bench").join("resultados");
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(format!("no se puede listar bench/resultados: {e}")),
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl") && e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
        .iter()
        .map(|name| {
            let text = std::fs::read_to_string(dir.join(name))
                .map_err(|e| format!("no se puede leer {name}: {e}"))?;
            Ok(summarize(name, &text))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EJEMPLO: &str = "{\"id\":\"F1.01\",\"ok_primera\":true,\"ok_final\":true,\"tokens\":1200,\"ms\":900}\n{\"id\":\"F1.02\",\"ok_primera\":false,\"ok_final\":true,\"tokens\":800,\"ms\":100}\nno es json\n";

    #[test]
    fn backend_del_nombre_del_archivo() {
        assert_eq!(backend_of("2026-11-01-claude-code.jsonl"), "claude-code");
        assert_eq!(backend_of("prueba.jsonl"), "prueba");
    }

    #[test]
    fn resume_un_archivo() {
        let s = summarize("2026-11-01-glm.jsonl", EJEMPLO);
        assert_eq!(
            s,
            BackendSummary {
                backend: "glm".into(),
                file: "2026-11-01-glm.jsonl".into(),
                tasks: 2,
                ok_first: 1,
                ok_final: 2,
                tokens: 2000,
                ms: 1000,
            }
        );
    }

    #[test]
    fn ignora_lineas_que_no_son_json() {
        let s = summarize("2026-11-01-glm.jsonl", "no es json\n\n");
        assert_eq!(s.tasks, 0);
        assert_eq!(summarize("x.jsonl", EJEMPLO).tasks, 2);
    }

    #[test]
    fn sin_directorio_de_resultados() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(summary(d.path()), Ok(vec![]));
    }

    #[test]
    fn un_resumen_por_archivo_ordenado() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("bench").join("resultados");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("2026-11-02-opencode.jsonl"), EJEMPLO).unwrap();
        std::fs::write(dir.join("2026-11-01-claude-code.jsonl"), EJEMPLO).unwrap();
        let v = summary(d.path()).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].file, "2026-11-01-claude-code.jsonl");
        assert_eq!(v[0].backend, "claude-code");
        assert_eq!(v[1].file, "2026-11-02-opencode.jsonl");
        assert_eq!(v[1].backend, "opencode");
    }
}
