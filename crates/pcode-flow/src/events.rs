//! Estado del flujo reconstruido por eventos (un reinicio no pierde nada).
use crate::budget::Spent;
use pcode_store::Store;
use std::collections::BTreeMap;

/// Evento del flujo.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "tipo")]
pub enum FlowEvent {
    /// Tarea lanzada.
    Lanzada {
        tarea: String,
        intento: u32,
        backend: String,
    },
    /// Aceptación correcta.
    AceptacionOk { tarea: String, intento: u32 },
    /// Aceptación fallida.
    AceptacionFallo {
        tarea: String,
        intento: u32,
        resumen: String,
    },
    /// Integrada.
    Integrada { tarea: String, commit: String },
    /// Fallo al integrar.
    IntegracionFallo { tarea: String, motivo: String },
    /// Bloqueada.
    Bloqueada { tarea: String, motivo: String },
    /// CI roja.
    CiRoja { sha: String, detalle: String },
    /// Parada pedida.
    Parada,
    /// El proceso se cortó con la tarea en marcha.
    Interrumpida { tarea: String, intento: u32 },
    /// El flujo se retoma tras una parada.
    Reanudada,
    /// Tokens y tiempo gastados por un intento.
    Consumo {
        /// Tarea a la que pertenece el intento.
        tarea: String,
        /// Número de intento.
        intento: u32,
        /// Tokens de entrada gastados.
        entrada: u64,
        /// Tokens de salida gastados.
        salida: u64,
        /// Segundos transcurridos.
        segundos: u64,
    },
    /// El flujo se paró por presupuesto.
    PresupuestoAgotado {
        /// Motivo de la parada.
        motivo: String,
    },
}

/// Estado de una tarea.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskState {
    /// Pendiente.
    Pending,
    /// En marcha (intento).
    Running(u32),
    /// Aceptada.
    Accepted,
    /// Integrada.
    Integrated,
    /// Bloqueada.
    Blocked(String),
}

/// Estado proyectado.
#[derive(Debug, Default)]
pub struct FlowState {
    /// Estado por tarea.
    pub tasks: BTreeMap<String, TaskState>,
    /// Intentos por tarea.
    pub attempts: BTreeMap<String, u32>,
    /// Si se pidió parar.
    pub stop: bool,
    /// Gasto acumulado.
    pub spent: Spent,
    /// Gasto por tarea.
    pub spent_by_task: BTreeMap<String, Spent>,
    /// Motivo si se paró por presupuesto.
    pub budget_stop: Option<String>,
}

impl FlowState {
    /// Reproduce los eventos en orden.
    pub fn replay(events: &[FlowEvent]) -> FlowState {
        let mut s = FlowState::default();
        for e in events {
            match e {
                FlowEvent::Lanzada { tarea, intento, .. } => {
                    s.tasks.insert(tarea.clone(), TaskState::Running(*intento));
                    s.attempts.insert(tarea.clone(), *intento);
                }
                FlowEvent::AceptacionOk { tarea, .. } => {
                    s.tasks.insert(tarea.clone(), TaskState::Accepted);
                }
                FlowEvent::AceptacionFallo { tarea, .. }
                | FlowEvent::IntegracionFallo { tarea, .. } => {
                    s.tasks.insert(tarea.clone(), TaskState::Pending);
                }
                FlowEvent::Integrada { tarea, .. } => {
                    s.tasks.insert(tarea.clone(), TaskState::Integrated);
                }
                FlowEvent::Bloqueada { tarea, motivo } => {
                    s.tasks
                        .insert(tarea.clone(), TaskState::Blocked(motivo.clone()));
                }
                FlowEvent::CiRoja { .. } => {}
                FlowEvent::Parada => s.stop = true,
                FlowEvent::Interrumpida { tarea, intento } => {
                    // El intento cortado no cuenta: se devuelve a pendientes sin gastarlo.
                    s.tasks.insert(tarea.clone(), TaskState::Pending);
                    s.attempts.insert(tarea.clone(), intento.saturating_sub(1));
                }
                FlowEvent::Reanudada => {
                    s.stop = false;
                    s.budget_stop = None;
                }
                FlowEvent::Consumo {
                    tarea,
                    entrada,
                    salida,
                    segundos,
                    ..
                } => {
                    let gasto = Spent {
                        tokens_in: *entrada,
                        tokens_out: *salida,
                        seconds: *segundos,
                    };
                    s.spent.add(&gasto);
                    s.spent_by_task
                        .entry(tarea.clone())
                        .or_default()
                        .add(&gasto);
                }
                FlowEvent::PresupuestoAgotado { motivo } => {
                    s.stop = true;
                    s.budget_stop = Some(motivo.clone());
                }
            }
        }
        s
    }
    /// Estado de una tarea (Pending si no consta).
    pub fn state(&self, id: &str) -> TaskState {
        self.tasks.get(id).cloned().unwrap_or(TaskState::Pending)
    }
    /// Tareas integradas.
    pub fn done(&self) -> std::collections::HashSet<String> {
        self.tasks
            .iter()
            .filter(|(_, s)| **s == TaskState::Integrated)
            .map(|(k, _)| k.clone())
            .collect()
    }
    /// Tareas que quedaron a medias (en marcha o aceptadas sin integrar) con su intento.
    pub fn orphans(&self) -> Vec<(String, u32)> {
        self.tasks
            .iter()
            .filter_map(|(id, s)| match s {
                TaskState::Running(n) => Some((id.clone(), *n)),
                TaskState::Accepted => {
                    Some((id.clone(), self.attempts.get(id).copied().unwrap_or(0)))
                }
                _ => None,
            })
            .collect()
    }
}

