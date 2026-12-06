//! Desglose de una tarea grande en subtareas: prompt para el modelo fuerte, lectura de sus bloques
//! y validación de lo que propone. Es lógica pura: no llama a ningún modelo ni escribe archivos.

use crate::brief::parse_brief;
use crate::lint::{LintIssue, lint_task};
use crate::task::{TaskDef, parse_task};

/// Letras válidas para la subtarea de una madre (`<madre>` + una letra de la `a` a la `h`).
const LETRAS: std::ops::RangeInclusive<char> = 'a'..='h';

/// Prompt para que un modelo fuerte parta `task` en subtareas.
///
/// Si `repair` es `Some((anterior, problemas))`, añade la respuesta anterior y los problemas a corregir.
pub fn split_prompt(
    task: &TaskDef,
    issues: &[LintIssue],
    repair: Option<(&str, &[String])>,
) -> String {
    let mut s = String::new();
    s.push_str(
        "Parte esta tarea en subtareas que un modelo pequeño pueda hacer leyendo solo la subtarea.\n\n",
    );
    s.push_str("Reglas:\n");
    s.push_str("- Máximo 4 archivos en `## Toca`.\n");
    s.push_str("- `## Objetivo` con pasos numerados (al menos 2) y de al menos 300 caracteres.\n");
    s.push_str("- `## Firmas` con el código exacto si la subtarea toca código.\n");
    s.push_str("- `## Tests` con una línea por test: `nombre: qué entra y qué se espera`.\n");
    s.push_str("- `## Contexto` no vacío: qué leer antes de empezar.\n");
    s.push_str("- Primero la lógica pura (con sus tests) y después el cableado.\n");
    s.push_str(
        "- Ids: `<id de la madre>` seguido de una letra de la a a la h (por ejemplo, `F1a`, `F1b`).\n\n",
    );
    s.push_str("Formato de cada subtarea (un archivo):\n");
    s.push_str(
        "- Cabeceras HTML: `<!-- acepta: … -->`, `<!-- modo: aislado -->` y `<!-- depende: … -->`.\n",
    );
    s.push_str("- Título: `# id — título`.\n");
    s.push_str("- Ficha: `**Fase** … · **Ejecutor** haiku · **Talla** S`.\n");
    s.push_str(
        "- Secciones: `## Toca`, `## Contexto`, `## Objetivo`, `## Firmas`, `## Tests`.\n\n",
    );
    s.push_str(
        "Formato de respuesta: un bloque por subtarea. Una línea `<<<ID.md`, el contenido del archivo y una línea `>>>`. Nada fuera de los bloques.\n\n",
    );
    s.push_str("# Problemas del lint\n");
    s.push_str("Cada problema va como `- [regla] mensaje`, por ejemplo `- [objetivo] ...`.\n");
    if issues.is_empty() {
        s.push_str("(ninguno)\n");
    }
    for i in issues {
        s.push_str(&format!("- [{}] {}\n", i.rule, i.message));
    }
    s.push_str("\n# Tarea\n");
    s.push_str(&task.body);
    s.push('\n');
    if let Some((anterior, problemas)) = repair {
        s.push_str("\n# Tu respuesta anterior\n");
        s.push_str(anterior);
        s.push_str("\n\n# Corrige\n");
        for p in problemas {
            s.push_str(&format!("- {p}\n"));
        }
    }
    s
}

/// Bloques `<<<NOMBRE.md … >>>` de una respuesta: (nombre sin extensión, contenido).
///
/// Lo que queda fuera de los bloques se ignora. Un bloque sin cerrar se descarta.
pub fn parse_blocks(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut actual: Option<(String, Vec<&str>)> = None;
    for linea in text.lines() {
        let t = linea.trim();
        match actual.as_mut() {
            None => {
                if let Some(nombre) = t.strip_prefix("<<<") {
                    let nombre = nombre.strip_suffix(".md").unwrap_or(nombre);
                    actual = Some((nombre.to_string(), Vec::new()));
                }
            }
            Some((_, lineas)) => {
                if t == ">>>" {
                    if let Some((nombre, lineas)) = actual.take() {
                        out.push((nombre, lineas.join("\n")));
                    }
                } else {
                    lineas.push(linea);
                }
            }
        }
    }
    out
}

