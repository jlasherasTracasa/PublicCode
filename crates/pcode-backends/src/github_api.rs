//! API de GitHub que PublicCode necesita: trait `GitHubApi`, implementación falsa y texto del issue.
use crate::types::{BackendError, Job};

/// Lo que PublicCode necesita de GitHub. No hay ninguna operación de fusionar: es deliberado.
#[async_trait::async_trait]
pub trait GitHubApi: Send + Sync {
    /// Crea un issue con título y cuerpo y devuelve su número.
    async fn create_issue(&self, title: &str, body: &str) -> Result<u64, BackendError>;
    /// Asigna el issue a Copilot.
    async fn assign_to_copilot(&self, issue: u64) -> Result<(), BackendError>;
    /// Busca el PR vinculado al issue, si ya existe.
    async fn find_linked_pr(&self, issue: u64) -> Result<Option<u64>, BackendError>;
    /// Devuelve el diff de un PR.
    async fn pr_diff(&self, pr: u64) -> Result<String, BackendError>;
    /// Publica un comentario en un issue o PR.
    async fn comment(&self, number: u64, body: &str) -> Result<(), BackendError>;
}

/// Estado observable de la API falsa.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FakeState {
    /// Issues creados como `(título, cuerpo)`, en orden de creación.
    pub issues: Vec<(String, String)>,
    /// Issues asignados a Copilot.
    pub assigned: Vec<u64>,
    /// Número de consultas de `find_linked_pr`.
    pub polls: u32,
    /// Comentarios publicados como `(número, cuerpo)`.
    pub comments: Vec<(u64, String)>,
}

/// API falsa en memoria para tests.
#[derive(Default)]
pub struct FakeGitHub {
    /// Consulta a partir de la que aparece el PR (0 = nunca).
    pub pr_after_polls: u32,
    /// Diff que devuelve `pr_diff`.
    pub diff: String,
    /// Si está puesto, todas las llamadas devuelven este error.
    pub fail: Option<String>,
    /// Estado guardado tras cada llamada.
    pub state: std::sync::Mutex<FakeState>,
}

impl FakeGitHub {
    /// Devuelve el error configurado, si lo hay.
    fn check_fail(&self) -> Result<(), BackendError> {
        match &self.fail {
            Some(texto) => Err(BackendError::Other(texto.clone())),
            None => Ok(()),
        }
    }
}

#[async_trait::async_trait]
impl GitHubApi for FakeGitHub {
    async fn create_issue(&self, title: &str, body: &str) -> Result<u64, BackendError> {
        self.check_fail()?;
        let mut st = self.state.lock().expect("estado de la API falsa");
        st.issues.push((title.to_string(), body.to_string()));
        Ok(st.issues.len() as u64)
    }

    async fn assign_to_copilot(&self, issue: u64) -> Result<(), BackendError> {
        self.check_fail()?;
        self.state
            .lock()
            .expect("estado de la API falsa")
            .assigned
            .push(issue);
        Ok(())
    }

    async fn find_linked_pr(&self, issue: u64) -> Result<Option<u64>, BackendError> {
        self.check_fail()?;
        let mut st = self.state.lock().expect("estado de la API falsa");
        st.polls += 1;
        if self.pr_after_polls == 0 || st.polls < self.pr_after_polls {
            Ok(None)
        } else {
            Ok(Some(100 + issue))
        }
    }

    async fn pr_diff(&self, _pr: u64) -> Result<String, BackendError> {
        self.check_fail()?;
        Ok(self.diff.clone())
    }

    async fn comment(&self, number: u64, body: &str) -> Result<(), BackendError> {
        self.check_fail()?;
        self.state
            .lock()
            .expect("estado de la API falsa")
            .comments
            .push((number, body.to_string()));
        Ok(())
    }
}

