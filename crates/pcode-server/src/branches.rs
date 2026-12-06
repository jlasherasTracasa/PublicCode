//! Lógica pura de ramas de git: parseo de `git branch --format=…` y validación de nombres.
//! No lanza `git` ni toca el disco; los argumentos que devuelve se pasan a `std::process::Command`
//! como argumentos separados.

use crate::workspace::WsResult;
use std::path::Path;

/// Formato de `git branch` que entiende `parse_branches`.
pub const BRANCH_FORMAT: &str = "%(refname:short)%09%(HEAD)%09%(upstream:short)";

/// Una rama local.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Branch {
    /// Nombre corto de la rama (por ejemplo `feature/x`).
    pub name: String,
    /// Es la rama actual (`HEAD` apunta a ella).
    pub current: bool,
    /// Rama remota que sigue esta rama, si tiene una configurada.
    pub upstream: Option<String>,
}

/// Parsea la salida de `git branch --format=BRANCH_FORMAT`: una rama por línea con tres campos
/// separados por tabulador (nombre, `*` si es la actual y upstream). Ignora líneas vacías y las
/// que empiezan por `(` (por ejemplo `(HEAD detached at …)`).
pub fn parse_branches(raw: &str) -> Vec<Branch> {
    raw.lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('('))
        .filter_map(|line| {
            let mut campos = line.split('\t');
            let name = campos.next()?.trim();
            if name.is_empty() {
                return None;
            }
            let current = campos.next().is_some_and(|c| c.trim() == "*");
            let upstream = campos
                .next()
                .map(str::trim)
                .filter(|u| !u.is_empty())
                .map(str::to_string);
            Some(Branch {
                name: name.to_string(),
                current,
                upstream,
            })
        })
        .collect()
}

/// Comprueba que `name` es un nombre de rama seguro: entre 1 y 100 caracteres de `A-Z a-z 0-9 . _ / -`,
/// sin empezar por `-` ni por `/`, sin terminar en `/` ni en `.lock`, y sin `..`.
/// Devuelve `Err` con un mensaje en español si no lo es.
pub fn valid_branch_name(name: &str) -> Result<(), String> {
    let longitud = name.chars().count();
    let valido = (1..=100).contains(&longitud)
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'))
        && !name.starts_with(['-', '/'])
        && !name.ends_with('/')
        && !name.ends_with(".lock")
        && !name.contains("..");
    if valido {
        Ok(())
    } else {
        Err(format!("nombre de rama no válido: {name}"))
    }
}

/// Argumentos de `git push` (sin forzar nunca).
/// Con upstream configurado basta `push`; sin él se configura `origin` con `-u`.
pub fn push_args(branch: &str, upstream: Option<&str>) -> Vec<String> {
    match upstream {
        Some(_) => vec!["push".to_string()],
        None => vec![
            "push".to_string(),
            "-u".to_string(),
            "origin".to_string(),
            branch.to_string(),
        ],
    }
}

/// Ramas locales del repositorio.
pub fn git_branches(root: &Path) -> WsResult<Vec<Branch>> {
    let formato = format!("--format={BRANCH_FORMAT}");
    let raw = crate::workspace::git(root, &["branch", formato.as_str()])?;
    Ok(parse_branches(&raw))
}

/// Cambia a la rama `name`; con `create` la crea desde la actual.
/// Los cambios sin confirmar se conservan al crear; al cambiar de rama se rechaza si hay cambios
/// en archivos versionados.
pub fn git_checkout(root: &Path, name: &str, create: bool) -> WsResult<()> {
    valid_branch_name(name)?;
    if create {
        crate::workspace::git(root, &["checkout", "-b", name])?;
        return Ok(());
    }
    let sucio = crate::workspace::git(root, &["status", "--porcelain", "--untracked-files=no"])?;
    if !sucio.trim().is_empty() {
        return Err(
            "hay cambios sin confirmar: haz commit o guárdalos (stash) antes de cambiar de rama"
                .into(),
        );
    }
    // `--` final: `name` es siempre una rama, nunca una ruta de archivo.
    crate::workspace::git(root, &["checkout", name, "--"])?;
    Ok(())
}

