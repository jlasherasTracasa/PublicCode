//! Cola de aprobaciones: las decisiones `Ask` esperan a un humano desde cualquier cliente.
use pcode_protocol::{ApprovalDto, Event};
use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{broadcast, oneshot};

/// Gestor de aprobaciones pendientes.
pub struct ApprovalBroker {
    pending: Mutex<BTreeMap<u64, (ApprovalDto, oneshot::Sender<bool>)>>,
    next: Mutex<u64>,
    events: broadcast::Sender<Event>,
    timeout: Duration,
    /// Pares (sesión, texto exacto de la acción) que el humano permitió recordar. Solo en memoria.
    remembered: Mutex<HashSet<(i64, String)>>,
}

impl ApprovalBroker {
    /// Crea el gestor.
    pub fn new(events: broadcast::Sender<Event>, timeout: Duration) -> Arc<Self> {
        Arc::new(ApprovalBroker {
            pending: Mutex::new(BTreeMap::new()),
            next: Mutex::new(1),
            events,
            timeout,
            remembered: Mutex::new(HashSet::new()),
        })
    }
    /// Pide una aprobación y espera la decisión (vencido el tiempo = denegar).
    pub async fn request(
        &self,
        session: i64,
        action: &str,
        reason: &str,
        provenance: &str,
    ) -> bool {
        if self
            .remembered
            .lock()
            .unwrap()
            .contains(&(session, action.to_string()))
        {
            return true;
        }
        let (tx, rx) = oneshot::channel();
        let id = {
            let mut n = self.next.lock().unwrap();
            let id = *n;
            *n += 1;
            id
        };
        let dto = ApprovalDto {
            id,
            session,
            action: action.into(),
            reason: reason.into(),
            provenance: provenance.into(),
        };
        self.pending.lock().unwrap().insert(id, (dto.clone(), tx));
        let _ = self.events.send(Event::ApprovalRequested { approval: dto });
        let allowed = matches!(tokio::time::timeout(self.timeout, rx).await, Ok(Ok(true)));
        self.pending.lock().unwrap().remove(&id);
        let _ = self.events.send(Event::ApprovalResolved { id, allowed });
        allowed
    }
    /// Aprobaciones pendientes.
    pub fn pending(&self) -> Vec<ApprovalDto> {
        self.pending
            .lock()
            .unwrap()
            .values()
            .map(|(d, _)| d.clone())
            .collect()
    }
    /// Decide una aprobación; `false` si no existe.
    pub fn decide(&self, id: u64, allow: bool) -> bool {
        self.decide_with(id, allow, false)
    }
    /// Decide una aprobación; con `allow` y `remember`, la misma acción de esa sesión ya no se vuelve a preguntar.
    pub fn decide_with(&self, id: u64, allow: bool, remember: bool) -> bool {
        let entry = self.pending.lock().unwrap().remove(&id);
        match entry {
            Some((dto, tx)) => {
                if allow && remember {
                    self.remembered
                        .lock()
                        .unwrap()
                        .insert((dto.session, dto.action.clone()));
                }
                tx.send(allow).is_ok()
            }
            None => false,
        }
    }
    /// Acciones recordadas de una sesión.
    pub fn remembered(&self, session: i64) -> Vec<String> {
        let mut acciones: Vec<String> = self
            .remembered
            .lock()
            .unwrap()
            .iter()
            .filter(|(s, _)| *s == session)
            .map(|(_, a)| a.clone())
            .collect();
        acciones.sort();
        acciones
    }
    /// Olvida lo recordado para una sesión.
    pub fn forget(&self, session: i64) {
        self.remembered
            .lock()
            .unwrap()
            .retain(|(s, _)| *s != session);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn broker(ms: u64) -> (Arc<ApprovalBroker>, broadcast::Receiver<Event>) {
        let (tx, rx) = broadcast::channel(16);
        (ApprovalBroker::new(tx, Duration::from_millis(ms)), rx)
    }
    /// Espera (como mucho 10000 vueltas) a que haya una aprobación pendiente y la devuelve.
    async fn espera_pendiente(b: &ApprovalBroker) -> ApprovalDto {
        for _ in 0..10000 {
            if let Some(d) = b.pending().first().cloned() {
                return d;
            }
            tokio::task::yield_now().await;
        }
        panic!("no llegó ninguna aprobación pendiente");
    }
    #[tokio::test]
    async fn aprobacion_permitida() {
        let (b, _rx) = broker(5000);
        let b2 = b.clone();
        let h = tokio::spawn(async move {
            b2.request(1, "git push", "irreversible", "agente:s-1")
                .await
        });
        while b.pending().is_empty() {
            tokio::task::yield_now().await;
        }
        assert!(b.decide(b.pending()[0].id, true));
        assert!(h.await.unwrap());
    }
    #[tokio::test]
    async fn aprobacion_denegada() {
        let (b, _rx) = broker(5000);
        let b2 = b.clone();
        let h = tokio::spawn(async move { b2.request(1, "a", "r", "p").await });
        while b.pending().is_empty() {
            tokio::task::yield_now().await;
        }
        b.decide(b.pending()[0].id, false);
        assert!(!h.await.unwrap());
    }
    #[tokio::test]
    async fn aprobacion_vence_y_deniega() {
        let (b, _rx) = broker(50);
        assert!(!b.request(1, "a", "r", "p").await);
        assert!(b.pending().is_empty());
    }
    #[test]
    fn decide_id_inexistente_false() {
        assert!(!broker(10).0.decide(99, true));
    }
    #[tokio::test]
    async fn emite_eventos() {
        let (b, mut rx) = broker(50);
        b.request(1, "a", "r", "p").await;
        assert!(matches!(
            rx.recv().await.unwrap(),
            Event::ApprovalRequested { .. }
        ));
        assert!(matches!(
            rx.recv().await.unwrap(),
            Event::ApprovalResolved { allowed: false, .. }
        ));
    }
    #[tokio::test]
    async fn recordar_permite_la_misma_accion_sin_preguntar() {
        let (b, _rx) = broker(5000);
        let b2 = b.clone();
        let h = tokio::spawn(async move { b2.request(1, "git push", "r", "p").await });
        let d = espera_pendiente(&b).await;
        assert!(b.decide_with(d.id, true, true));
        assert!(h.await.unwrap());
        assert!(b.request(1, "git push", "r", "p").await);
        assert!(b.pending().is_empty());
    }
    #[tokio::test]
    async fn recordar_no_vale_para_otra_sesion_ni_otra_accion() {
        let (b, _rx) = broker(5000);
        let b2 = b.clone();
        let h = tokio::spawn(async move { b2.request(1, "git push", "r", "p").await });
        let d = espera_pendiente(&b).await;
        assert!(b.decide_with(d.id, true, true));
        assert!(h.await.unwrap());

        // Misma acción, otra sesión: vuelve a quedar pendiente.
        let b2 = b.clone();
        let h2 = tokio::spawn(async move { b2.request(2, "git push", "r", "p").await });
        let d2 = espera_pendiente(&b).await;
        assert_eq!(d2.session, 2);
        assert!(b.decide(d2.id, false));
        assert!(!h2.await.unwrap());

        // Otra acción, misma sesión: vuelve a quedar pendiente.
        let b2 = b.clone();
        let h3 = tokio::spawn(async move { b2.request(1, "git push --force", "r", "p").await });
        let d3 = espera_pendiente(&b).await;
        assert_eq!(d3.action, "git push --force");
        assert!(b.decide(d3.id, false));
        assert!(!h3.await.unwrap());
    }
    #[tokio::test]
    async fn denegar_con_recordar_no_recuerda() {
        let (b, _rx) = broker(5000);
        let b2 = b.clone();
        let h = tokio::spawn(async move { b2.request(1, "git push", "r", "p").await });
        let d = espera_pendiente(&b).await;
        assert!(b.decide_with(d.id, false, true));
        assert!(!h.await.unwrap());
        assert!(b.remembered(1).is_empty());
    }
    #[tokio::test]
    async fn olvidar_vuelve_a_preguntar() {
        let (b, _rx) = broker(5000);
        let b2 = b.clone();
        let h = tokio::spawn(async move { b2.request(1, "git push", "r", "p").await });
        let d = espera_pendiente(&b).await;
        assert!(b.decide_with(d.id, true, true));
        assert!(h.await.unwrap());
        assert_eq!(b.remembered(1), vec!["git push".to_string()]);

        b.forget(1);
        assert!(b.remembered(1).is_empty());
        let b2 = b.clone();
        let h2 = tokio::spawn(async move { b2.request(1, "git push", "r", "p").await });
        let d2 = espera_pendiente(&b).await;
        assert!(b.decide(d2.id, false));
        assert!(!h2.await.unwrap());
    }
}
