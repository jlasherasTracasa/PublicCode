//! Instrucciones derivadas de `AGENTS.md`: `GEMINI.md` y `.github/copilot-instructions.md`
//! son copias con cabecera, y `CLAUDE.md` debe importar `AGENTS.md`.
use crate::registry::SkillError;
use std::path::{Path, PathBuf};

const INI: &str = "<!-- skills:inicio -->";
const FIN: &str = "<!-- skills:fin -->";

/// Primera línea de los archivos derivados.
pub const GENERATED_HEADER: &str = "<!-- generado desde AGENTS.md por pcode; no editar -->";

/// Contenido de un archivo derivado (`GEMINI.md`, `copilot-instructions.md`).
///
/// Conserva la sección de skills que escribe la exportación, si existe en `existing`.
pub fn render_derived(agents_md: &str, existing: &str) -> String {
    let mut out = format!("{GENERATED_HEADER}\n\n{}\n", agents_md.trim_end());
    if !agents_md.contains(INI)
        && let (Some(a), Some(b)) = (existing.find(INI), existing.find(FIN))
        && b > a
    {
        out.push('\n');
        out.push_str(&existing[a..b + FIN.len()]);
        out.push('\n');
    }
    out
}

/// `CLAUDE.md` con `@AGENTS.md` en la primera línea y el resto intacto.
pub fn ensure_claude_import(claude_md: &str) -> String {
    if claude_md.trim().is_empty() {
        return "@AGENTS.md\n".to_string();
    }
    if claude_md
        .lines()
        .next()
        .is_some_and(|l| l.trim() == "@AGENTS.md")
    {
        return claude_md.to_string();
    }
    format!("@AGENTS.md\n\n{claude_md}")
}

/// Lee un archivo; si no existe, devuelve cadena vacía.
fn leer(path: &Path) -> Result<String, SkillError> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.into()),
    }
}

/// Sincroniza (o solo comprueba) los archivos derivados; devuelve los desfasados, relativos a la raíz.
pub fn sync_instructions(repo_root: &Path, check_only: bool) -> Result<Vec<PathBuf>, SkillError> {
    let agents_path = repo_root.join("AGENTS.md");
    if !agents_path.exists() {
        return Err(SkillError::Invalid("AGENTS.md".into(), "no existe".into()));
    }
    let agents = std::fs::read_to_string(&agents_path)?;

    let claude_now = leer(&repo_root.join("CLAUDE.md"))?;
    let gemini_now = leer(&repo_root.join("GEMINI.md"))?;
    let copilot = PathBuf::from(".github/copilot-instructions.md");
    let copilot_now = leer(&repo_root.join(&copilot))?;

    let previstos = [
        (
            PathBuf::from("CLAUDE.md"),
            ensure_claude_import(&claude_now),
            claude_now,
        ),
        (
            PathBuf::from("GEMINI.md"),
            render_derived(&agents, &gemini_now),
            gemini_now,
        ),
        (
            copilot.clone(),
            render_derived(&agents, &copilot_now),
            copilot_now,
        ),
    ];

    let mut desfasados = vec![];
    for (rel, deseado, actual) in previstos {
        if deseado != actual {
            if !check_only {
                let dst = repo_root.join(&rel);
                if let Some(p) = dst.parent() {
                    std::fs::create_dir_all(p)?;
                }
                std::fs::write(&dst, &deseado)?;
            }
            desfasados.push(rel);
        }
    }
    Ok(desfasados)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECCION: &str =
        "<!-- skills:inicio -->\n## Skills disponibles\n- **uno**: hace uno\n<!-- skills:fin -->";

    fn raiz_con_agents(texto: &str) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("AGENTS.md"), texto).unwrap();
        d
    }

    #[test]
    fn render_pone_cabecera_y_contenido() {
        assert_eq!(
            render_derived("# Guía\nregla\n", ""),
            "<!-- generado desde AGENTS.md por pcode; no editar -->\n\n# Guía\nregla\n"
        );
    }

    #[test]
    fn render_conserva_la_seccion_de_skills() {
        let existente = format!("viejo\n{SECCION}\n");
        let out = render_derived("# Guía\n", &existente);
        assert_eq!(out.matches(INI).count(), 1);
        assert!(out.contains("**uno**: hace uno"));
    }

    #[test]
    fn claude_anade_la_importacion_y_respeta_el_resto() {
        assert_eq!(
            ensure_claude_import("## Notas\n- x\n"),
            "@AGENTS.md\n\n## Notas\n- x\n"
        );
        let ya = "@AGENTS.md\n\n## Notas\n";
        assert_eq!(ensure_claude_import(ya), ya);
    }

    #[test]
    fn sync_crea_gemini_y_copilot() {
        let d = raiz_con_agents("# A\nregla\n");
        let r = sync_instructions(d.path(), false).unwrap();
        assert_eq!(
            r,
            vec![
                PathBuf::from("CLAUDE.md"),
                PathBuf::from("GEMINI.md"),
                PathBuf::from(".github/copilot-instructions.md"),
            ]
        );
        for f in ["CLAUDE.md", "GEMINI.md", ".github/copilot-instructions.md"] {
            assert!(d.path().join(f).exists(), "falta {f}");
        }
    }

    #[test]
    fn sync_idempotente() {
        let d = raiz_con_agents("# A\nregla\n");
        sync_instructions(d.path(), false).unwrap();
        let antes = std::fs::read_to_string(d.path().join("GEMINI.md")).unwrap();
        assert!(sync_instructions(d.path(), false).unwrap().is_empty());
        let despues = std::fs::read_to_string(d.path().join("GEMINI.md")).unwrap();
        assert_eq!(antes, despues);
    }

    #[test]
    fn comprobar_detecta_desfase_sin_escribir() {
        let d = raiz_con_agents("# A\nv1\n");
        sync_instructions(d.path(), false).unwrap();
        std::fs::write(d.path().join("AGENTS.md"), "# A\nv2\n").unwrap();
        let r = sync_instructions(d.path(), true).unwrap();
        assert_eq!(
            r,
            vec![
                PathBuf::from("GEMINI.md"),
                PathBuf::from(".github/copilot-instructions.md"),
            ]
        );
        let g = std::fs::read_to_string(d.path().join("GEMINI.md")).unwrap();
        assert!(g.contains("v1") && !g.contains("v2"));
    }

    #[test]
    fn sin_agents_md_es_error() {
        let d = tempfile::tempdir().unwrap();
        assert!(matches!(
            sync_instructions(d.path(), false),
            Err(SkillError::Invalid(_, _))
        ));
    }
}
