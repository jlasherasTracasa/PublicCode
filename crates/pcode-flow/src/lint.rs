//! Reglas del lint de tareas: lo que necesita una tarea para que un modelo pequeño la acabe sin ambigüedades.
//!
//! Son las mismas reglas que `calidad` en `tools/tareas/generar.py`. No lee el disco: la existencia
//! de las rutas citadas entra por el parámetro `exists`.

use crate::brief::{Brief, lines_outside_code, parse_brief};
use crate::task::TaskDef;
use std::collections::HashSet;

/// Número máximo de rutas en la sección `Toca`.
pub const MAX_TOUCHES: usize = 4;
/// Longitud mínima, en caracteres, del `Objetivo` de una tarea abierta.
pub const MIN_OBJECTIVE: usize = 300;
/// Longitud máxima, en caracteres, de objetivo + firmas + ejemplo + notas.
pub const MAX_TEXT: usize = 7000;
/// Longitud mínima, en caracteres, de la descripción de un test.
pub const MIN_TEST_DESC: usize = 12;

/// Extensiones de archivos de código (si se tocan, la tarea necesita firmas).
const EXT_CODIGO: [&str; 9] = [
    ".rs", ".ts", ".tsx", ".js", ".jsx", ".py", ".kt", ".sh", ".ps1",
];

/// Un problema de una tarea.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct LintIssue {
    /// Id de la tarea con el problema.
    #[serde(rename = "tarea")]
    pub task: String,
    /// Regla incumplida: `acepta`, `pendiente`, `coordinador`, `talla`, `toca`, `contexto`, `objetivo`, `longitud`, `firmas`, `tests` o `rutas`.
    #[serde(rename = "regla")]
    pub rule: &'static str,
    /// Explicación en español de qué hay que arreglar.
    #[serde(rename = "mensaje")]
    pub message: String,
}

