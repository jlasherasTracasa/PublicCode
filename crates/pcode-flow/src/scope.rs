//! Alcance de una tarea: qué rutas puede tocar y cuáles de los cambios quedan fuera.
use crate::brief::parse_brief;
use crate::task::TaskDef;

/// Rutas que la tarea puede crear o modificar (vacío = sin lista: no se restringe).
///
/// Si la tarea trae `toca:` en el frontmatter, esas rutas mandan. Si no, se usan las de la
/// sección `## Toca` más las de configuración (`extra`).
pub fn allowed_paths(task: &TaskDef) -> Vec<String> {
    if !task.touches.is_empty() {
        return task.touches.clone();
    }
    let brief = parse_brief(&task.body);
    let mut rutas = brief.touches;
    rutas.extend(brief.extra);
    rutas
}

/// Rutas cambiadas que quedan fuera de `allowed`.
///
/// Devuelve las rutas ordenadas y sin repetir. Una ruta está permitida si es igual a una entrada
/// de `allowed`, si una entrada acaba en `/` y la ruta empieza por ella, si es `Cargo.lock`, o si
/// es el informe de la propia tarea (`informes/<task_id>.md`, exacto: con un prefijo, `T1` dejaría
/// escribir `informes/T10.md`). Con `allowed` vacío no hay restricción.
pub fn outside_scope(changed: &[String], allowed: &[String], task_id: &str) -> Vec<String> {
    if allowed.is_empty() {
        return Vec::new();
    }
    let informe = format!("informes/{task_id}.md");
    let mut fuera: Vec<String> = changed
        .iter()
        .filter(|ruta| {
            let permitida = allowed
                .iter()
                .any(|x| ruta.as_str() == x || (x.ends_with('/') && ruta.starts_with(x.as_str())))
                || ruta.as_str() == "Cargo.lock"
                || **ruta == informe;
            !permitida
        })
        .cloned()
        .collect();
    fuera.sort();
    fuera.dedup();
    fuera
}

/// ¿Comparten algún archivo dos listas de rutas?
///
/// Hay choque si las rutas son iguales, o si una acaba en `/` y la otra empieza por ella.
/// Con cualquiera de las dos listas vacía devuelve `false`.
pub fn overlap(a: &[String], b: &[String]) -> bool {
    a.iter().any(|x| {
        b.iter().any(|y| {
            x == y
                || (x.ends_with('/') && y.starts_with(x.as_str()))
                || (y.ends_with('/') && x.starts_with(y.as_str()))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::{Mode, parse_task};

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn fuera_de_la_lista() {
        let r = outside_scope(
            &v(&["src/a.rs", "src/b.rs", "informes/T1.md", "Cargo.lock"]),
            &v(&["src/a.rs"]),
            "T1",
        );
        assert_eq!(r, v(&["src/b.rs"]));
    }

    #[test]
    fn carpeta_cubre_su_contenido() {
        assert!(outside_scope(&v(&["web/x.js"]), &v(&["web/"]), "T1").is_empty());
    }

    #[test]
    fn sin_lista_no_se_restringe() {
        assert!(outside_scope(&v(&["cualquiera"]), &[], "T1").is_empty());
    }

    #[test]
    fn informe_de_otra_tarea_no_vale() {
        let r = outside_scope(&v(&["informes/T2.md"]), &v(&["src/a.rs"]), "T1");
        assert_eq!(r, v(&["informes/T2.md"]));
        let r = outside_scope(&v(&["informes/T10.md"]), &v(&["src/a.rs"]), "T1");
        assert_eq!(r, v(&["informes/T10.md"]));
    }

    #[test]
    fn permitidas_del_frontmatter() {
        let t = parse_task(
            "x",
            "---\nacepta: cargo test\ntoca: [a.rs, b/]\n---\n## Toca\n- `otra.rs`\n",
        )
        .unwrap();
        assert_eq!(allowed_paths(&t), v(&["a.rs", "b/"]));
    }

    #[test]
    fn permitidas_de_la_seccion_toca() {
        let t = TaskDef {
            id: "T1".into(),
            accept: "cargo test".into(),
            mode: Mode::Kernel,
            depends: vec![],
            touches: vec![],
            backend: None,
            skills: vec![],
            budget_minutes: None,
            body: "# T1\n\n## Toca\n\n- `src/a.rs`\n- `Cargo.toml`\n".into(),
        };
        let r = allowed_paths(&t);
        assert!(r.contains(&"src/a.rs".to_string()));
        assert!(r.contains(&"Cargo.toml".to_string()));
    }

    #[test]
    fn solape_por_carpeta_y_por_igualdad() {
        assert!(overlap(&v(&["src/a.rs"]), &v(&["src/"])));
        assert!(!overlap(&v(&["a.rs"]), &v(&["b.rs"])));
    }
}
