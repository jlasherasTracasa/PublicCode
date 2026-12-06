//! API de skills para el demonio: listar las skills por estado y exportar las activas a cada agente.
//! Los errores se devuelven como texto (`WsResult`), igual que en `workspace`.
use crate::workspace::WsResult;
use pcode_skills::{Registry, Target};
use std::path::{Path, PathBuf};

/// Dónde viven las skills activas (relativo a la raíz del proyecto).
pub const ACTIVE_DIR: &str = ".claude/skills";
/// Dónde viven las skills en cuarentena (relativo a la raíz del proyecto).
pub const QUARANTINE_DIR: &str = ".pcode/skills/cuarentena";
/// Dónde viven las skills retiradas (relativo a la raíz del proyecto).
pub const RETIRED_DIR: &str = ".pcode/skills/retiradas";

/// Una skill para la interfaz.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillView {
    /// Nombre de la skill.
    pub name: String,
    /// Descripción de la skill.
    pub description: String,
    /// Estado: `activa`, `cuarentena` o `retirada`.
    pub state: String,
    /// Directorio de la skill relativo a la raíz, con `/`.
    pub path: String,
    /// Cuerpo de `SKILL.md`.
    pub body: String,
    /// Contenido de `EVIDENCIA.md`, si existe.
    pub evidence: Option<String>,
}

/// Lista las skills de los tres estados, en el orden activas, cuarentena y retiradas.
pub fn list(root: &Path) -> WsResult<Vec<SkillView>> {
    let estados = [
        (ACTIVE_DIR, "activa"),
        (QUARANTINE_DIR, "cuarentena"),
        (RETIRED_DIR, "retirada"),
    ];
    let mut out = Vec::new();
    for (dir, estado) in estados {
        let reg = Registry::load(&[root.join(dir)]).map_err(|e| e.to_string())?;
        for skill in reg.all() {
            let path = skill
                .dir
                .strip_prefix(root)
                .unwrap_or(&skill.dir)
                .display()
                .to_string()
                .replace('\\', "/");
            let evidence = std::fs::read_to_string(skill.dir.join("EVIDENCIA.md")).ok();
            out.push(SkillView {
                name: skill.name.clone(),
                description: skill.description.clone(),
                state: estado.to_string(),
                path,
                body: skill.body.clone(),
                evidence,
            });
        }
    }
    Ok(out)
}

/// Traduce el nombre de un destino de exportación a su `Target`.
pub fn parse_target(s: &str) -> WsResult<Target> {
    match s {
        "claude" => Ok(Target::Claude),
        "agents" => Ok(Target::AgentsMd),
        "copilot" => Ok(Target::Copilot),
        "gemini" => Ok(Target::Gemini),
        "opencode" => Ok(Target::Opencode),
        otro => Err(format!("destino desconocido: {otro}")),
    }
}

/// Exporta las skills activas al formato de un agente; devuelve los archivos escritos.
pub fn export(root: &Path, target: &str) -> WsResult<Vec<String>> {
    let target = parse_target(target)?;
    let reg = Registry::load(&[root.join(ACTIVE_DIR)]).map_err(|e| e.to_string())?;
    let escritos = pcode_skills::export(&reg, target, root).map_err(|e| e.to_string())?;
    Ok(escritos
        .iter()
        .map(|p: &PathBuf| {
            p.strip_prefix(root)
                .unwrap_or(p)
                .display()
                .to_string()
                .replace('\\', "/")
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Crea `<base>/<name>/SKILL.md` con nombre y descripción de prueba.
    fn skill(base: &Path, name: &str) -> PathBuf {
        let dir = base.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: hace {name}\n---\n\n# cuerpo\n"),
        )
        .unwrap();
        dir
    }

    #[test]
    fn skills_list_tres_estados() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        skill(&root.join(ACTIVE_DIR), "adr");
        skill(&root.join(QUARANTINE_DIR), "nueva");
        skill(&root.join(RETIRED_DIR), "vieja");
        let v = list(root).unwrap();
        let estados: Vec<&str> = v.iter().map(|s| s.state.as_str()).collect();
        assert_eq!(estados, ["activa", "cuarentena", "retirada"]);
        assert_eq!(v[1].path, ".pcode/skills/cuarentena/nueva");
    }

    #[test]
    fn evidencia_solo_si_existe() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        skill(&root.join(ACTIVE_DIR), "adr");
        let nueva = skill(&root.join(QUARANTINE_DIR), "nueva");
        std::fs::write(nueva.join("EVIDENCIA.md"), "pasa 3 de 5 evals").unwrap();
        let v = list(root).unwrap();
        assert_eq!(v[0].evidence, None);
        assert_eq!(v[1].evidence.as_deref(), Some("pasa 3 de 5 evals"));
    }

    #[test]
    fn sin_directorios_lista_vacia() {
        let t = tempfile::tempdir().unwrap();
        let v = list(t.path()).unwrap();
        assert!(v.is_empty());
    }

    #[test]
    fn destino_desconocido() {
        let err = parse_target("x").unwrap_err();
        assert!(err.contains("destino desconocido"), "{err}");
    }

    #[test]
    fn exporta_solo_las_activas() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        skill(&root.join(ACTIVE_DIR), "adr");
        skill(&root.join(QUARANTINE_DIR), "nueva");
        let escritos = export(root, "gemini").unwrap();
        assert_eq!(escritos, ["GEMINI.md"]);
        let texto = std::fs::read_to_string(root.join("GEMINI.md")).unwrap();
        assert!(texto.contains("adr"), "{texto}");
        assert!(!texto.contains("nueva"), "{texto}");
    }
}
