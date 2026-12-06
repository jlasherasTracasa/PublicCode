//! Estado del flujo del proyecto para la API: lee `tareas/`, `informes/` y `.pcode/flow.db`.
//! Solo lee el estado (o pide parar); nunca ejecuta el flujo dentro del demonio.
use pcode_flow::{FlowState, Mode, TaskDef, TaskState};
use pcode_protocol::{FlowStatusResult, TaskDto};
use std::collections::HashSet;
use std::path::Path;

/// Nombre del estado de una tarea para la API.
fn estado_nombre(id: &str, state: &FlowState, done: &HashSet<String>) -> &'static str {
    if done.contains(id) {
        return "done";
    }
    match state.state(id) {
        TaskState::Pending => "pending",
        TaskState::Running(_) => "running",
        TaskState::Accepted => "accepted",
        TaskState::Integrated => "integrated",
        TaskState::Blocked(_) => "blocked",
    }
}

/// Tareas con su estado, listas para la API.
pub fn task_dtos(tasks: &[TaskDef], state: &FlowState, done: &HashSet<String>) -> Vec<TaskDto> {
    tasks
        .iter()
        .map(|t| TaskDto {
            id: t.id.clone(),
            state: estado_nombre(&t.id, state, done).to_string(),
            attempts: state.attempts.get(&t.id).copied().unwrap_or(0),
        })
        .collect()
}

/// Estado del flujo del proyecto `repo` (lee `tareas/`, `informes/` y `.pcode/flow.db`).
pub fn flow_status(repo: &Path, running: bool) -> Result<FlowStatusResult, String> {
    let carpeta = repo.join("tareas");
    let tasks = if carpeta.is_dir() {
        pcode_flow::task::load_dir(&carpeta)?
    } else {
        vec![]
    };
    let base = repo.join(".pcode").join("flow.db");
    let eventos = if base.exists() {
        let store = pcode_store::Store::open(&base).map_err(|e| e.to_string())?;
        let sesion = store
            .sessions(50)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|s| s.task == "flujo");
        match sesion {
            Some(s) => pcode_flow::events::load(&store, s.id).map_err(|e| e.to_string())?,
            None => vec![],
        }
    } else {
        vec![]
    };
    let state = FlowState::replay(&eventos);
    let done: HashSet<String> = tasks
        .iter()
        .filter(|t| {
            pcode_flow::task::report_done(&repo.join("informes").join(format!("{}.md", t.id)))
        })
        .map(|t| t.id.clone())
        .collect();
    let dtos = task_dtos(&tasks, &state, &done);
    let needs_coordinator = tasks
        .iter()
        .zip(dtos.iter())
        .filter(|(t, d)| {
            t.mode == Mode::Coordinator && d.state != "done" && d.state != "integrated"
        })
        .map(|(t, _)| t.id.clone())
        .collect();
    Ok(FlowStatusResult {
        tasks: dtos,
        needs_coordinator,
        running,
    })
}

/// Tareas cuyo estado o intentos cambiaron entre dos lecturas.
pub fn changed(prev: &[TaskDto], now: &[TaskDto]) -> Vec<TaskDto> {
    now.iter()
        .filter(|n| prev.iter().find(|p| p.id == n.id) != Some(*n))
        .cloned()
        .collect()
}

/// Pide parar el flujo (archivo `.pcode/STOP`).
pub fn request_stop(repo: &Path) -> Result<(), String> {
    let dir = repo.join(".pcode");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    std::fs::File::create(dir.join("STOP"))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcode_flow::FlowEvent;
    use pcode_flow::task::parse_task;

    /// Crea un repo temporal con `tareas/<id>.md` por cada par (id, texto).
    fn repo_con(tareas: &[(&str, &str)]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("tareas")).unwrap();
        for (id, texto) in tareas {
            std::fs::write(d.path().join("tareas").join(format!("{id}.md")), texto).unwrap();
        }
        d
    }

    fn dto(id: &str, state: &str, attempts: u32) -> TaskDto {
        TaskDto {
            id: id.into(),
            state: state.into(),
            attempts,
        }
    }

    #[test]
    fn estado_sin_base_de_datos() {
        let d = repo_con(&[
            ("a", "<!-- acepta: true -->\n# a\n"),
            (
                "b",
                "<!-- acepta: true -->\n<!-- modo: coordinador -->\n# b\n",
            ),
        ]);
        std::fs::create_dir_all(d.path().join("informes")).unwrap();
        std::fs::write(d.path().join("informes").join("a.md"), "# a\n").unwrap();
        let r = flow_status(d.path(), false).unwrap();
        assert_eq!(r.tasks, vec![dto("a", "done", 0), dto("b", "pending", 0)]);
        assert_eq!(r.needs_coordinator, vec!["b".to_string()]);
        assert!(!r.running);
        assert!(!d.path().join(".pcode").exists());
    }

    #[test]
    fn estado_sin_carpeta_de_tareas() {
        let d = tempfile::tempdir().unwrap();
        let r = flow_status(d.path(), true).unwrap();
        assert!(r.tasks.is_empty());
        assert!(r.needs_coordinator.is_empty());
        assert!(r.running);
    }

    #[test]
    fn estado_lee_los_eventos() {
        let d = repo_con(&[("a", "<!-- acepta: true -->\n# a\n")]);
        let store = pcode_store::Store::open(&d.path().join(".pcode/flow.db")).unwrap();
        let sid = store.create_session("flujo", "flujo").unwrap();
        pcode_flow::events::persist(
            &store,
            sid,
            &FlowEvent::Lanzada {
                tarea: "a".into(),
                intento: 1,
                backend: "b".into(),
            },
        )
        .unwrap();
        drop(store);
        let r = flow_status(d.path(), false).unwrap();
        assert_eq!(r.tasks, vec![dto("a", "running", 1)]);
    }

    #[test]
    fn dto_por_estado() {
        let tareas = vec![
            parse_task("a", "<!-- acepta: true -->\n").unwrap(),
            parse_task("b", "<!-- acepta: true -->\n").unwrap(),
        ];
        let state = FlowState::replay(&[
            FlowEvent::Integrada {
                tarea: "a".into(),
                commit: "x".into(),
            },
            FlowEvent::Bloqueada {
                tarea: "b".into(),
                motivo: "m".into(),
            },
        ]);
        let r = task_dtos(&tareas, &state, &HashSet::new());
        assert_eq!(r, vec![dto("a", "integrated", 0), dto("b", "blocked", 0)]);
    }

    #[test]
    fn cambios_entre_lecturas() {
        let prev = vec![dto("a", "pending", 0)];
        let now = vec![dto("a", "running", 1), dto("b", "pending", 0)];
        assert_eq!(changed(&prev, &now), now);
        assert!(changed(&now, &now).is_empty());
    }

    #[test]
    fn parar_crea_el_archivo() {
        let d = tempfile::tempdir().unwrap();
        request_stop(d.path()).unwrap();
        assert!(d.path().join(".pcode").join("STOP").is_file());
    }
}
