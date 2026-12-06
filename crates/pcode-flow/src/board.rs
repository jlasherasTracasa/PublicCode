//! Tablero del plan: situación de cada tarea (hecha, en marcha, lista, esperando…) y qué tareas desbloquean más.
use crate::events::{FlowState, TaskState};
use crate::task::{Mode, TaskDef};
use std::collections::{HashMap, HashSet};

/// Situación de una tarea en el tablero.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub enum Cell {
    /// Tiene informe o está integrada.
    Done,
    /// Se está ejecutando o ya pasó la aceptación y espera integración.
    Running,
    /// Sus dependencias están hechas: se puede lanzar.
    Ready,
    /// Espera a estas dependencias (ordenadas).
    Waiting(Vec<String>),
    /// Lista, pero la hace el coordinador.
    Coordinator,
    /// Bloqueada, con el motivo.
    Stuck(String),
}

/// Fila del tablero.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct BoardRow {
    /// Id de la tarea.
    pub id: String,
    /// Situación de la tarea.
    pub cell: Cell,
    /// Intentos registrados en el estado del flujo.
    pub attempts: u32,
    /// Tareas no hechas que dependen de esta, directa o indirectamente.
    pub unblocks: usize,
}

/// Calcula el tablero.
pub fn board(tasks: &[TaskDef], done: &HashSet<String>, state: &FlowState) -> Vec<BoardRow> {
    let ids: HashSet<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
    let is_done = |id: &str| done.contains(id) || state.state(id) == TaskState::Integrated;

    let mut rows = Vec::with_capacity(tasks.len());
    for t in tasks {
        let st = state.state(&t.id);
        let cell = if is_done(&t.id) {
            Cell::Done
        } else if let TaskState::Blocked(m) = &st {
            Cell::Stuck(m.clone())
        } else if matches!(st, TaskState::Running(_) | TaskState::Accepted) {
            Cell::Running
        } else {
            let mut esperan: Vec<String> = t
                .depends
                .iter()
                .filter(|d| !is_done(d.as_str()))
                .cloned()
                .collect();
            esperan.sort();
            if !esperan.is_empty() {
                Cell::Waiting(esperan)
            } else if t.mode == Mode::Coordinator {
                Cell::Coordinator
            } else {
                Cell::Ready
            }
        };
        rows.push(BoardRow {
            id: t.id.clone(),
            cell,
            attempts: state.attempts.get(&t.id).copied().unwrap_or(0),
            unblocks: 0,
        });
    }

    // Dependientes directos de cada tarea no hecha (solo dependencias que existen).
    let mut dependientes: HashMap<&str, Vec<&str>> = HashMap::new();
    for t in tasks.iter().filter(|t| !is_done(&t.id)) {
        for d in t.depends.iter().filter(|d| ids.contains(d.as_str())) {
            dependientes
                .entry(d.as_str())
                .or_default()
                .push(t.id.as_str());
        }
    }
    for row in &mut rows {
        row.unblocks = alcance(&row.id, &dependientes);
    }
    rows
}

/// Cuántas tareas dependen de `origen`, directa o indirectamente (sin contarla a ella misma).
fn alcance(origen: &str, dependientes: &HashMap<&str, Vec<&str>>) -> usize {
    let mut vistos: HashSet<&str> = HashSet::new();
    let mut pila = vec![origen];
    while let Some(x) = pila.pop() {
        for &y in dependientes.get(x).into_iter().flatten() {
            if y != origen && vistos.insert(y) {
                pila.push(y);
            }
        }
    }
    vistos.len()
}

/// Las `n` tareas listas que más desbloquean.
pub fn next(rows: &[BoardRow], n: usize) -> Vec<&BoardRow> {
    let mut listas: Vec<&BoardRow> = rows.iter().filter(|r| r.cell == Cell::Ready).collect();
    listas.sort_by(|a, b| b.unblocks.cmp(&a.unblocks).then_with(|| a.id.cmp(&b.id)));
    listas.truncate(n);
    listas
}

