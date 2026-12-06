//! Lectura de un `WorkspaceEdit` del LSP: convierte el JSON del servidor en ediciones por archivo
//! del proyecto y rechaza cualquier cambio que caiga fuera de la raíz. Solo lee; no escribe nada.
use crate::edits::TextEdit;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

/// Ediciones de un archivo del proyecto (ruta relativa con `/`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEdits {
    /// Ruta relativa a la raíz del proyecto, con `/`.
    pub path: String,
    /// Ediciones de texto de ese archivo.
    pub edits: Vec<TextEdit>,
}

/// Lee un `WorkspaceEdit`; error si toca algo fuera de `root`.
///
/// Usa `documentChanges` si existe y no está vacío; si no, `changes`. Los elementos sin
/// `textDocument` (crear o renombrar archivos) se ignoran. Devuelve los archivos ordenados por
/// ruta y sin los que no tienen ediciones. `Value::Null` da una lista vacía.
pub fn parse_workspace_edit(root: &Path, v: &Value) -> Result<Vec<FileEdits>, String> {
    if v.is_null() {
        return Ok(vec![]);
    }
    let mut entradas: Vec<(String, &Value)> = Vec::new();
    match v.get("documentChanges").and_then(Value::as_array) {
        Some(cambios) if !cambios.is_empty() => {
            for c in cambios {
                let uri = c
                    .get("textDocument")
                    .and_then(|t| t.get("uri"))
                    .and_then(Value::as_str);
                if let (Some(uri), Some(edits)) = (uri, c.get("edits")) {
                    entradas.push((uri.to_string(), edits));
                }
            }
        }
        _ => {
            if let Some(mapa) = v.get("changes").and_then(Value::as_object) {
                for (uri, edits) in mapa {
                    entradas.push((uri.clone(), edits));
                }
            }
        }
    }

    let mut archivos = Vec::new();
    for (uri, edits_json) in entradas {
        let ruta = crate::uri_to_path(&uri).ok_or_else(|| format!("URI no válida: {uri}"))?;
        let rel = crate::rel_path(root, &ruta);
        let sube = Path::new(&rel)
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir));
        if Path::new(&rel).is_absolute() || sube || rel.contains(':') {
            return Err(format!(
                "el cambio toca un archivo fuera del proyecto: {rel}"
            ));
        }
        let edits = crate::edits::parse_text_edits(edits_json);
        if edits.is_empty() {
            continue;
        }
        archivos.push(FileEdits { path: rel, edits });
    }
    archivos.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(archivos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Una edición LSP de una sola línea.
    fn edicion(texto: &str) -> Value {
        json!({
            "range": {"start": {"line": 0, "character": 3}, "end": {"line": 0, "character": 6}},
            "newText": texto
        })
    }

    #[test]
    fn lee_changes_de_dos_archivos() {
        let root = tempfile::tempdir().unwrap();
        let root_path = root.path().canonicalize().unwrap();
        let uri_b = crate::path_to_uri(&root_path.join("src/b.rs"));
        let uri_a = crate::path_to_uri(&root_path.join("src/a.rs"));
        let v = json!({"changes": {uri_b: [edicion("y")], uri_a: [edicion("x")]}});
        let res = parse_workspace_edit(&root_path, &v).unwrap();
        let rutas: Vec<&str> = res.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(rutas, vec!["src/a.rs", "src/b.rs"]);
        assert_eq!(res[0].edits[0].new_text, "x");
        assert_eq!(res[1].edits[0].new_text, "y");
    }

    #[test]
    fn lee_document_changes() {
        let root = tempfile::tempdir().unwrap();
        let root_path = root.path().canonicalize().unwrap();
        let uri = crate::path_to_uri(&root_path.join("src/a.rs"));
        let por_changes = json!({"changes": {uri.clone(): [edicion("suma")]}});
        let por_documento = json!({"documentChanges": [
            {"kind": "rename", "oldUri": uri, "newUri": uri},
            {"textDocument": {"uri": uri, "version": 1}, "edits": [edicion("suma")]}
        ]});
        let a = parse_workspace_edit(&root_path, &por_changes).unwrap();
        let b = parse_workspace_edit(&root_path, &por_documento).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn fuera_de_la_raiz_se_rechaza() {
        let root = tempfile::tempdir().unwrap();
        let otro = tempfile::tempdir().unwrap();
        let root_path = root.path().canonicalize().unwrap();
        let otro_path = otro.path().canonicalize().unwrap();
        let uri = crate::path_to_uri(&otro_path.join("a.rs"));
        let v = json!({"changes": {uri: [edicion("x")]}});
        let err = parse_workspace_edit(&root_path, &v).unwrap_err();
        assert!(err.contains("fuera del proyecto"), "{err}");
    }

    #[test]
    fn ruta_con_punto_punto_se_rechaza() {
        let root = tempfile::tempdir().unwrap();
        let root_path = root.path().canonicalize().unwrap();
        // Un archivo que no existe: la canonicalización no resuelve el `..`.
        let uri = format!(
            "{}/no_existe/../../fuera.rs",
            crate::path_to_uri(&root_path)
        );
        let v = json!({"changes": {uri: [edicion("x")]}});
        let err = parse_workspace_edit(&root_path, &v).unwrap_err();
        assert!(err.contains("fuera del proyecto"), "{err}");
    }

    #[test]
    fn null_da_vacio() {
        let root = tempfile::tempdir().unwrap();
        let res = parse_workspace_edit(root.path(), &Value::Null).unwrap();
        assert!(res.is_empty());
    }
}
