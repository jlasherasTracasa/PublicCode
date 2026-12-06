//! Agentes propios: `.pcode/agentes/<nombre>.md`.
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::custom_commands::split_frontmatter;

/// Un agente propio.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentDef {
    /// Nombre del agente (el del archivo sin `.md`).
    pub name: String,
    /// Descripción obligatoria del frontmatter (`descripcion:`).
    pub description: String,
    /// Modelo que fija el frontmatter (`modelo:`), si lo hay.
    pub model: Option<String>,
    /// Herramientas permitidas (`tools:`); vacía significa todas.
    pub tools: Vec<String>,
    /// Si el agente es de solo lectura (`solo_lectura: true`).
    pub read_only: bool,
    /// Prompt de sistema del agente: el cuerpo del archivo.
    pub prompt: String,
}

/// Nombre válido de agente: minúsculas, cifras y guiones.
fn nombre_valido(nombre: &str) -> bool {
    !nombre.is_empty()
        && nombre
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Lee un agente a partir de su nombre y su texto.
pub fn parse_agent(name: &str, text: &str) -> Result<AgentDef, String> {
    let (fm, body) = split_frontmatter(text);
    let description = match fm.get("descripcion").filter(|v| !v.is_empty()) {
        Some(d) => d.clone(),
        None => return Err(format!("el agente {name} no tiene descripcion")),
    };
    let prompt = body.trim_end().to_string();
    if prompt.trim().is_empty() {
        return Err(format!("el agente {name} no tiene prompt"));
    }
    let crudo = fm.get("tools").map(String::as_str).unwrap_or("").trim();
    let crudo = crudo.strip_prefix('[').unwrap_or(crudo);
    let crudo = crudo.strip_suffix(']').unwrap_or(crudo);
    let tools = crudo
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    let model = fm.get("modelo").filter(|v| !v.is_empty()).cloned();
    let read_only = fm.get("solo_lectura").is_some_and(|v| v == "true");
    Ok(AgentDef {
        name: name.to_string(),
        description,
        model,
        tools,
        read_only,
        prompt,
    })
}

/// Agentes de varias carpetas; las posteriores mandan.
pub fn load_agents(dirs: &[PathBuf]) -> Vec<AgentDef> {
    let mut por_nombre: BTreeMap<String, AgentDef> = BTreeMap::new();
    for dir in dirs {
        let Ok(entradas) = std::fs::read_dir(dir) else {
            continue;
        };
        for entrada in entradas.flatten() {
            let path = entrada.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let Some(nombre) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if !nombre_valido(nombre) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Ok(agente) = parse_agent(nombre, &text) {
                por_nombre.insert(nombre.to_string(), agente);
            }
        }
    }
    por_nombre.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_defs_lee_todo() {
        let texto = "---\ndescripcion: Revisa código\nmodelo: m\ntools: leer, buscar\nsolo_lectura: true\n---\nEres un revisor.";
        let agente = parse_agent("rev", texto).unwrap();
        assert_eq!(agente.name, "rev");
        assert_eq!(agente.description, "Revisa código");
        assert_eq!(agente.model.as_deref(), Some("m"));
        assert_eq!(agente.tools, vec!["leer", "buscar"]);
        assert!(agente.read_only);
        assert_eq!(agente.prompt, "Eres un revisor.");
    }

    #[test]
    fn agent_defs_tools_con_corchetes() {
        let texto = "---\ndescripcion: d\ntools: [leer, buscar]\n---\nPrompt";
        let agente = parse_agent("a", texto).unwrap();
        assert_eq!(agente.tools, vec!["leer", "buscar"]);
    }

    #[test]
    fn agent_defs_sin_descripcion_es_error() {
        let err = parse_agent("a", "Solo prompt").unwrap_err();
        assert!(err.contains("descripcion"), "{err}");
    }

    #[test]
    fn agent_defs_proyecto_manda() {
        let global = tempfile::tempdir().unwrap();
        let proyecto = tempfile::tempdir().unwrap();
        std::fs::write(
            global.path().join("rev.md"),
            "---\ndescripcion: global\n---\nGlobal",
        )
        .unwrap();
        std::fs::write(
            proyecto.path().join("rev.md"),
            "---\ndescripcion: proyecto\n---\nProyecto",
        )
        .unwrap();
        let dirs = vec![global.path().to_path_buf(), proyecto.path().to_path_buf()];
        let agentes = load_agents(&dirs);
        assert_eq!(agentes.len(), 1);
        assert_eq!(agentes[0].description, "proyecto");
        assert_eq!(agentes[0].prompt, "Proyecto");
    }
}