/// Guarda un evento en la sesión de flujo.
pub fn persist(store: &Store, session: i64, e: &FlowEvent) -> Result<(), pcode_store::StoreError> {
    store
        .append_event(session, "flujo", &serde_json::to_value(e)?)
        .map(|_| ())
}

/// Lee los eventos del flujo guardados.
pub fn load(store: &Store, session: i64) -> Result<Vec<FlowEvent>, pcode_store::StoreError> {
    Ok(store
        .events(session)?
        .into_iter()
        .filter(|e| e.kind == "flujo")
        .filter_map(|e| serde_json::from_value(e.payload).ok())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn l(t: &str, i: u32) -> FlowEvent {
        FlowEvent::Lanzada {
            tarea: t.into(),
            intento: i,
            backend: "b".into(),
        }
    }
    #[test]
    fn replay_ciclo_completo() {
        let s = FlowState::replay(&[
            l("a", 1),
            FlowEvent::AceptacionOk {
                tarea: "a".into(),
                intento: 1,
            },
            FlowEvent::Integrada {
                tarea: "a".into(),
                commit: "x".into(),
            },
        ]);
        assert_eq!(s.state("a"), TaskState::Integrated);
        assert!(s.done().contains("a"));
    }
    #[test]
    fn replay_reintentos() {
        let s = FlowState::replay(&[
            l("a", 1),
            FlowEvent::AceptacionFallo {
                tarea: "a".into(),
                intento: 1,
                resumen: "x".into(),
            },
            l("a", 2),
        ]);
        assert_eq!((s.state("a"), s.attempts["a"]), (TaskState::Running(2), 2));
    }
    #[test]
    fn persistir_y_releer() {
        let st = Store::open_in_memory().unwrap();
        let sid = st.create_session("flow", "x").unwrap();
        persist(&st, sid, &l("a", 1)).unwrap();
        persist(&st, sid, &FlowEvent::Parada).unwrap();
        let ev = load(&st, sid).unwrap();
        assert_eq!(ev.len(), 2);
        assert!(FlowState::replay(&ev).stop);
    }
    #[test]
    fn reanudar_interrumpida_no_gasta_intento() {
        let s = FlowState::replay(&[
            l("a", 2),
            FlowEvent::Interrumpida {
                tarea: "a".into(),
                intento: 2,
            },
        ]);
        assert_eq!(s.state("a"), TaskState::Pending);
        assert_eq!(s.attempts["a"], 1);
    }
    #[test]
    fn reanudar_levanta_la_parada() {
        let s = FlowState::replay(&[FlowEvent::Parada, FlowEvent::Reanudada]);
        assert!(!s.stop);
    }
    #[test]
    fn reanudar_huerfanas_en_orden() {
        let s = FlowState::replay(&[l("A", 1), l("B", 2), FlowEvent::Parada]);
        assert!(s.stop);
        assert_eq!(
            s.orphans(),
            vec![("A".to_string(), 1), ("B".to_string(), 2)]
        );
        let s = FlowState::replay(&[
            l("A", 1),
            l("B", 2),
            FlowEvent::Parada,
            FlowEvent::Interrumpida {
                tarea: "A".into(),
                intento: 1,
            },
            FlowEvent::Interrumpida {
                tarea: "B".into(),
                intento: 2,
            },
            FlowEvent::Reanudada,
        ]);
        assert_eq!(s.state("A"), TaskState::Pending);
        assert_eq!(s.attempts["A"], 0);
        assert_eq!(s.state("B"), TaskState::Pending);
        assert_eq!(s.attempts["B"], 1);
        assert!(!s.stop);
        assert!(s.orphans().is_empty());
    }

    fn consumo(t: &str, i: u32, entrada: u64, salida: u64, segundos: u64) -> FlowEvent {
        FlowEvent::Consumo {
            tarea: t.into(),
            intento: i,
            entrada,
            salida,
            segundos,
        }
    }

    #[test]
    fn presupuesto_evento_acumula_consumo() {
        let s = FlowState::replay(&[
            consumo("A", 1, 100, 20, 30),
            consumo("A", 2, 50, 10, 5),
            consumo("B", 1, 1, 1, 1),
        ]);
        assert_eq!(
            s.spent,
            Spent {
                tokens_in: 151,
                tokens_out: 31,
                seconds: 36,
            }
        );
        assert_eq!(
            s.spent_by_task["A"],
            Spent {
                tokens_in: 150,
                tokens_out: 30,
                seconds: 35,
            }
        );
    }

    #[test]
    fn presupuesto_evento_para_el_flujo() {
        let s = FlowState::replay(&[FlowEvent::PresupuestoAgotado { motivo: "x".into() }]);
        assert!(s.stop);
        assert_eq!(s.budget_stop.as_deref(), Some("x"));
    }

    #[test]
    fn presupuesto_evento_reanudar_limpia_el_motivo() {
        let s = FlowState::replay(&[
            consumo("A", 1, 10, 5, 2),
            FlowEvent::PresupuestoAgotado { motivo: "x".into() },
            FlowEvent::Reanudada,
        ]);
        assert!(!s.stop);
        assert_eq!(s.budget_stop, None);
        assert_eq!(
            s.spent,
            Spent {
                tokens_in: 10,
                tokens_out: 5,
                seconds: 2,
            }
        );
    }

    #[test]
    fn presupuesto_evento_json_ida_y_vuelta() {
        let e = consumo("A", 3, 7, 8, 9);
        let json = serde_json::to_value(&e).unwrap();
        let vuelta: FlowEvent = serde_json::from_value(json).unwrap();
        assert_eq!(vuelta, e);
    }
}