/// Problemas de una tarea. `exists` dice si una ruta citada existe en el proyecto.
pub fn lint_task(t: &TaskDef, b: &Brief, exists: &dyn Fn(&str) -> bool) -> Vec<LintIssue> {
    let mut out = Vec::new();
    let mut e = |regla: &'static str, mensaje: String| {
        out.push(LintIssue {
            task: t.id.clone(),
            rule: regla,
            message: mensaje,
        });
    };

    let compacta: String = t.accept.chars().filter(|c| !c.is_whitespace()).collect();
    if t.accept.trim().lines().count() > 1 {
        e("acepta", "`acepta` debe ocupar una sola línea".to_string());
    }
    if compacta.contains("||true") || compacta.ends_with(";true") {
        e(
            "acepta",
            "`acepta` no puede acabar siempre en éxito (`|| true`)".to_string(),
        );
    }
    // Solo cuenta la marca fuera de bloques y de código en línea: citarla (`PENDIENTE:`) no es dejarla.
    let marca_suelta = lines_outside_code(&t.body).iter().any(|l| {
        l.split('`')
            .step_by(2)
            .any(|trozo| trozo.contains("PENDIENTE:"))
    });
    if marca_suelta {
        e(
            "pendiente",
            "quedan partes sin rellenar (`PENDIENTE:`)".to_string(),
        );
    }

    if b.executor == "coordinador" {
        if b.coordinator_reason.is_none() {
            e(
                "coordinador",
                "una tarea de coordinador explica en `> **Por qué es del coordinador:**` por qué no puede hacerla un modelo pequeño".to_string(),
            );
        }
        return out;
    }

    if !matches!(b.size.as_deref(), Some("S") | Some("M")) {
        e(
            "talla",
            "falta `Talla` S (≤ 30 min) o M (30–90 min); si es L, desgránala en subtareas"
                .to_string(),
        );
    }

    if b.touches.is_empty() && !b.closing {
        e(
            "toca",
            "`Toca` está vacío: solo vale en una tarea de cierre con subtareas".to_string(),
        );
    }
    if b.touches.len() > MAX_TOUCHES {
        e(
            "toca",
            format!(
                "`Toca` tiene {} rutas (máximo {MAX_TOUCHES}): desgránala",
                b.touches.len()
            ),
        );
    }
    let mut vistas = HashSet::new();
    for ruta in &b.touches {
        if !vistas.insert(ruta.as_str()) {
            e("toca", format!("`{ruta}` aparece repetido en `Toca`"));
        }
    }
    let texto = format!("{}\n{}\n{}", b.objective, b.signatures, b.notes);
    for ruta in &b.touches {
        let nombre = ruta.rsplit('/').next().unwrap_or(ruta.as_str());
        if !texto.contains(nombre) {
            e(
                "toca",
                format!(
                    "`{ruta}` está en `Toca` pero ni el objetivo ni las firmas dicen qué hacer en él"
                ),
            );
        }
    }

    if b.context.is_empty() {
        e(
            "contexto",
            "falta `Contexto`: qué leer (archivo y función) antes de empezar".to_string(),
        );
    }

    if !b.closing {
        let pasos = b.objective.lines().filter(|l| es_paso(l)).count();
        let largo = b.objective.trim().chars().count();
        if largo < MIN_OBJECTIVE || pasos < 2 {
            e(
                "objetivo",
                format!(
                    "`Objetivo` demasiado abierto: pasos numerados (≥ 2) y al menos {MIN_OBJECTIVE} caracteres (tiene {pasos} pasos y {largo})"
                ),
            );
        }
    }

    let total = b.objective.chars().count()
        + b.signatures.chars().count()
        + b.example.chars().count()
        + b.notes.chars().count();
    if total > MAX_TEXT {
        e(
            "longitud",
            format!("tarea demasiado larga ({total} caracteres > {MAX_TEXT}): desgránala"),
        );
    }

    let codigo = b
        .touches
        .iter()
        .any(|r| EXT_CODIGO.iter().any(|ext| r.ends_with(ext)));
    if codigo && b.signatures.is_empty() && !b.no_signatures {
        e(
            "firmas",
            "toca código y no tiene `Firmas` (o una línea `Sin firmas: motivo` si no añade API)"
                .to_string(),
        );
    }

    for x in &b.tests {
        if x.trim_start().starts_with('(') {
            continue;
        }
        let (nombre, desc) = x.split_once(':').unwrap_or((x.as_str(), ""));
        let nombre = nombre.trim();
        let nombre_ok = nombre
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_');
        if !nombre_ok {
            e("tests", format!("test con nombre no válido: `{nombre}`"));
        }
        if desc.trim().chars().count() < MIN_TEST_DESC {
            e(
                "tests",
                format!(
                    "el test `{nombre}` no dice qué comprueba (`nombre: qué entra y qué se espera`)"
                ),
            );
        }
    }

    for palabra in b
        .context
        .join(" ")
        .split(|c: char| c.is_whitespace() || "(),`".contains(c))
    {
        let palabra = palabra.trim_end_matches(['.', ',', ':', ';']);
        // `.pcode/` es el estado del proyecto en marcha (base de datos, informes): no está en el repo.
        if !palabra.contains('/')
            || palabra.contains('*')
            || palabra.contains('<')
            || palabra.starts_with(".pcode/")
        {
            continue;
        }
        let ultimo = palabra.rsplit('/').next().unwrap_or("");
        if !(ultimo.contains('.') || palabra.ends_with('/')) {
            continue;
        }
        if !exists(palabra) {
            e(
                "rutas",
                format!("`Contexto` cita `{palabra}`, que no existe en el proyecto"),
            );
        }
    }

    out
}

/// `true` si la línea es un paso numerado (sin espacios iniciales, cifras seguidas de `. `).
fn es_paso(linea: &str) -> bool {
    let t = linea.trim_start();
    let digitos = t.chars().take_while(|c| c.is_ascii_digit()).count();
    digitos > 0 && t[digitos..].starts_with(". ")
}

/// Problemas de todas las tareas abiertas (las de `done` se saltan).
///
/// Una ruta también cuenta como existente si la declara `Toca` o `(configuración)` de alguna tarea de la lista.
pub fn lint_all(
    tasks: &[TaskDef],
    done: &HashSet<String>,
    exists: &dyn Fn(&str) -> bool,
) -> Vec<LintIssue> {
    let briefs: Vec<Brief> = tasks.iter().map(|t| parse_brief(&t.body)).collect();
    let conocidas: HashSet<&str> = briefs
        .iter()
        .flat_map(|b| b.touches.iter().chain(b.extra.iter()))
        .map(String::as_str)
        .collect();
    let existe = |ruta: &str| conocidas.contains(ruta) || exists(ruta);
    tasks
        .iter()
        .zip(&briefs)
        .filter(|(t, _)| !done.contains(&t.id) && !is_closed_or_draft(t))
        .flat_map(|(t, b)| lint_task(t, b, &existe))
        .collect()
}

