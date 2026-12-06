//! Datos de un commit de git (`git show --numstat`): autor, fecha, mensaje y archivos tocados.
//! Solo lectura; nunca cambia el repositorio.

use crate::workspace::WsResult;
use std::path::Path;

/// Formato de `git show` que entiende `parse_commit` (campos con U+001F y fin de cabecera con U+001E).
pub const SHOW_FORMAT: &str = "%H%x1f%an%x1f%ae%x1f%at%x1f%s%x1f%b%x1e";

/// Separador de campos de la cabecera de `SHOW_FORMAT`.
const SEP: char = '\u{1f}';

/// Carácter que marca el fin de la cabecera de `SHOW_FORMAT`.
const FIN_CABECERA: char = '\u{1e}';

/// Un archivo tocado por un commit.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FileStat {
    /// Ruta del archivo, relativa a la raíz del repositorio.
    pub path: String,
    /// Líneas añadidas; `None` en archivos binarios.
    pub added: Option<u32>,
    /// Líneas borradas; `None` en archivos binarios.
    pub deleted: Option<u32>,
}

/// Un commit completo (sin el diff).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CommitInfo {
    /// Sha completo del commit.
    pub sha: String,
    /// Los 8 primeros caracteres del sha.
    pub short: String,
    /// Nombre del autor.
    pub author: String,
    /// Correo del autor.
    pub email: String,
    /// Fecha del autor en segundos desde 1970.
    pub time: i64,
    /// Primera línea del mensaje del commit.
    pub subject: String,
    /// Resto del mensaje del commit, recortado.
    pub body: String,
    /// Archivos tocados por el commit.
    pub files: Vec<FileStat>,
}

/// Parsea la salida de `git show --no-color --numstat --format=SHOW_FORMAT <rev>`. Devuelve `None` si
/// falta el fin de cabecera o alguno de los seis campos de la cabecera. Las líneas de `--numstat`
/// mal formadas se ignoran.
pub fn parse_commit(raw: &str) -> Option<CommitInfo> {
    let (cabecera, resto) = raw.split_once(FIN_CABECERA)?;
    let mut campos = cabecera.splitn(6, SEP);
    let sha = campos.next()?;
    let author = campos.next()?;
    let email = campos.next()?;
    let time = campos.next()?;
    let subject = campos.next()?;
    let body = campos.next()?;
    let files = resto.lines().filter_map(parse_numstat_line).collect();
    Some(CommitInfo {
        sha: sha.to_string(),
        short: sha.chars().take(8).collect(),
        author: author.to_string(),
        email: email.to_string(),
        time: time.parse::<i64>().unwrap_or(0),
        subject: subject.to_string(),
        body: body.trim().to_string(),
        files,
    })
}

/// Parsea una línea `añadidas<TAB>borradas<TAB>ruta` de `--numstat`. Un `-` en los números (binarios)
/// da `None`.
fn parse_numstat_line(linea: &str) -> Option<FileStat> {
    let mut partes = linea.splitn(3, '\t');
    let added = partes.next()?;
    let deleted = partes.next()?;
    let path = partes.next()?;
    Some(FileStat {
        path: path.to_string(),
        added: added.parse().ok(),
        deleted: deleted.parse().ok(),
    })
}

/// Datos de un commit del repositorio en `root`. Rechaza cualquier revisión que no sea hexadecimal,
/// así no se cuelan opciones de git.
pub fn git_commit_info(root: &Path, rev: &str) -> WsResult<CommitInfo> {
    if !crate::history::valid_rev(rev) {
        return Err("revisión no válida".into());
    }
    let formato = format!("--format={SHOW_FORMAT}");
    let salida = crate::workspace::git(
        root,
        &["show", "--no-color", "--numstat", formato.as_str(), rev],
    )?;
    parse_commit(&salida).ok_or_else(|| "no se pudo leer el commit".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    const EJEMPLO: &str = "a1b2c3d4e5f6a7b8c9d0a1b2c3d4e5f6a7b8c9d0\u{1f}Ana\u{1f}ana@x.es\u{1f}1700000000\u{1f}arregla x\u{1f}Detalle largo.\n\u{1e}\n3\t1\tsrc/a.rs\n-\t-\tlogo.png\n";

    #[test]
    fn parsea_cabecera_y_archivos() {
        let c = parse_commit(EJEMPLO).unwrap();
        assert_eq!(c.sha, "a1b2c3d4e5f6a7b8c9d0a1b2c3d4e5f6a7b8c9d0");
        assert_eq!(c.short, "a1b2c3d4");
        assert_eq!(c.author, "Ana");
        assert_eq!(c.email, "ana@x.es");
        assert_eq!(c.time, 1_700_000_000);
        assert_eq!(c.subject, "arregla x");
        assert_eq!(c.body, "Detalle largo.");
        assert_eq!(c.files.len(), 2);
        assert_eq!(
            c.files[0],
            FileStat {
                path: "src/a.rs".into(),
                added: Some(3),
                deleted: Some(1),
            }
        );
    }

    #[test]
    fn binario_sin_numeros() {
        let c = parse_commit(EJEMPLO).unwrap();
        assert_eq!(c.files[1].path, "logo.png");
        assert_eq!(c.files[1].added, None);
        assert_eq!(c.files[1].deleted, None);
    }

    #[test]
    fn entrada_sin_cabecera_es_none() {
        assert!(parse_commit("texto sin fin de cabecera\n3\t1\tsrc/a.rs\n").is_none());
        assert!(parse_commit("a1b2\u{1f}Ana\u{1f}\u{1e}\n").is_none());
    }

    #[test]
    fn commit_real_de_un_repo_temporal() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        let git_en_repo = |a: &[&str]| -> String {
            let out = Command::new("git")
                .arg("-C")
                .arg(r)
                .args(["-c", "commit.gpgsign=false"])
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(a)
                .output()
                .unwrap();
            assert!(out.status.success(), "{a:?}");
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        git_en_repo(&["init", "-q"]);
        std::fs::write(r.join("a.txt"), "uno\n").unwrap();
        git_en_repo(&["add", "--", "a.txt"]);
        git_en_repo(&["commit", "-q", "-m", "inicio"]);
        let sha = git_en_repo(&["rev-parse", "HEAD"]).trim().to_string();

        assert!(git_commit_info(r, "HEAD").is_err());
        let c = git_commit_info(r, &sha).unwrap();
        assert_eq!(c.subject, "inicio");
        assert_eq!(c.files.len(), 1);
        assert_eq!(c.files[0].path, "a.txt");
    }
}
