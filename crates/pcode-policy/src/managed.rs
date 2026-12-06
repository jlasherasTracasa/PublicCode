//! Política gestionada que no puede relajarse desde el proyecto ni la configuración del usuario.

use std::path::{Path, PathBuf};

/// Ruta del archivo de política del sistema.
pub const SYSTEM_POLICY: &str = "/etc/pcode/politica.toml";
/// Variable de entorno con la ruta de la política del equipo (solo si no hay archivo del sistema).
pub const MANAGED_ENV: &str = "PCODE_POLITICA";

/// Política gestionada: capa que ni el proyecto ni el usuario pueden relajar.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ManagedPolicy {
    /// Capacidades gestionadas por el equipo.
    #[serde(rename = "politica")]
    pub capabilities: crate::Capabilities,
    /// Globs de modelos que se pueden usar.
    #[serde(rename = "modelos_permitidos")]
    pub allowed_models: Vec<String>,
    /// Prohibir todo acceso de red.
    #[serde(rename = "sin_red")]
    pub offline: bool,
}

impl ManagedPolicy {
    /// ¿Permite esta política usar el modelo indicado?
    pub fn model_allowed(&self, model: &str) -> bool {
        self.allowed_models.is_empty()
            || self.allowed_models.iter().any(|pattern| {
                globset::Glob::new(pattern)
                    .map(|glob| glob.compile_matcher().is_match(model))
                    .unwrap_or(false)
            })
    }

    /// Resumen legible de las restricciones definidas.
    pub fn summary(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if !self.allowed_models.is_empty() {
            lines.push(format!(
                "modelos permitidos: {}",
                self.allowed_models.join(", ")
            ));
        }
        if self.offline {
            lines.push("sin red".to_string());
        }
        if !self.capabilities.deny_commands.is_empty() {
            lines.push(format!(
                "órdenes denegadas: {}",
                self.capabilities.deny_commands.len()
            ));
        }
        if !self.capabilities.deny_write.is_empty() {
            lines.push(format!(
                "rutas no escribibles: {}",
                self.capabilities.deny_write.len()
            ));
        }
        if !self.capabilities.net_allow.is_empty() {
            lines.push(format!(
                "dominios permitidos: {}",
                self.capabilities.net_allow.join(", ")
            ));
        }
        if !self.capabilities.hidden_tools.is_empty() {
            lines.push(format!(
                "tools ocultas: {}",
                self.capabilities.hidden_tools.join(", ")
            ));
        }
        lines
    }
}

/// Resuelve el archivo gestionado, dando prioridad absoluta al archivo del sistema.
pub fn managed_path(env_value: Option<&str>, system: &Path) -> Option<PathBuf> {
    if system.is_file() {
        return Some(system.to_path_buf());
    }
    env_value
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Parsea un archivo de política gestionada.
pub fn parse_managed(text: &str) -> Result<ManagedPolicy, String> {
    toml::from_str(text).map_err(|error| format!("política gestionada no válida: {error}"))
}

/// Carga una política gestionada, o devuelve `None` si el archivo no existe.
pub fn load_managed(path: &Path) -> Result<Option<ManagedPolicy>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse_managed(&text).map(Some),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("no se pudo leer {}: {error}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = r#"
modelos_permitidos = ["claude-*", "gpt-5*"]
sin_red = false
[politica]
denegar_ordenes = ["git push*"]
red_permitir = ["api.anthropic.com"]
"#;

    #[test]
    fn parsea_el_ejemplo() {
        let policy = parse_managed(EXAMPLE).unwrap();
        assert_eq!(policy.allowed_models, ["claude-*", "gpt-5*"]);
        assert!(!policy.offline);
        assert_eq!(policy.capabilities.deny_commands, ["git push*"]);
        assert_eq!(policy.capabilities.net_allow, ["api.anthropic.com"]);
    }

    #[test]
    fn clave_desconocida_es_error() {
        let error = parse_managed("modelos_permitido = []").unwrap_err();
        assert!(error.starts_with("política gestionada no válida:"));
    }

    #[test]
    fn ruta_del_sistema_gana() {
        let dir = tempfile::tempdir().unwrap();
        let system = dir.path().join("politica.toml");
        std::fs::write(&system, "").unwrap();
        assert_eq!(managed_path(Some("otra"), &system), Some(system));
    }

    #[test]
    fn ruta_por_variable_si_no_hay_sistema() {
        let dir = tempfile::tempdir().unwrap();
        let system = dir.path().join("inexistente.toml");
        assert_eq!(
            managed_path(Some("/tmp/equipo.toml"), &system),
            Some(PathBuf::from("/tmp/equipo.toml"))
        );
        assert_eq!(managed_path(Some(""), &system), None);
        assert_eq!(managed_path(None, &system), None);
    }

    #[test]
    fn modelo_permitido_por_glob() {
        let policy = ManagedPolicy {
            allowed_models: vec!["claude-*".to_string()],
            ..Default::default()
        };
        assert!(policy.model_allowed("claude-haiku-5-5"));
        assert!(!policy.model_allowed("gpt-5"));
        assert!(ManagedPolicy::default().model_allowed("gpt-5"));
    }

    #[test]
    fn cargar_inexistente_es_none_y_roto_es_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            load_managed(&dir.path().join("no-existe.toml"))
                .unwrap()
                .is_none()
        );
        let invalid = dir.path().join("roto.toml");
        std::fs::write(&invalid, "modelos_permitidos = [").unwrap();
        assert!(load_managed(&invalid).is_err());
    }

    #[test]
    fn resumen_solo_lo_definido() {
        let summary = parse_managed(EXAMPLE).unwrap().summary();
        assert_eq!(
            summary,
            [
                "modelos permitidos: claude-*, gpt-5*",
                "órdenes denegadas: 1",
                "dominios permitidos: api.anthropic.com",
            ]
        );
        assert!(!summary.iter().any(|line| line == "sin red"));
    }
}