/// Tablero en texto.
pub fn render_board(rows: &[BoardRow]) -> String {
    let hechas = rows.iter().filter(|r| r.cell == Cell::Done).count();
    let en_marcha = rows.iter().filter(|r| r.cell == Cell::Running).count();
    let listas = rows.iter().filter(|r| r.cell == Cell::Ready).count();
    let esperando = rows
        .iter()
        .filter(|r| matches!(r.cell, Cell::Waiting(_)))
        .count();
    let coordinador = rows.iter().filter(|r| r.cell == Cell::Coordinator).count();
    let atascadas = rows
        .iter()
        .filter(|r| matches!(r.cell, Cell::Stuck(_)))
        .count();

    let mut out = format!(
        "hechas {hechas} · en marcha {en_marcha} · listas {listas} · esperando {esperando} · coordinador {coordinador} · atascadas {atascadas}\n\n"
    );
    let pendientes: Vec<&BoardRow> = rows.iter().filter(|r| r.cell != Cell::Done).collect();
    if pendientes.is_empty() {
        out.push_str("Todo hecho.\n");
    }
    for r in pendientes {
        let linea = match &r.cell {
            Cell::Done => continue,
            Cell::Running => format!("⏳ {} (intento {})", r.id, r.attempts),
            Cell::Ready => format!("▶ {}", r.id),
            Cell::Waiting(de) => format!("… {} — espera a {}", r.id, de.join(", ")),
            Cell::Coordinator => format!("⚠ {} — la hace el coordinador", r.id),
            Cell::Stuck(motivo) => format!("✗ {} — {motivo}", r.id),
        };
        out.push_str(&linea);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::FlowEvent;

    fn tarea(id: &str, deps: &[&str], mode: Mode) -> TaskDef {
        TaskDef {
            id: id.into(),
            accept: "true".into(),
            mode,
            depends: deps.iter().map(|d| d.to_string()).collect(),
            touches: vec![],
            backend: None,
            skills: vec![],
            budget_minutes: None,
            body: String::new(),
        }
    }

    fn ejemplo() -> Vec<TaskDef> {
        vec![
            tarea("A", &[], Mode::Kernel),
            tarea("B", &["A"], Mode::Kernel),
            tarea("C", &["B"], Mode::Kernel),
            tarea("D", &[], Mode::Coordinator),
        ]
    }

    #[test]
    fn lista_y_esperando() {
        let rows = board(&ejemplo(), &HashSet::new(), &FlowState::default());
        assert_eq!(rows[0].cell, Cell::Ready);
        assert_eq!(rows[1].cell, Cell::Waiting(vec!["A".to_string()]));
    }

    #[test]
    fn hecha_por_informe_o_integrada() {
        let tasks = vec![tarea("A", &[], Mode::Kernel), tarea("B", &[], Mode::Kernel)];
        let done: HashSet<String> = ["A".to_string()].into_iter().collect();
        let state = FlowState::replay(&[FlowEvent::Integrada {
            tarea: "B".into(),
            commit: "x".into(),
        }]);
        let rows = board(&tasks, &done, &state);
        assert_eq!(
            (rows[0].cell.clone(), rows[1].cell.clone()),
            (Cell::Done, Cell::Done)
        );
    }

    #[test]
    fn bloqueada_lleva_el_motivo() {
        let state = FlowState::replay(&[FlowEvent::Bloqueada {
            tarea: "A".into(),
            motivo: "sin credenciales".into(),
        }]);
        let rows = board(&ejemplo(), &HashSet::new(), &state);
        assert_eq!(rows[0].cell, Cell::Stuck("sin credenciales".to_string()));
    }

    #[test]
    fn desbloquea_cuenta_transitivas() {
        let rows = board(&ejemplo(), &HashSet::new(), &FlowState::default());
        assert_eq!(rows[0].unblocks, 2);
        assert_eq!(rows[1].unblocks, 1);
        assert_eq!(rows[2].unblocks, 0);
    }

    #[test]
    fn siguiente_ordena_por_desbloqueo() {
        // b desbloquea c; z, y e y no desbloquean nada: primero b, luego y, z por id.
        let tasks = vec![
            tarea("z", &[], Mode::Kernel),
            tarea("y", &[], Mode::Kernel),
            tarea("b", &[], Mode::Kernel),
            tarea("c", &["b"], Mode::Kernel),
        ];
        let rows = board(&tasks, &HashSet::new(), &FlowState::default());
        let ids: Vec<&str> = next(&rows, 5).iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["b", "y", "z"]);
    }

    #[test]
    fn coordinador_no_es_lista() {
        let tasks = vec![
            tarea("A", &[], Mode::Kernel),
            tarea("D", &[], Mode::Coordinator),
        ];
        let rows = board(&tasks, &HashSet::new(), &FlowState::default());
        let ids: Vec<&str> = next(&rows, 5).iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["A"]);
        assert_eq!(rows[1].cell, Cell::Coordinator);
    }

    #[test]
    fn render_resume_y_explica() {
        let rows = board(&ejemplo(), &HashSet::new(), &FlowState::default());
        assert_eq!(
            render_board(&rows),
            "hechas 0 · en marcha 0 · listas 1 · esperando 2 · coordinador 1 · atascadas 0\n\n▶ A\n… B — espera a A\n… C — espera a B\n⚠ D — la hace el coordinador\n"
        );
    }
}