/// Valida las subtareas propuestas. Devuelve las que parsean y los problemas (vacío = aceptadas).
///
/// `exists` dice si una ruta o un id ya existe en el proyecto.
pub fn check_split(
    parent: &TaskDef,
    blocks: &[(String, String)],
    existing: &[TaskDef],
    exists: &dyn Fn(&str) -> bool,
) -> (Vec<TaskDef>, Vec<String>) {
    let mut tasks = Vec::new();
    let mut problemas = Vec::new();
    let mut vistos: Vec<String> = Vec::new();

    if blocks.len() < 2 {
        problemas.push("hacen falta al menos 2 subtareas".to_string());
    }

    for (nombre, contenido) in blocks {
        let letra_valida = nombre
            .strip_prefix(parent.id.as_str())
            .is_some_and(|resto| {
                let mut c = resto.chars();
                matches!((c.next(), c.next()), (Some(l), None) if LETRAS.contains(&l))
            });
        if !letra_valida {
            problemas.push(format!(
                "{nombre}: el id debe ser {} seguido de una letra de la a a la h",
                parent.id
            ));
        }
        if vistos.contains(nombre) || existing.iter().any(|t| t.id == *nombre) || exists(nombre) {
            problemas.push(format!("{nombre}: el id ya existe o está repetido"));
        }
        // Las hermanas anteriores son las ids vistas antes de esta (la propia aún no está en `vistos`).
        let hermanas_previas = vistos.clone();
        vistos.push(nombre.clone());

        let t = match parse_task(nombre, contenido) {
            Ok(t) => t,
            Err(e) => {
                problemas.push(e);
                continue;
            }
        };
        for issue in lint_task(&t, &parse_brief(&t.body), exists) {
            problemas.push(format!("{nombre}: [{}] {}", issue.rule, issue.message));
        }
        for dep in &t.depends {
            let existe = existing.iter().any(|e| e.id == *dep) || hermanas_previas.contains(dep);
            if !existe {
                problemas.push(format!(
                    "{nombre}: depende de {dep}, que no es una tarea existente ni una subtarea anterior"
                ));
            }
        }
        tasks.push(t);
    }
    (tasks, problemas)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Texto de una subtarea válida (talla S, pasa el lint) con la dependencia dada.
    fn valida_texto(id: &str, depende: &str) -> String {
        let objetivo = format!(
            "1. Crea a.rs con una función. {}\n2. Comprueba que compila.",
            "Detalle del paso. ".repeat(20)
        );
        format!(
            "<!-- acepta: cargo test -p pcode-flow split:: -->\n<!-- modo: aislado -->\n<!-- depende: {depende} -->\n\
             # {id} — Crear a\n**Fase** F1 · **Ejecutor** haiku · **Talla** S · **Depende de** —\n\
             ## Toca (los únicos archivos)\n- `a.rs`\n## Contexto\n- nada que leer antes\n\
             ## Objetivo\n{objetivo}\n## Firmas\n```rust\npub fn a();\n```\n\
             ## Tests\n- `crea_a`: tras la tarea existe a.rs con la función\n"
        )
    }

    /// Subtarea válida con id y dependencia dados, como par del bloque.
    fn bloque_valido(id: &str, depende: &str) -> (String, String) {
        (id.to_string(), valida_texto(id, depende))
    }

    fn madre() -> TaskDef {
        parse_task("T1", "<!-- acepta: cargo test -->\n# T1 — madre").unwrap()
    }

    fn sin_existencias(_: &str) -> bool {
        false
    }

    #[test]
    fn prompt_lleva_tarea_problemas_y_formato() {
        let t = madre();
        let issues = vec![LintIssue {
            task: "T1".to_string(),
            rule: "objetivo",
            message: "demasiado corto".to_string(),
        }];
        let p = split_prompt(&t, &issues, None);
        assert!(p.contains(&t.body));
        assert!(p.contains("[objetivo]"));
        assert!(p.contains("<<<"));
    }

    #[test]
    fn prompt_de_reparacion_incluye_la_respuesta_anterior() {
        let t = madre();
        let problemas = vec!["T1a: [objetivo] demasiado corto".to_string()];
        let p = split_prompt(&t, &[], Some(("<<<T1a.md\nx\n>>>", &problemas)));
        assert!(p.contains("# Corrige"));
        assert!(p.contains("T1a: [objetivo] demasiado corto"));
        assert!(p.contains("# Tu respuesta anterior"));
    }

    #[test]
    fn lee_dos_bloques() {
        let texto = "hola\n<<<T1a.md\n<!-- acepta: true -->\n# T1a\n>>>\n<<<T1b.md\nx\n>>>\n";
        assert_eq!(
            parse_blocks(texto),
            vec![
                (
                    "T1a".to_string(),
                    "<!-- acepta: true -->\n# T1a".to_string()
                ),
                ("T1b".to_string(), "x".to_string()),
            ]
        );
    }

    #[test]
    fn bloque_sin_cerrar_se_descarta() {
        assert!(parse_blocks("<<<T1a.md\nx\n").is_empty());
    }

    #[test]
    fn dos_subtareas_validas_pasan() {
        let bloques = vec![bloque_valido("T1a", ""), bloque_valido("T1b", "T1a")];
        let (tareas, problemas) = check_split(&madre(), &bloques, &[], &sin_existencias);
        assert_eq!(tareas.len(), 2);
        assert!(problemas.is_empty(), "{problemas:?}");
    }

    #[test]
    fn una_sola_subtarea_no_vale() {
        let bloques = vec![bloque_valido("T1a", "")];
        let (tareas, problemas) = check_split(&madre(), &bloques, &[], &sin_existencias);
        assert_eq!(tareas.len(), 1);
        assert!(problemas.iter().any(|p| p.contains("al menos 2 subtareas")));
    }

    #[test]
    fn id_que_no_es_de_la_madre() {
        let bloques = vec![bloque_valido("X9", ""), bloque_valido("T1b", "")];
        let (_, problemas) = check_split(&madre(), &bloques, &[], &sin_existencias);
        assert!(
            problemas
                .iter()
                .any(|p| p.contains("X9: el id debe ser T1 seguido de una letra de la a a la h"))
        );
    }

    #[test]
    fn subtarea_que_no_pasa_el_lint() {
        let texto = valida_texto("T1a", "");
        let ini = texto.find("## Objetivo").unwrap();
        let fin = texto.find("## Firmas").unwrap();
        let malo = format!(
            "{}## Objetivo\nCrea a.rs.\n{}",
            &texto[..ini],
            &texto[fin..]
        );
        let bloques = vec![("T1a".to_string(), malo), bloque_valido("T1b", "")];
        let (_, problemas) = check_split(&madre(), &bloques, &[], &sin_existencias);
        assert!(
            problemas
                .iter()
                .any(|p| p.starts_with("T1a") && p.contains("[objetivo]")),
            "{problemas:?}"
        );
    }
}
