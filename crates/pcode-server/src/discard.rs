//! Descarte de cambios sin preparar: un archivo entero o un solo trozo del diff.
//!
//! Nunca se borra un archivo sin versionar: esos casos devuelven un error para que el usuario
//! los elimine desde el explorador.

use crate::workspace::WsResult;
use std::path::Path;
use std::process::{Command, Stdio};

/// Descarta los cambios sin preparar de un archivo versionado.
///
/// El archivo queda como está en el índice, así que lo ya preparado con `git add` no se pierde.
/// Un archivo sin versionar devuelve un error y no se toca.
pub fn discard_file(root: &Path, rel: &str) -> WsResult<()> {
    crate::workspace::safe_path(root, rel)?;
    if crate::workspace::git(root, &["ls-files", "--error-unmatch", "--", rel]).is_err() {
        return Err("archivo nuevo sin versionar: bórralo desde el explorador".into());
    }
    crate::workspace::git(root, &["checkout", "--", rel])?;
    Ok(())
}

/// Descarta solo el trozo `index` (desde 0) del diff sin preparar de un archivo.
///
/// Devuelve un error si el trozo ya no existe en el diff actual.
pub fn discard_hunk(root: &Path, rel: &str, index: usize) -> WsResult<()> {
    let diff = crate::workspace::git_diff(root, Some(rel), false)?;
    let patch = crate::hunks::hunk_patch(&diff, index)
        .ok_or_else(|| "ese trozo ya no existe: refresca el diff".to_string())?;
    git_apply_reverse(root, &patch)
}

/// Aplica un parche al revés (`git apply --reverse`).
///
/// El parche entra por la entrada estándar de git, así que nunca forma parte de los argumentos.
fn git_apply_reverse(root: &Path, patch: &str) -> WsResult<()> {
    use std::io::Write;

    let mut child = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["apply", "--reverse", "--whitespace=nowarn", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("no se pudo ejecutar git: {e}"))?;
    {
        let mut entrada = child
            .stdin
            .take()
            .ok_or_else(|| "git no expone su entrada".to_string())?;
        entrada
            .write_all(patch.as_bytes())
            .map_err(|e| format!("no se pudo escribir el parche: {e}"))?;
    }
    let salida = child
        .wait_with_output()
        .map_err(|e| format!("no se pudo esperar a git: {e}"))?;
    if salida.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&salida.stderr).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Repo git temporal con `a.txt` de 12 líneas confirmado.
    fn repo() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        let g = |a: &[&str]| {
            assert!(
                Command::new("git")
                    .arg("-C")
                    .arg(r)
                    .args(a)
                    .output()
                    .unwrap()
                    .status
                    .success(),
                "{a:?}"
            );
        };
        g(&["init", "-q"]);
        g(&["config", "user.email", "t@t"]);
        g(&["config", "user.name", "t"]);
        g(&["config", "commit.gpgsign", "false"]);
        std::fs::write(r.join("a.txt"), contenido_original()).unwrap();
        g(&["add", "."]);
        g(&["commit", "-qm", "inicio"]);
        d
    }

    /// Las 12 líneas del archivo original: "l1\n" … "l12\n".
    fn contenido_original() -> String {
        (1..=12).map(|i| format!("l{i}\n")).collect()
    }

    /// Cambia la línea 1 por "UNO" y la 12 por "DOCE" (dos trozos separados).
    fn dos_trozos(r: &Path) {
        let nuevo = contenido_original()
            .replacen("l1\n", "UNO\n", 1)
            .replacen("l12\n", "DOCE\n", 1);
        std::fs::write(r.join("a.txt"), nuevo).unwrap();
    }

    #[test]
    fn descarta_un_archivo() {
        let d = repo();
        let r = d.path();
        dos_trozos(r);
        discard_file(r, "a.txt").unwrap();
        assert_eq!(
            std::fs::read_to_string(r.join("a.txt")).unwrap(),
            contenido_original()
        );
    }

    #[test]
    fn descarta_solo_un_trozo() {
        let d = repo();
        let r = d.path();
        dos_trozos(r);
        discard_hunk(r, "a.txt", 1).unwrap();
        let tras = std::fs::read_to_string(r.join("a.txt")).unwrap();
        assert!(tras.starts_with("UNO\n"), "{tras}");
        assert!(tras.ends_with("l12\n"), "{tras}");
        assert!(!tras.contains("DOCE"), "{tras}");
    }

    #[test]
    fn archivo_nuevo_no_se_descarta() {
        let d = repo();
        let r = d.path();
        std::fs::write(r.join("nuevo.txt"), "hola\n").unwrap();
        let err = discard_file(r, "nuevo.txt").unwrap_err();
        assert!(err.contains("sin versionar"), "{err}");
        assert!(r.join("nuevo.txt").exists());
    }

    #[test]
    fn trozo_que_no_existe_avisa() {
        let d = repo();
        let r = d.path();
        dos_trozos(r);
        let err = discard_hunk(r, "a.txt", 9).unwrap_err();
        assert!(err.contains("ya no existe"), "{err}");
    }

    #[test]
    fn ruta_fuera_de_la_raiz_se_rechaza() {
        let d = repo();
        assert!(discard_file(d.path(), "../x").is_err());
    }
}
