//! Cambios aparte (`git stash`) del repositorio del workspace: guardar, listar y recuperar.

use crate::workspace::{WsResult, git};
use std::path::Path;

/// Una entrada de `git stash list`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct StashEntry {
    /// Posición de la entrada en la lista (`stash@{index}`).
    pub index: u32,
    /// Mensaje de la entrada tal como lo muestra git.
    pub message: String,
}

/// Interpreta la salida de `git stash list --format=%gd%x1f%gs`. Las líneas que no tienen la forma
/// `stash@{N}<US>mensaje` se ignoran.
pub fn parse_stash_list(raw: &str) -> Vec<StashEntry> {
    raw.lines()
        .filter_map(|linea| {
            let (referencia, mensaje) = linea.split_once('\u{1f}')?;
            let index = referencia
                .strip_prefix("stash@{")?
                .strip_suffix('}')?
                .parse::<u32>()
                .ok()?;
            Some(StashEntry {
                index,
                message: mensaje.to_string(),
            })
        })
        .collect()
}

/// Comprueba que un mensaje no se pueda interpretar como opción de git.
fn valida_mensaje(mensaje: &str) -> WsResult<()> {
    if mensaje.starts_with('-') {
        return Err("el mensaje no puede empezar por '-'".into());
    }
    Ok(())
}

/// Lista las entradas de stash del repositorio.
pub fn stash_list(root: &Path) -> WsResult<Vec<StashEntry>> {
    let raw = git(root, &["stash", "list", "--format=%gd%x1f%gs"])?;
    Ok(parse_stash_list(&raw))
}

/// Guarda aparte todos los cambios (también archivos nuevos) y deja el árbol limpio.
pub fn stash_push(root: &Path, message: &str) -> WsResult<String> {
    if git(root, &["status", "--porcelain"])?.trim().is_empty() {
        return Err("no hay cambios que guardar".into());
    }
    let recortado = message.trim();
    let mensaje = if recortado.is_empty() {
        "Guardado desde Studio"
    } else {
        recortado
    };
    valida_mensaje(mensaje)?;
    git(
        root,
        &["stash", "push", "--include-untracked", "-m", mensaje],
    )
}

/// Recupera la entrada `index` y la quita de la lista.
pub fn stash_pop(root: &Path, index: u32) -> WsResult<String> {
    let referencia = format!("stash@{{{index}}}");
    git(root, &["stash", "pop", &referencia])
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
        g(&["config", "commit.gpgsign", "false"]);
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

    #[test]
    fn parsea_la_lista() {
        let raw = "stash@{0}\u{1f}On main: a medias\nstash@{1}\u{1f}WIP on main: 1a2b3c4 inicio\nbasura\n";
        assert_eq!(
            parse_stash_list(raw),
            vec![
                StashEntry {
                    index: 0,
                    message: "On main: a medias".into()
                },
                StashEntry {
                    index: 1,
                    message: "WIP on main: 1a2b3c4 inicio".into()
                },
            ]
        );
    }

    #[test]
    fn guardar_y_recuperar() {
        let d = repo();
        let r = d.path();
        let original = std::fs::read_to_string(r.join("src/main.rs")).unwrap();
        let modificado = "fn main() {}\n";
        std::fs::write(r.join("src/main.rs"), modificado).unwrap();

        stash_push(r, "prueba").unwrap();
        assert_eq!(
            std::fs::read_to_string(r.join("src/main.rs")).unwrap(),
            original
        );
        assert_eq!(stash_list(r).unwrap().len(), 1);

        stash_pop(r, 0).unwrap();
        assert_eq!(
            std::fs::read_to_string(r.join("src/main.rs")).unwrap(),
            modificado
        );
    }

    #[test]
    fn guardar_incluye_archivos_nuevos() {
        let d = repo();
        let r = d.path();
        std::fs::write(r.join("nuevo.txt"), "sin versionar\n").unwrap();

        stash_push(r, "nuevo").unwrap();
        assert!(!r.join("nuevo.txt").exists());

        stash_pop(r, 0).unwrap();
        assert!(r.join("nuevo.txt").exists());
    }

    #[test]
    fn sin_cambios_no_guarda() {
        let d = repo();
        let err = stash_push(d.path(), "x").unwrap_err();
        assert_eq!(err, "no hay cambios que guardar");
    }

    #[test]
    fn mensaje_vacio_usa_el_predeterminado() {
        let d = repo();
        let r = d.path();
        std::fs::write(r.join("src/main.rs"), "fn main() {}\n").unwrap();

        stash_push(r, "   ").unwrap();
        let lista = stash_list(r).unwrap();
        assert_eq!(lista.len(), 1);
        assert!(lista[0].message.contains("Guardado desde Studio"));
    }
}
