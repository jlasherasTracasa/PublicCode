//! Historial de git de un archivo: commits (`git log`), autoría por línea (`git blame`) y el diff de
//! un commit (`git show`). Solo lectura; nunca cambia el repositorio.

use crate::workspace::{WsResult, git, safe_path};
use std::path::Path;

/// Formato de `git log` que entiende `parse_log` (campos separados por U+001F).
pub const LOG_FORMAT: &str = "%H%x1f%an%x1f%at%x1f%s";

/// Separador de campos de `LOG_FORMAT`.
const SEP: char = '\u{1f}';

/// Un commit del historial.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Commit {
    /// Sha completo del commit.
    pub sha: String,
    /// Los 8 primeros caracteres del sha.
    pub short: String,
    /// Nombre del autor.
    pub author: String,
    /// Fecha del autor en segundos desde 1970.
    pub time: i64,
    /// Primera línea del mensaje del commit.
    pub subject: String,
}

/// Parsea la salida de `git log --format=LOG_FORMAT`: una línea por commit. Las líneas con menos
/// de cuatro campos se ignoran.
pub fn parse_log(raw: &str) -> Vec<Commit> {
    raw.lines()
        .filter_map(|l| {
            let mut partes = l.splitn(4, SEP);
            let sha = partes.next()?;
            let author = partes.next()?;
            let time = partes.next()?;
            let subject = partes.next()?;
            Some(Commit {
                sha: sha.to_string(),
                short: sha.chars().take(8).collect(),
                author: author.to_string(),
                time: time.parse::<i64>().unwrap_or(0),
                subject: subject.to_string(),
            })
        })
        .collect()
}

/// Indica si `s` es una revisión segura para pasar a git: de 4 a 40 caracteres hexadecimales.
pub fn valid_rev(s: &str) -> bool {
    (4..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Valida una ruta relativa para pasarla a git: no puede empezar por `-` y debe quedar dentro de `root`.
fn ruta_segura(root: &Path, rel: &str) -> WsResult<()> {
    if rel.starts_with('-') {
        return Err(format!("ruta no válida: {rel}"));
    }
    safe_path(root, rel)?;
    Ok(())
}

/// Últimos `limit` commits (de un archivo si `rel` es `Some`).
pub fn git_log(root: &Path, rel: Option<&str>, limit: usize) -> WsResult<Vec<Commit>> {
    if let Some(r) = rel {
        ruta_segura(root, r)?;
    }
    if git(root, &["rev-parse", "--verify", "HEAD"]).is_err() {
        return Ok(vec![]);
    }
    let n = limit.to_string();
    let formato = format!("--format={LOG_FORMAT}");
    let mut args = vec!["log", "-n", n.as_str(), formato.as_str()];
    if let Some(r) = rel {
        args.push("--");
        args.push(r);
    }
    let salida = git(root, &args)?;
    Ok(parse_log(&salida))
}

/// Autor y commit de cada línea de un archivo.
pub fn git_blame(root: &Path, rel: &str) -> WsResult<Vec<crate::blame::BlameLine>> {
    ruta_segura(root, rel)?;
    if git(root, &["ls-files", "--error-unmatch", "--", rel]).is_err() {
        return Ok(vec![]);
    }
    let salida = git(root, &["blame", "--porcelain", "--", rel])?;
    Ok(crate::blame::parse_blame(&salida))
}

/// Diff de un commit (de un archivo si `rel` es `Some`).
pub fn git_show(root: &Path, rev: &str, rel: Option<&str>) -> WsResult<String> {
    if !valid_rev(rev) {
        return Err("revisión no válida".into());
    }
    if let Some(r) = rel {
        ruta_segura(root, r)?;
    }
    let mut args = vec!["show", "--no-color", "--no-ext-diff", "--format=", rev];
    if let Some(r) = rel {
        args.push("--");
        args.push(r);
    }
    git(root, &args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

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
        std::fs::create_dir_all(r.join("src")).unwrap();
        std::fs::write(
            r.join("src/main.rs"),
            "fn main() {\n    println!(\"hola\");\n}\n",
        )
        .unwrap();
        std::fs::write(r.join(".gitignore"), "target/\n").unwrap();
        g(&["add", "."]);
        g(&["commit", "-qm", "inicio"]);
        d
    }

    /// Ejecuta git en `r` y falla el test si no termina bien.
    fn git_en(r: &Path, a: &[&str]) {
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
    }

    #[test]
    fn parsea_el_log() {
        let sha = "a1b2c3d4e5f6a7b8c9d0a1b2c3d4e5f6a7b8c9d0";
        let raw = format!(
            "{sha}\u{1f}Ana\u{1f}1700000000\u{1f}arregla x\nlinea corta\u{1f}x\n{sha}\u{1f}Luis\u{1f}1700000100\u{1f}otro\n"
        );
        let commits = parse_log(&raw);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].short.len(), 8);
        assert_eq!(commits[0].short, "a1b2c3d4");
        assert_eq!(commits[0].author, "Ana");
        assert_eq!(commits[0].time, 1700000000);
        assert_eq!(commits[0].subject, "arregla x");
        assert_eq!(commits[1].author, "Luis");
    }

    #[test]
    fn revision_valida_solo_hexadecimal() {
        assert!(valid_rev("a1b2c3d4"));
        assert!(!valid_rev("--help"));
        assert!(!valid_rev("abc"));
        assert!(!valid_rev(&"a".repeat(41)));
    }

    #[test]
    fn log_de_un_archivo() {
        let d = repo();
        let r = d.path();
        std::fs::write(r.join("a.txt"), "a\n").unwrap();
        git_en(r, &["add", "a.txt"]);
        git_en(r, &["commit", "-qm", "añade a"]);
        std::fs::write(r.join("b.txt"), "b\n").unwrap();
        git_en(r, &["add", "b.txt"]);
        git_en(r, &["commit", "-qm", "añade b"]);

        let de_a = git_log(r, Some("a.txt"), 10).unwrap();
        assert_eq!(de_a.len(), 1);
        assert_eq!(de_a[0].subject, "añade a");
        assert_eq!(git_log(r, None, 10).unwrap().len(), 3);
    }

    #[test]
    fn blame_por_linea() {
        let d = repo();
        let r = d.path();
        std::fs::write(r.join("dos.txt"), "uno\ndos\n").unwrap();
        git_en(r, &["add", "dos.txt"]);
        git_en(r, &["commit", "-qm", "dos lineas"]);

        let lineas = git_blame(r, "dos.txt").unwrap();
        assert_eq!(lineas.len(), 2);
        assert_eq!(lineas[0].sha, lineas[1].sha);
        assert_eq!(lineas[0].author, "t");
    }

    #[test]
    fn archivo_sin_commits() {
        let d = repo();
        std::fs::write(d.path().join("nuevo.txt"), "sin versionar\n").unwrap();
        assert!(git_blame(d.path(), "nuevo.txt").unwrap().is_empty());
    }

    #[test]
    fn show_rechaza_revision_rara() {
        let d = repo();
        let err = git_show(d.path(), "--output=x", None).unwrap_err();
        assert!(err.contains("revisión no válida"), "{err}");
    }
}
