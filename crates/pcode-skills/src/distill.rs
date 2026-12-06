//! Destilador de skills: construye el prompt para el rol `destilador` y extrae el SKILL.md de la respuesta.
//!
//! Funciones puras: no llaman a ningún modelo ni a la red.

/// Límite de caracteres del intento fallido que entra en el prompt.
const MAX_FALLIDO: usize = 1500;
/// Límite de caracteres del diff aceptado que entra en el prompt.
const MAX_DIFF: usize = 4000;

/// Un intento fallido y el intento aceptado de la misma tarea.
#[derive(Debug, Clone, PartialEq)]
pub struct AttemptPair {
    /// Identificador de la tarea (por ejemplo `F1.01`).
    pub task_id: String,
    /// Traspaso del intento fallido.
    pub failed_handoff: String,
    /// Diff del intento aceptado.
    pub success_diff: String,
    /// Resumen del intento aceptado.
    pub success_summary: String,
}

/// Recorta `texto` a `max` caracteres (no bytes) y añade `…` si lo corta.
fn recorta(texto: &str, max: usize) -> String {
    if texto.chars().count() <= max {
        return texto.to_string();
    }
    let mut corto: String = texto.chars().take(max).collect();
    corto.push('…');
    corto
}

/// Prompt para el rol `destilador` (modelo fuerte).
///
/// Incluye las instrucciones, la plantilla de SKILL.md, el índice de skills existentes
/// y, por cada pareja, el intento fallido y el diff aceptado recortados.
pub fn distill_prompt(pairs: &[AttemptPair], existing_index: &str) -> String {
    let ids: Vec<&str> = pairs.iter().map(|p| p.task_id.as_str()).collect();
    let ids = ids.join(", ");
    let indice = if existing_index.trim().is_empty() {
        "(ninguna)"
    } else {
        existing_index.trim_end()
    };

    let mut p = String::new();
    p.push_str(
        "Eres el destilador de skills de PublicCode. A partir de parejas (intento fallido, \
         intento aceptado) de la misma tarea, escribe UNA skill reutilizable que recoja la \
         decisión crítica que separa el fallo del acierto. No copies el diff: generaliza.\n\n",
    );
    p.push_str("## Formato de salida\n\n");
    p.push_str(&format!(
        "---\n\
         name: <minúsculas-y-guiones>\n\
         description: <máximo 300 caracteres>\n\
         no_usar_cuando: <cuándo no aplicar la skill>\n\
         procedencia: destilada de {ids}\n\
         ---\n\n\
         # <Título>\n\n\
         ## Procedimiento\n<pasos>\n\n\
         ## Decisión crítica\n<la decisión que separa el fallo del acierto>\n\n\
         ## Contrato\n\n\
         ### Entradas\n- <nombre>: <tipo> — <descripción>\n\n\
         ### Salidas\n- <nombre>: <tipo> — <descripción>\n\n\
         ### Ejemplo\n```\n<ejemplo>\n```\n\n"
    ));
    p.push_str("Responde SOLO con el SKILL.md.\n\n");
    p.push_str("## Skills existentes\n");
    p.push_str(indice);
    p.push_str("\nSi una ya cubre el caso, devuelve esa skill REVISADA con el mismo `name`.\n");

    for par in pairs {
        p.push_str(&format!("\n## Pareja {}\n", par.task_id));
        p.push_str("### Intento fallido\n");
        p.push_str(&recorta(&par.failed_handoff, MAX_FALLIDO));
        p.push_str("\n### Resumen del intento aceptado\n");
        p.push_str(&par.success_summary);
        p.push_str("\n### Diff aceptado\n```\n");
        p.push_str(&recorta(&par.success_diff, MAX_DIFF));
        p.push_str("\n```\n");
    }
    p
}

/// El SKILL.md contenido en la respuesta del modelo (aunque venga dentro de una valla de código).
///
/// Devuelve el texto desde la primera línea exactamente `---` hasta el final, sin una valla
/// de cierre final ni espacios sobrantes, terminado en salto de línea. `None` si no hay ninguna
/// línea `---`.
pub fn extract_skill_md(reply: &str) -> Option<String> {
    let lineas: Vec<&str> = reply.trim_end().lines().collect();
    let inicio = lineas.iter().position(|l| *l == "---")?;
    // Si el SKILL.md va dentro de una valla, acaba en su cierre (y se ignora lo que venga después).
    let en_valla = lineas[..inicio]
        .iter()
        .any(|l| l.trim_start().starts_with("```"));
    let cierre = lineas[inicio..]
        .iter()
        .position(|l| l.trim() == "```")
        .map(|p| inicio + p);
    let fin = match cierre {
        Some(c) if en_valla => c,
        _ if lineas.last().is_some_and(|l| l.trim() == "```") => lineas.len() - 1,
        _ => lineas.len(),
    };
    let mut skill = lineas[inicio..fin].join("\n");
    let recortado = skill.trim_end().len();
    skill.truncate(recortado);
    skill.push('\n');
    Some(skill)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn par(id: &str, fallido: &str, diff: &str) -> AttemptPair {
        AttemptPair {
            task_id: id.into(),
            failed_handoff: fallido.into(),
            success_diff: diff.into(),
            success_summary: format!("resumen de {id}"),
        }
    }

    #[test]
    fn prompt_incluye_parejas_y_formato() {
        let pairs = [
            par("F1.01", "fallo uno", "+a"),
            par("F1.02", "fallo dos", "+b"),
        ];
        let prompt = distill_prompt(&pairs, "- x: y");
        assert!(prompt.contains("## Pareja F1.01"));
        assert!(prompt.contains("## Pareja F1.02"));
        assert!(prompt.contains("no_usar_cuando:"));
        assert!(prompt.contains("procedencia: destilada de F1.01, F1.02"));
    }

    #[test]
    fn prompt_recorta_diffs_largos() {
        let diff = "a".repeat(10000);
        let pairs = [par("F1.01", "corto", &diff)];
        let prompt = distill_prompt(&pairs, "");
        assert!(prompt.contains('…'));
        assert!(!prompt.contains(&"a".repeat(MAX_DIFF + 1)));
        assert!(prompt.chars().count() < 8000);
    }

    #[test]
    fn prompt_sin_skills_existentes() {
        let prompt = distill_prompt(&[par("F1.01", "f", "+d")], "");
        assert!(prompt.contains("(ninguna)"));
    }

    #[test]
    fn extrae_de_una_valla() {
        let r = "Aquí va:\n```markdown\n---\nname: x\ndescription: d\n---\n# X\n```\n";
        assert_eq!(
            extract_skill_md(r).as_deref(),
            Some("---\nname: x\ndescription: d\n---\n# X\n")
        );
    }

    #[test]
    fn extrae_de_una_valla_con_texto_despues() {
        let r = "```markdown\n---\nname: x\n---\n# X\n```\nEspero que sirva.\n";
        assert_eq!(
            extract_skill_md(r).as_deref(),
            Some("---\nname: x\n---\n# X\n")
        );
    }

    #[test]
    fn extrae_sin_valla() {
        let r = "---\nname: x\ndescription: d\n---\n# X";
        let out = extract_skill_md(r).unwrap();
        assert_eq!(out, "---\nname: x\ndescription: d\n---\n# X\n");
        assert!(out.ends_with('\n'));
    }

    #[test]
    fn sin_frontmatter_es_none() {
        assert_eq!(extract_skill_md("no puedo"), None);
    }
}