/// Si la tarea está sustituida, descartada o es un esbozo: el generador lo marca con
/// `> **Tarea sustituida…: no la ejecutes.**`, `> **Tarea descartada…**` o `> **Esbozo: no la ejecutes todavía.**`.
/// Esas tareas no se ejecutan, así que tampoco se revisan (igual que `generar.py --comprobar`).
pub fn is_closed_or_draft(t: &TaskDef) -> bool {
    t.body.lines().any(|l| {
        let l = l.trim_start();
        l.starts_with("> **Tarea sustituida")
            || l.starts_with("> **Tarea descartada")
            || l.starts_with("> **Esbozo:")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::Mode;

    /// Tarea con todas las secciones; `firmas` es `None` si no hay sección `Firmas`.
    fn secciones_con(objetivo: &str, firmas: Option<&str>) -> String {
        let mut s = format!(
            "## Toca (los únicos archivos)\n- `a.rs`\n## Contexto\n- nada que leer antes\n## Objetivo\n{objetivo}\n"
        );
        if let Some(f) = firmas {
            s.push_str(&format!("## Firmas\n```rust\n{f}\n```\n"));
        }
        s.push_str("## Tests\n- `crea_a`: tras la tarea existe a.rs con la función\n");
        s
    }

    /// Objetivo válido: dos pasos y más de 300 caracteres.
    fn objetivo_largo() -> String {
        format!(
            "1. Crea a.rs con una función. {}\n2. Comprueba que compila.",
            "Detalle del paso. ".repeat(20)
        )
    }

    /// Envuelve unas secciones en una tarea abierta de la talla S.
    fn cuerpo(id: &str, secciones: &str) -> TaskDef {
        let body = format!(
            "# {id} — Crear a\n**Fase** F1 · **Ejecutor** haiku · **Talla** S · **Depende de** —\n{secciones}"
        );
        TaskDef {
            id: id.to_string(),
            accept: "test -f a.rs".to_string(),
            mode: Mode::Isolated,
            depends: vec![],
            touches: vec![],
            backend: None,
            skills: vec![],
            budget_minutes: None,
            body,
        }
    }

    /// Tarea válida para los tests.
    fn valida(id: &str) -> TaskDef {
        cuerpo(id, &secciones_con(&objetivo_largo(), Some("pub fn a();")))
    }

    /// Reglas incumplidas, sin que ninguna ruta exista en el disco.
    fn reglas(t: &TaskDef) -> Vec<&'static str> {
        lint_task(t, &parse_brief(&t.body), &|_: &str| false)
            .iter()
            .map(|i| i.rule)
            .collect()
    }

    #[test]
    fn tarea_valida_sin_problemas() {
        let t = valida("a");
        assert!(lint_task(&t, &parse_brief(&t.body), &|_: &str| false).is_empty());
    }

    #[test]
    fn acepta_que_siempre_pasa() {
        let mut t = valida("a");
        t.accept = "cargo test || true".to_string();
        assert!(reglas(&t).contains(&"acepta"));
    }

    #[test]
    fn objetivo_corto_o_sin_pasos() {
        let corto = cuerpo("a", &secciones_con("Crea a.rs.", Some("pub fn a();")));
        assert!(reglas(&corto).contains(&"objetivo"));
        let sin_pasos = cuerpo(
            "a",
            &secciones_con(&"Detalle del paso. ".repeat(30), Some("pub fn a();")),
        );
        assert!(reglas(&sin_pasos).contains(&"objetivo"));
    }

    #[test]
    fn codigo_sin_firmas() {
        let t = cuerpo("a", &secciones_con(&objetivo_largo(), None));
        assert!(reglas(&t).contains(&"firmas"));
    }

    #[test]
    fn toca_no_mencionado() {
        let secciones = secciones_con(&objetivo_largo(), Some("pub fn a();"))
            .replace("- `a.rs`\n", "- `a.rs`\n- `b.rs`\n");
        let t = cuerpo("a", &secciones);
        assert!(reglas(&t).contains(&"toca"));
    }

    #[test]
    fn mas_de_cuatro_archivos() {
        let secciones = secciones_con(&objetivo_largo(), Some("pub fn a();")).replace(
            "- `a.rs`\n",
            "- `a.rs`\n- `b.rs`\n- `c.rs`\n- `d.rs`\n- `e.rs`\n",
        );
        let t = cuerpo("a", &secciones);
        assert!(reglas(&t).contains(&"toca"));
    }

    #[test]
    fn test_sin_descripcion() {
        let secciones = secciones_con(&objetivo_largo(), Some("pub fn a();")).replace(
            "- `crea_a`: tras la tarea existe a.rs con la función\n",
            "- `x: corto`\n",
        );
        let t = cuerpo("a", &secciones);
        assert!(reglas(&t).contains(&"tests"));
    }

    #[test]
    fn coordinador_sin_motivo() {
        let mut t = valida("a");
        t.body = t
            .body
            .replace("**Ejecutor** haiku", "**Ejecutor** coordinador");
        assert_eq!(reglas(&t), vec!["coordinador"]);
    }

    #[test]
    fn cierre_con_toca_vacio_vale() {
        let t = cuerpo(
            "a",
            "## Contexto\n- nada que leer antes\n## Subtareas\n- a1\n",
        );
        let reglas = reglas(&t);
        assert!(!reglas.contains(&"toca"));
        assert!(!reglas.contains(&"objetivo"));
        assert!(reglas.is_empty());
    }

    #[test]
    fn ruta_de_contexto_que_no_existe() {
        let secciones = secciones_con(&objetivo_largo(), Some("pub fn a();"))
            .replace("- nada que leer antes\n", "- src/no.rs (función x)\n");
        let t = cuerpo("a", &secciones);
        assert!(reglas(&t).contains(&"rutas"));
    }

    #[test]
    fn pendiente_sin_rellenar() {
        let mut t = valida("a");
        t.body.push_str("PENDIENTE: falta el paso de tests\n");
        assert!(reglas(&t).contains(&"pendiente"));
    }

    #[test]
    fn lint_all_salta_las_hechas() {
        let mut t = valida("x");
        t.accept = "cargo test || true".to_string();
        let hechas: HashSet<String> = ["x".to_string()].into_iter().collect();
        assert!(lint_all(std::slice::from_ref(&t), &hechas, &|_: &str| false).is_empty());
        assert!(!lint_all(&[t], &HashSet::new(), &|_: &str| false).is_empty());
    }

    #[test]
    fn pendiente_citado_o_en_bloque_no_cuenta() {
        let mut t = valida("a");
        t.body
            .push_str("Marca con `PENDIENTE:` y con `- PENDIENTE: `ruta``.\n");
        t.body
            .push_str("\n````\n## Toca\n- PENDIENTE: ruta\n```rust\n// x\n```\n````\n");
        assert!(!reglas(&t).contains(&"pendiente"), "{:?}", reglas(&t));
        assert!(
            parse_brief(&t.body).touches == parse_brief(&valida("a").body).touches,
            "un `## Toca` dentro de un bloque no es una sección"
        );
    }

    #[test]
    fn rutas_de_pcode_no_se_comprueban() {
        let secciones = secciones_con(&objetivo_largo(), Some("pub fn a();")).replace(
            "## Contexto\n",
            "## Contexto\n\n- `.pcode/flow.db` (eventos)\n",
        );
        let t = cuerpo("a", &secciones);
        assert!(!reglas(&t).contains(&"rutas"), "{:?}", reglas(&t));
    }

    #[test]
    fn lint_all_salta_sustituidas_y_esbozos() {
        for aviso in [
            "> **Tarea sustituida por y: no la ejecutes.** Motivo.",
            "> **Tarea descartada: no la ejecutes.** Motivo.",
            "> **Esbozo: no la ejecutes todavía.** Falta desgranarla.",
        ] {
            let mut t = valida("x");
            t.accept = "cargo test || true".to_string();
            t.body = format!("{aviso}\n\n{}", t.body);
            assert!(is_closed_or_draft(&t), "{aviso}");
            assert!(lint_all(&[t], &HashSet::new(), &|_: &str| false).is_empty());
        }
        assert!(!is_closed_or_draft(&valida("y")));
    }
}
