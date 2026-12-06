//! Informe final de un flujo en Markdown (puro: el estado sale de los eventos, sin leer disco ni reloj).
use crate::budget::FlowBudget;
use crate::events::{FlowEvent, FlowState, TaskState};
use crate::task::{Mode, TaskDef};
use std::collections::HashMap;

/// Primera línea de un texto (cadena vacía si no tiene).
fn primera_linea(s: &str) -> &str {
    s.lines().next().unwrap_or("")
}

/// Informe final del flujo en Markdown.
pub fn flow_report(tasks: &[TaskDef], events: &[FlowEvent], budget: &FlowBudget) -> String {
    let st = FlowState::replay(events);
    // Último backend lanzado, último commit integrado y último fallo (primera línea) por tarea.
    let mut backend: HashMap<&str, &str> = HashMap::new();
    let mut commit: HashMap<&str, &str> = HashMap::new();
    let mut fallo: HashMap<&str, &str> = HashMap::new();
    for e in events {
        match e {
            FlowEvent::Lanzada {
                tarea, backend: b, ..
            } => {
                backend.insert(tarea.as_str(), b.as_str());
            }
            FlowEvent::Integrada { tarea, commit: c } => {
                commit.insert(tarea.as_str(), c.as_str());
            }
            FlowEvent::AceptacionFallo { tarea, resumen, .. } => {
                fallo.insert(tarea.as_str(), primera_linea(resumen));
            }
            FlowEvent::IntegracionFallo { tarea, motivo } => {
                fallo.insert(tarea.as_str(), primera_linea(motivo));
            }
            _ => {}
        }
    }

    let integradas = tasks
        .iter()
        .filter(|t| st.state(&t.id) == TaskState::Integrated)
        .count();
    let intentos: u32 = st.attempts.values().sum();

    let mut s = String::from("# Informe del flujo\n\n## Resumen\n\n");
    s.push_str(&format!("- Integradas: {integradas} de {}\n", tasks.len()));
    s.push_str(&format!("- Intentos: {intentos}\n"));
    s.push_str(&format!(
        "- Tokens: {} de entrada, {} de salida\n",
        st.spent.tokens_in, st.spent.tokens_out
    ));
    s.push_str(&format!("- Tiempo: {} min\n", st.spent.seconds / 60));
    if budget.eur_per_mtok_in > 0.0 || budget.eur_per_mtok_out > 0.0 {
        s.push_str(&format!(
            "- Coste estimado: {:.2} €\n",
            budget.cost_eur(&st.spent)
        ));
    }
    if let Some(motivo) = &st.budget_stop {
        s.push_str(&format!("- Parada: {motivo}\n"));
    } else if st.stop {
        s.push_str("- Parada: pedida\n");
    }

    s.push_str(
        "\n## Tareas\n\n| Tarea | Estado | Intentos | Backend | Commit | Tokens |\n|---|---|---|---|---|---|\n",
    );
    for t in tasks {
        let estado = match st.state(&t.id) {
            TaskState::Pending => "pendiente",
            TaskState::Running(_) => "en marcha",
            TaskState::Accepted => "aceptada",
            TaskState::Integrated => "integrada",
            TaskState::Blocked(_) => "bloqueada",
        };
        let intentos = st.attempts.get(&t.id).copied().unwrap_or(0);
        let be = backend.get(t.id.as_str()).copied().unwrap_or("—");
        let com = commit
            .get(t.id.as_str())
            .copied()
            .filter(|c| !c.is_empty())
            .unwrap_or("—");
        let tokens = st
            .spent_by_task
            .get(&t.id)
            .map_or(0, |g| g.tokens_in.saturating_add(g.tokens_out));
        s.push_str(&format!(
            "| {} | {estado} | {intentos} | {be} | {com} | {tokens} |\n",
            t.id
        ));
    }

    s.push_str("\n## Bloqueos\n\n");
    let mut bloqueos = String::new();
    for t in tasks {
        if let TaskState::Blocked(motivo) = st.state(&t.id) {
            match fallo.get(t.id.as_str()).copied().filter(|l| !l.is_empty()) {
                Some(l) => {
                    bloqueos.push_str(&format!("- {}: {motivo} — último fallo: {l}\n", t.id))
                }
                None => bloqueos.push_str(&format!("- {}: {motivo}\n", t.id)),
            }
        }
    }
    if bloqueos.is_empty() {
        s.push_str("nada\n");
    } else {
        s.push_str(&bloqueos);
    }

    let pendientes: Vec<&str> = tasks
        .iter()
        .filter(|t| t.mode == Mode::Coordinator && st.state(&t.id) != TaskState::Integrated)
        .map(|t| t.id.as_str())
        .collect();
    s.push_str("\n## Requiere coordinador\n\n");
    if pendientes.is_empty() {
        s.push_str("nada\n");
    } else {
        s.push_str(&pendientes.join(", "));
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tarea(id: &str, mode: Mode) -> TaskDef {
        TaskDef {
            id: id.into(),
            accept: "true".into(),
            mode,
            depends: vec![],
            touches: vec![],
            backend: None,
            skills: vec![],
            budget_minutes: None,
            body: String::new(),
        }
    }

    fn lanzada(t: &str, i: u32, b: &str) -> FlowEvent {
        FlowEvent::Lanzada {
            tarea: t.into(),
            intento: i,
            backend: b.into(),
        }
    }

    fn consumo(t: &str, i: u32, entrada: u64, salida: u64) -> FlowEvent {
        FlowEvent::Consumo {
            tarea: t.into(),
            intento: i,
            entrada,
            salida,
            segundos: 60,
        }
    }

    /// Eventos del ejemplo de la tarea: A integrada, B bloqueada.
    fn ejemplo() -> (Vec<TaskDef>, Vec<FlowEvent>) {
        let tasks = vec![tarea("A", Mode::Kernel), tarea("B", Mode::Kernel)];
        let events = vec![
            lanzada("A", 1, "glm"),
            consumo("A", 1, 100, 20),
            FlowEvent::AceptacionOk {
                tarea: "A".into(),
                intento: 1,
            },
            FlowEvent::Integrada {
                tarea: "A".into(),
                commit: "abc123".into(),
            },
            lanzada("B", 1, "glm"),
            FlowEvent::AceptacionFallo {
                tarea: "B".into(),
                intento: 1,
                resumen: "error: falta x\nmás".into(),
            },
            FlowEvent::Bloqueada {
                tarea: "B".into(),
                motivo: "3 intentos sin aceptación".into(),
            },
        ];
        (tasks, events)
    }

    #[test]
    fn resumen_cuenta_integradas_y_tokens() {
        let (tasks, events) = ejemplo();
        let md = flow_report(&tasks, &events, &FlowBudget::default());
        assert!(md.contains("- Integradas: 1 de 2\n"), "{md}");
        assert!(
            md.contains("- Tokens: 100 de entrada, 20 de salida\n"),
            "{md}"
        );
    }

    #[test]
    fn tabla_con_backend_y_commit() {
        let (tasks, events) = ejemplo();
        let md = flow_report(&tasks, &events, &FlowBudget::default());
        assert!(
            md.contains("| A | integrada | 1 | glm | abc123 | 120 |"),
            "{md}"
        );
        assert!(md.contains("| B | bloqueada | 1 | glm | — | 0 |"), "{md}");
    }

    #[test]
    fn bloqueos_con_ultimo_fallo() {
        let (tasks, events) = ejemplo();
        let md = flow_report(&tasks, &events, &FlowBudget::default());
        assert!(
            md.contains("- B: 3 intentos sin aceptación — último fallo: error: falta x\n"),
            "{md}"
        );
        assert!(!md.contains("más"), "{md}");
    }

    #[test]
    fn sin_bloqueos_dice_nada() {
        let tasks = vec![tarea("A", Mode::Kernel)];
        let md = flow_report(&tasks, &[], &FlowBudget::default());
        assert!(md.contains("## Bloqueos\n\nnada\n"), "{md}");
    }

    #[test]
    fn coste_solo_con_precios() {
        let (tasks, events) = ejemplo();
        let sin = flow_report(&tasks, &events, &FlowBudget::default());
        assert!(!sin.contains("Coste estimado"), "{sin}");
        let con = FlowBudget {
            eur_per_mtok_in: 1.0,
            ..Default::default()
        };
        let md = flow_report(&tasks, &events, &con);
        assert!(md.contains("- Coste estimado: 0.00 €\n"), "{md}");
    }

    #[test]
    fn parada_por_presupuesto() {
        let tasks = vec![tarea("A", Mode::Kernel)];
        let events = vec![FlowEvent::PresupuestoAgotado {
            motivo: "presupuesto de tokens agotado: 10 de 5".into(),
        }];
        let md = flow_report(&tasks, &events, &FlowBudget::default());
        assert!(
            md.contains("- Parada: presupuesto de tokens agotado: 10 de 5\n"),
            "{md}"
        );
    }

    #[test]
    fn coordinador_pendiente() {
        let tasks = vec![tarea("C", Mode::Coordinator)];
        let md = flow_report(&tasks, &[], &FlowBudget::default());
        assert!(md.ends_with("## Requiere coordinador\n\nC\n"), "{md}");
    }
}
