//! Aplica al proyecto las ediciones que devuelve el LSP (por ejemplo, de un renombrado), en dos
//! pasadas: primero calcula el texto nuevo de todos los archivos y solo después escribe. Así no
//! deja el proyecto a medias. Con `dry_run` solo simula.
use crate::workspace::WsResult;
use pcode_lsp::workspace_edit::FileEdits;
use std::path::Path;

/// Resumen de lo que cambia en un archivo.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct EditSummary {
    /// Ruta relativa a la raíz del proyecto.
    pub path: String,
    /// Número de ediciones que se aplican a ese archivo.
    pub edits: usize,
}

/// Aplica (o simula, con `dry_run`) las ediciones. O se escriben todos los archivos o ninguno.
///
/// Pasada a): lee cada archivo con `workspace::read` (rechaza rutas fuera de `root`) y calcula el
/// texto nuevo; si algo falla, devuelve el error sin escribir nada. Pasada b): solo si todo fue
/// bien y `dry_run` es `false`, escribe cada archivo con `workspace::write`.
pub fn apply_file_edits(
    root: &Path,
    files: &[FileEdits],
    dry_run: bool,
) -> WsResult<Vec<EditSummary>> {
    let mut nuevos: Vec<(String, String)> = Vec::with_capacity(files.len());
    let mut resumen: Vec<EditSummary> = Vec::with_capacity(files.len());
    for f in files {
        let contenido = crate::workspace::read(root, &f.path)?;
        if contenido.binary {
            return Err(format!("{}: archivo binario", f.path));
        }
        let texto = pcode_lsp::edits::apply_edits(&contenido.content, &f.edits)
            .map_err(|e| format!("{}: {e}", f.path))?;
        nuevos.push((f.path.clone(), texto));
        resumen.push(EditSummary {
            path: f.path.clone(),
            edits: f.edits.len(),
        });
    }
    if !dry_run {
        for (ruta, texto) in &nuevos {
            crate::workspace::write(root, ruta, texto)?;
        }
    }
    Ok(resumen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcode_lsp::edits::TextEdit;

    /// Una edición de una sola línea entre dos columnas.
    fn cambio(linea: u32, desde: u32, hasta: u32, texto: &str) -> TextEdit {
        TextEdit {
            line: linea,
            character: desde,
            end_line: linea,
            end_character: hasta,
            new_text: texto.to_string(),
        }
    }

    /// Dos archivos del proyecto: `a.rs` y `b.rs`, con `doble` a sustituir por `triple`.
    fn proyecto() -> (tempfile::TempDir, Vec<FileEdits>) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.rs"), "fn doble() {}\n").unwrap();
        std::fs::write(dir.path().join("b.rs"), "doble();\n").unwrap();
        let files = vec![
            FileEdits {
                path: "a.rs".to_string(),
                edits: vec![cambio(0, 3, 8, "triple")],
            },
            FileEdits {
                path: "b.rs".to_string(),
                edits: vec![cambio(0, 0, 5, "triple")],
            },
        ];
        (dir, files)
    }

    #[test]
    fn simulacro_no_escribe() {
        let (dir, files) = proyecto();
        let res = apply_file_edits(dir.path(), &files, true).unwrap();
        assert_eq!(
            res,
            vec![
                EditSummary {
                    path: "a.rs".to_string(),
                    edits: 1
                },
                EditSummary {
                    path: "b.rs".to_string(),
                    edits: 1
                },
            ]
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.rs")).unwrap(),
            "fn doble() {}\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("b.rs")).unwrap(),
            "doble();\n"
        );
    }

    #[test]
    fn aplica_en_varios_archivos() {
        let (dir, files) = proyecto();
        let res = apply_file_edits(dir.path(), &files, false).unwrap();
        assert_eq!(res.len(), 2);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.rs")).unwrap(),
            "fn triple() {}\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("b.rs")).unwrap(),
            "triple();\n"
        );
    }

    #[test]
    fn ruta_fuera_de_la_raiz_se_rechaza() {
        let (dir, _) = proyecto();
        let files = vec![
            FileEdits {
                path: "a.rs".to_string(),
                edits: vec![cambio(0, 3, 8, "triple")],
            },
            FileEdits {
                path: "../x.rs".to_string(),
                edits: vec![cambio(0, 0, 1, "y")],
            },
        ];
        assert!(apply_file_edits(dir.path(), &files, false).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.rs")).unwrap(),
            "fn doble() {}\n"
        );
    }

    #[test]
    fn si_un_archivo_falla_no_se_escribe_ninguno() {
        let (dir, _) = proyecto();
        let files = vec![
            FileEdits {
                path: "a.rs".to_string(),
                edits: vec![cambio(0, 3, 8, "triple")],
            },
            // Dos ediciones solapadas en el mismo archivo: falla la pasada a).
            FileEdits {
                path: "b.rs".to_string(),
                edits: vec![cambio(0, 0, 5, "x"), cambio(0, 2, 4, "y")],
            },
        ];
        assert!(apply_file_edits(dir.path(), &files, false).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.rs")).unwrap(),
            "fn doble() {}\n"
        );
    }
}
