//! Destilador: tareas candidatas a skill, es decir, las que se aceptaron tras fallar o reintentar.
use crate::FlowEvent;
use std::collections::BTreeMap;

/// Tarea de la que se puede aprender: falló al menos una vez y después se aceptó.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Id de la tarea.
    pub task: String,
    /// Intento de la aceptación correcta (el mayor si hay varias).
    pub attempts: u32,
    /// Resúmenes de cada aceptación fallida, en orden de aparición.
    pub failures: Vec<String>,
    /// Commit de la integración, si consta.
    pub commit: Option<String>,
}

/// Acumulado por tarea mientras se recorren los eventos.
#[derive(Default)]
struct Acumulado {
    /// Mayor intento con aceptación correcta.
    aceptado: Option<u32>,
    /// Resúmenes de las aceptaciones fallidas.
    fallos: Vec<String>,
    /// Último commit integrado.
    commit: Option<String>,
}

/// Candidatas a destilar una skill, ordenadas por id de tarea.
pub fn distill_candidates(events: &[FlowEvent]) -> Vec<Candidate> {
    let mut por_tarea: BTreeMap<String, Acumulado> = BTreeMap::new();
    for e in events {
        match e {
            FlowEvent::AceptacionOk { tarea, intento } => {
                let a = por_tarea.entry(tarea.clone()).or_default();
                a.aceptado = Some(a.aceptado.map_or(*intento, |n| n.max(*intento)));
            }
            FlowEvent::AceptacionFallo { tarea, resumen, .. } => {
                por_tarea
                    .entry(tarea.clone())
                    .or_default()
                    .fallos
                    .push(resumen.clone());
            }
            FlowEvent::Integrada { tarea, commit } => {
                por_tarea.entry(tarea.clone()).or_default().commit = Some(commit.clone());
            }
            _ => {}
        }
    }
    por_tarea
        .into_iter()
        .filter_map(|(task, a)| {
            let attempts = a.aceptado.filter(|n| *n >= 2)?;
            Some(Candidate {
                task,
                attempts,
                failures: a.fallos,
                commit: a.commit,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(t: &str, i: u32) -> FlowEvent {
        FlowEvent::AceptacionOk {
            tarea: t.into(),
            intento: i,
        }
    }

    fn fallo(t: &str, i: u32, r: &str) -> FlowEvent {
        FlowEvent::AceptacionFallo {
            tarea: t.into(),
            intento: i,
            resumen: r.into(),
        }
    }

    fn integrada(t: &str, c: &str) -> FlowEvent {
        FlowEvent::Integrada {
            tarea: t.into(),
            commit: c.into(),
        }
    }

    #[test]
    fn candidata_con_dos_intentos() {
        let eventos = [
            fallo("B", 1, "test x falla"),
            ok("A", 1),
            ok("B", 2),
            integrada("B", "abc123"),
        ];
        assert_eq!(
            distill_candidates(&eventos),
            vec![Candidate {
                task: "B".into(),
                attempts: 2,
                failures: vec!["test x falla".into()],
                commit: Some("abc123".into()),
            }]
        );
    }

    #[test]
    fn aceptada_a_la_primera_no_es_candidata() {
        let eventos = [ok("A", 1), integrada("A", "x")];
        assert!(distill_candidates(&eventos).is_empty());
    }

    #[test]
    fn nunca_aceptada_no_es_candidata() {
        let eventos = [fallo("C", 1, "r1"), fallo("C", 2, "r2")];
        assert!(distill_candidates(&eventos).is_empty());
    }

    #[test]
    fn varios_fallos_en_orden() {
        let eventos = [
            fallo("D", 1, "primero"),
            fallo("D", 2, "segundo"),
            ok("D", 3),
        ];
        let c = distill_candidates(&eventos);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].attempts, 3);
        assert_eq!(
            c[0].failures,
            vec!["primero".to_string(), "segundo".to_string()]
        );
    }

    #[test]
    fn sin_integrar_commit_none() {
        let eventos = [fallo("E", 1, "r"), ok("E", 2)];
        let c = distill_candidates(&eventos);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].commit, None);
    }

    #[test]
    fn eventos_vacios() {
        assert!(distill_candidates(&[]).is_empty());
    }
}
