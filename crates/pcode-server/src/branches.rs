//! Ramas de git: parseo de `git branch --format=…`, validación de nombres y sincronización
//! (`pull` y `push`) con tiempo máximo. Los argumentos se pasan a git como argumentos separados.

use crate::workspace::WsResult;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

/// Tiempo máximo de `pull` y `push`.
pub const SYNC_TIMEOUT: Duration = Duration::from_secs(120);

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

/// Lanza git sin terminal y con tiempo máximo; devuelve su salida.
/// Sin terminal (`GIT_TERMINAL_PROMPT=0`) git falla en vez de pedir usuario o contraseña.
pub async fn run_git(root: &Path, args: &[String], timeout: Duration) -> WsResult<String> {
    let mut cmd = tokio::process::Command::new("git");
    cmd.arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let out = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| format!("git tardó más de {} s", timeout.as_secs()))?
        .map_err(|e| format!("no se pudo lanzar git: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        Ok(format!("{stdout}{stderr}").trim().to_string())
    } else {
        let motivo = if stderr.trim().is_empty() {
            stdout.trim()
        } else {
            stderr.trim()
        };
        Err(if motivo.is_empty() {
            "git falló sin mensaje".to_string()
        } else {
            motivo.to_string()
        })
    }
}

/// Rama actual con nombre válido; `Err` si no hay rama actual.
fn rama_actual(root: &Path) -> WsResult<Branch> {
    let rama = git_branches(root)?
        .into_iter()
        .find(|b| b.current)
        .ok_or_else(|| "no hay rama actual".to_string())?;
    valid_branch_name(&rama.name)?;
    Ok(rama)
}

/// `git pull --ff-only` de la rama actual.
pub async fn git_pull(root: &Path) -> WsResult<String> {
    let rama = rama_actual(root)?;
    if rama.upstream.is_none() {
        return Err("la rama no sigue a ninguna rama remota: haz push primero".into());
    }
    run_git(
        root,
        &["pull".to_string(), "--ff-only".to_string()],
        SYNC_TIMEOUT,
    )
    .await
}

/// `git push` de la rama actual (configura `origin` como remota si no la tenía). Nunca fuerza.
pub async fn git_push(root: &Path) -> WsResult<String> {
    if crate::workspace::git(root, &["remote"])?.trim().is_empty() {
        return Err(
            "este repositorio no tiene remoto: añade uno con `git remote add origin <url>`".into(),
        );
    }
    let rama = rama_actual(root)?;
    run_git(
        root,
        &push_args(&rama.name, rama.upstream.as_deref()),
        SYNC_TIMEOUT,
    )
    .await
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

#[cfg(test)]
mod remoto {
    use super::*;
    use std::process::Command;

    /// Ejecuta git síncrono en `dir`; falla el test si no sale bien.
    fn g(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "{args:?}");
    }

    /// Repo temporal con una rama `main` y un commit; sin remoto. Usa identidad local de prueba.
    fn repo() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        g(r, &["init", "-q", "-b", "main"]);
        g(r, &["config", "user.email", "t@t"]);
        g(r, &["config", "user.name", "t"]);
        std::fs::write(r.join("a.txt"), "uno\n").unwrap();
        g(r, &["add", "."]);
        g(r, &["commit", "-qm", "inicio"]);
        d
    }

    /// Repo desnudo local dentro de `dir` para usar como `origin`; no hay red.
    fn remoto_bare(dir: &Path) -> std::path::PathBuf {
        let remoto = dir.join("remoto.git");
        let ok = Command::new("git")
            .args(["init", "-q", "--bare"])
            .arg(&remoto)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "no se pudo crear el remoto de prueba");
        remoto
    }

    #[tokio::test]
    async fn push_sin_remoto_da_error_claro() {
        let d = repo();
        let err = git_push(d.path()).await.unwrap_err();
        assert!(err.contains("no tiene remoto"), "{err}");
    }

    #[tokio::test]
    async fn push_y_pull_con_remoto_local() {
        let d = repo();
        let r = d.path();
        let bare = tempfile::tempdir().unwrap();
        let remoto = remoto_bare(bare.path());
        g(r, &["remote", "add", "origin", remoto.to_str().unwrap()]);
        git_push(r).await.unwrap();
        let ramas = git_branches(r).unwrap();
        assert!(
            ramas
                .iter()
                .any(|b| b.name == "main" && b.current && b.upstream.is_some())
        );
        assert!(git_pull(r).await.is_ok());
    }

    #[tokio::test]
    async fn pull_sin_rama_remota_avisa() {
        let d = repo();
        let r = d.path();
        let bare = tempfile::tempdir().unwrap();
        let remoto = remoto_bare(bare.path());
        g(r, &["remote", "add", "origin", remoto.to_str().unwrap()]);
        let err = git_pull(r).await.unwrap_err();
        assert!(err.contains("no sigue a ninguna rama remota"), "{err}");
    }

    #[tokio::test]
    async fn git_con_tiempo_maximo() {
        let d = repo();
        match run_git(d.path(), &["log".to_string()], Duration::from_millis(1)).await {
            Ok(_) => {}
            Err(e) => assert!(e.contains("git tardó más de"), "{e}"),
        }
    }
}