/// Cuerpo del issue: la tarea, el relevo si lo hay y el criterio de aceptación si lo hay.
pub fn issue_body(job: &Job) -> String {
    let mut s = job.task.clone();
    if let Some(h) = &job.handoff {
        s.push_str("\n\n## Relevo del intento anterior\n");
        s.push_str(&h.render_for_agent());
    }
    if let Some(a) = &job.accept {
        s.push_str(&format!(
            "\n\n## Criterio de aceptación\nEsta orden debe terminar con código 0:\n\n```\n{a}\n```"
        ));
    }
    s
}

/// Extrae `(dueño, repo)` de una URL de GitHub (HTTPS, SSH o `git@`); `None` para cualquier otra.
pub fn parse_remote(url: &str) -> Option<(String, String)> {
    let resto = url
        .strip_prefix("https://github.com/")
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))
        .or_else(|| url.strip_prefix("git@github.com:"))?;
    let resto = resto.strip_suffix('/').unwrap_or(resto);
    let resto = resto.strip_suffix(".git").unwrap_or(resto);
    let mut partes = resto.split('/');
    let dueno = partes.next()?;
    let repo = partes.next()?;
    if partes.next().is_some() || dueno.is_empty() || repo.is_empty() {
        return None;
    }
    Some((dueno.to_string(), repo.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Handoff;

    #[tokio::test]
    async fn falsa_numera_los_issues() {
        let gh = FakeGitHub::default();
        assert_eq!(gh.create_issue("T1", "c1").await.unwrap(), 1);
        assert_eq!(gh.create_issue("T2", "c2").await.unwrap(), 2);
        let st = gh.state.lock().unwrap();
        assert_eq!(st.issues[0].0, "T1");
        assert_eq!(st.issues[1].0, "T2");
    }

    #[tokio::test]
    async fn falsa_abre_el_pr_tras_n_consultas() {
        let gh = FakeGitHub {
            pr_after_polls: 2,
            diff: "d".into(),
            ..Default::default()
        };
        assert_eq!(gh.create_issue("T1", "cuerpo").await.unwrap(), 1);
        assert_eq!(gh.find_linked_pr(1).await.unwrap(), None);
        assert_eq!(gh.find_linked_pr(1).await.unwrap(), Some(101));
    }

    #[tokio::test]
    async fn falsa_sin_pr_nunca() {
        let gh = FakeGitHub::default();
        for _ in 0..10 {
            assert_eq!(gh.find_linked_pr(1).await.unwrap(), None);
        }
    }

    #[tokio::test]
    async fn falsa_fallo_configurado() {
        let gh = FakeGitHub {
            fail: Some("sin red simulada".into()),
            ..Default::default()
        };
        let err = gh.create_issue("T", "c").await.unwrap_err();
        assert_eq!(err.to_string(), "sin red simulada");
    }

    #[test]
    fn cuerpo_issue_lleva_acepta() {
        let mut job = Job::new("t", "haz X");
        job.accept = Some("cargo test".into());
        let cuerpo = issue_body(&job);
        assert!(cuerpo.starts_with("haz X"));
        assert!(cuerpo.contains("## Criterio de aceptación"));
        assert!(cuerpo.contains("cargo test"));
    }

    #[test]
    fn cuerpo_issue_lleva_relevo() {
        let mut job = Job::new("t", "haz X");
        job.handoff = Some(Handoff {
            attempt: 1,
            tried: vec!["cargo test".into()],
            failed_because: "falla".into(),
            ..Default::default()
        });
        let cuerpo = issue_body(&job);
        assert!(cuerpo.contains("## Relevo del intento anterior"));
    }

    #[test]
    fn remoto_https_y_ssh() {
        let esperado = Some(("acme".to_string(), "app".to_string()));
        assert_eq!(parse_remote("https://github.com/acme/app.git"), esperado);
        assert_eq!(parse_remote("https://github.com/acme/app"), esperado);
        assert_eq!(parse_remote("git@github.com:acme/app.git"), esperado);
        assert_eq!(parse_remote("ssh://git@github.com/acme/app"), esperado);
        assert_eq!(parse_remote("https://gitlab.com/a/b"), None);
    }
}