#[cfg(test)]
mod puro {
    use super::*;

    #[test]
    fn parsea_ramas_con_actual_y_remota() {
        let ramas = parse_branches("main\t*\torigin/main\nfeature/x\t \t\n");
        assert_eq!(
            ramas,
            vec![
                Branch {
                    name: "main".to_string(),
                    current: true,
                    upstream: Some("origin/main".to_string()),
                },
                Branch {
                    name: "feature/x".to_string(),
                    current: false,
                    upstream: None,
                },
            ]
        );
    }

    #[test]
    fn ignora_head_suelto() {
        let ramas = parse_branches("(HEAD detached at a1b2c3d)\t*\t\nmain\t \t\n");
        assert_eq!(ramas.len(), 1);
        assert_eq!(ramas[0].name, "main");
        assert!(ramas.iter().all(|b| !b.name.starts_with('(')));
    }

    #[test]
    fn nombre_valido_y_no_valido() {
        assert!(valid_branch_name("feature/x-1").is_ok());
        assert!(valid_branch_name("").is_err());
        assert!(valid_branch_name("-f").is_err());
        assert!(valid_branch_name("a..b").is_err());
        assert!(valid_branch_name("x.lock").is_err());
        assert!(valid_branch_name("a b").is_err());
        assert!(valid_branch_name("rama/").is_err());
        assert!(valid_branch_name(&"a".repeat(101)).is_err());
        assert_eq!(
            valid_branch_name("-f"),
            Err("nombre de rama no válido: -f".to_string())
        );
    }

    #[test]
    fn push_sin_remota_configura_origin() {
        assert_eq!(
            push_args("feature/x", None),
            vec!["push", "-u", "origin", "feature/x"]
        );
        assert_eq!(
            push_args("feature/x", Some("origin/feature/x")),
            vec!["push"]
        );
    }
}

#[cfg(test)]
mod locales {
    use super::*;
    use std::process::Command;

    /// Repositorio git temporal con una rama `main` y un commit; usa identidad local de prueba.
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
        g(&["init", "-q", "-b", "main"]);
        g(&["config", "user.email", "t@t"]);
        g(&["config", "user.name", "t"]);
        std::fs::write(r.join("a.txt"), "uno\n").unwrap();
        g(&["add", "."]);
        g(&["commit", "-qm", "inicio"]);
        d
    }

    #[test]
    fn crear_y_cambiar_de_rama() {
        let d = repo();
        let r = d.path();
        git_checkout(r, "feature/x", true).unwrap();
        let ramas = git_branches(r).unwrap();
        assert!(ramas.iter().any(|b| b.name == "feature/x" && b.current));
        git_checkout(r, "main", false).unwrap();
        let ramas = git_branches(r).unwrap();
        assert!(ramas.iter().any(|b| b.name == "main" && b.current));
        assert!(!ramas.iter().any(|b| b.name == "feature/x" && b.current));
    }

    #[test]
    fn checkout_con_cambios_avisa() {
        let d = repo();
        let r = d.path();
        git_checkout(r, "feature/x", true).unwrap();
        std::fs::write(r.join("a.txt"), "dos\n").unwrap();
        let err = git_checkout(r, "main", false).unwrap_err();
        assert!(err.contains("cambios sin confirmar"), "{err}");
    }

    #[test]
    fn nombre_no_valido_no_llega_a_git() {
        let d = repo();
        let err = git_checkout(d.path(), "-f", true).unwrap_err();
        assert!(err.contains("nombre de rama no válido"), "{err}");
    }

    #[test]
    fn checkout_de_un_archivo_no_es_una_rama() {
        let d = repo();
        let r = d.path();
        // `a.txt` existe como archivo pero no como rama: debe fallar, no restaurar el archivo.
        assert!(git_checkout(r, "a.txt", false).is_err());
    }
}
