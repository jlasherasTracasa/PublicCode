//! Secretos del llavero del sistema: `{llavero:nombre}` en la configuración.
use crate::{Config, ConfigError};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

/// Un almacén de secretos (el llavero del sistema o uno en memoria para las pruebas).
pub trait SecretStore: Send + Sync {
    /// El valor del secreto, o `None` si no existe.
    fn get(&self, name: &str) -> Result<Option<String>, String>;
    /// Guarda o sustituye un secreto.
    fn set(&self, name: &str, value: &str) -> Result<(), String>;
    /// Borra un secreto (no es error si no existía).
    fn delete(&self, name: &str) -> Result<(), String>;
    /// Nombres guardados (nunca los valores).
    fn list(&self) -> Result<Vec<String>, String>;
}

/// Almacén en memoria.
#[derive(Debug, Default)]
pub struct MemoryStore {
    values: Mutex<BTreeMap<String, String>>,
}

impl SecretStore for MemoryStore {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        self.values
            .lock()
            .map(|values| values.get(name).cloned())
            .map_err(|_| "llavero en memoria bloqueado".to_string())
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        self.values
            .lock()
            .map_err(|_| "llavero en memoria bloqueado".to_string())?
            .insert(name.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        self.values
            .lock()
            .map_err(|_| "llavero en memoria bloqueado".to_string())?
            .remove(name);
        Ok(())
    }

    fn list(&self) -> Result<Vec<String>, String> {
        self.values
            .lock()
            .map(|values| values.keys().cloned().collect())
            .map_err(|_| "llavero en memoria bloqueado".to_string())
    }
}

/// Sustituye cada `{llavero:nombre}` por su valor.
pub fn expand_secrets(s: &str, store: &dyn SecretStore) -> Result<String, ConfigError> {
    let mut output = String::new();
    let mut rest = s;
    while let Some(start) = rest.find("{llavero:") {
        output.push_str(&rest[..start]);
        let after = &rest[start + 9..];
        let Some(end) = after.find('}') else {
            output.push_str(&rest[start..]);
            return Ok(output);
        };
        let name = &after[..end];
        let value = store
            .get(name)
            .map_err(ConfigError::Invalid)?
            .ok_or_else(|| ConfigError::MissingSecret(name.to_string()))?;
        output.push_str(&value);
        rest = &after[end + 1..];
    }
    output.push_str(rest);
    Ok(output)
}

/// Nombres de los secretos que referencia la configuración.
pub fn secret_refs(cfg: &Config) -> Vec<String> {
    let mut refs = BTreeSet::new();
    for provider in cfg.providers.values() {
        collect_refs(&provider.url, &mut refs);
        if let Some(api_key) = &provider.api_key {
            collect_refs(api_key, &mut refs);
        }
        if let Some(model) = &provider.model {
            collect_refs(model, &mut refs);
        }
    }
    for server in cfg.mcp.values() {
        for argument in &server.command {
            collect_refs(argument, &mut refs);
        }
        for value in server.env.values() {
            collect_refs(value, &mut refs);
        }
    }
    refs.into_iter().collect()
}

fn collect_refs(s: &str, refs: &mut BTreeSet<String>) {
    let mut rest = s;
    while let Some(start) = rest.find("{llavero:") {
        let after = &rest[start + 9..];
        let Some(end) = after.find('}') else {
            return;
        };
        refs.insert(after[..end].to_string());
        rest = &after[end + 1..];
    }
}

impl Config {
    /// Resuelve las referencias `{llavero:…}` de proveedores y servidores MCP.
    pub fn resolve_secrets(&mut self, store: &dyn SecretStore) -> Result<(), ConfigError> {
        for provider in self.providers.values_mut() {
            provider.url = expand_secrets(&provider.url, store)?;
            if let Some(api_key) = &provider.api_key {
                match expand_secrets(api_key, store) {
                    Ok(value) => provider.api_key = Some(value),
                    Err(ConfigError::MissingSecret(name)) => {
                        provider.api_key = None;
                        provider.missing_key_env = Some(format!("llavero:{name}"));
                    }
                    Err(error) => return Err(error),
                }
            }
            if let Some(model) = &provider.model {
                provider.model = Some(expand_secrets(model, store)?);
            }
        }
        for server in self.mcp.values_mut() {
            for argument in &mut server.command {
                *argument = expand_secrets(argument, store)?;
            }
            for value in server.env.values_mut() {
                *value = expand_secrets(value, store)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secretos_sustituye_en_config() {
        let store = MemoryStore::default();
        store.set("ant", "sk-1").unwrap();
        let mut cfg = Config::from_str(
            "[proveedores.ant]\ntipo = \"anthropic\"\nurl = \"https://api.example\"\nclave = \"{llavero:ant}\"\n",
        )
        .unwrap();
        cfg.resolve_secrets(&store).unwrap();
        assert_eq!(cfg.providers["ant"].api_key.as_deref(), Some("sk-1"));
    }

    #[test]
    fn secretos_falta_en_clave_no_rompe() {
        let store = MemoryStore::default();
        let mut cfg = Config::from_str(
            "[proveedores.ant]\ntipo = \"anthropic\"\nurl = \"https://api.example\"\nclave = \"{llavero:x}\"\n",
        )
        .unwrap();
        cfg.resolve_secrets(&store).unwrap();
        let provider = &cfg.providers["ant"];
        assert!(provider.api_key.is_none());
        assert_eq!(provider.missing_key_env.as_deref(), Some("llavero:x"));
    }

    #[test]
    fn secretos_falta_en_url_es_error() {
        let store = MemoryStore::default();
        let mut cfg = Config::from_str(
            "[proveedores.ant]\ntipo = \"anthropic\"\nurl = \"https://{llavero:x}\"\n",
        )
        .unwrap();
        assert!(matches!(
            cfg.resolve_secrets(&store),
            Err(ConfigError::MissingSecret(name)) if name == "x"
        ));
    }

    #[test]
    fn secretos_list_no_devuelve_valores() {
        let store = MemoryStore::default();
        store.set("b", "2").unwrap();
        store.set("a", "1").unwrap();
        assert_eq!(store.list().unwrap(), ["a", "b"]);
    }

    #[test]
    fn secretos_delete_borra() {
        let store = MemoryStore::default();
        store.set("a", "1").unwrap();
        store.delete("a").unwrap();
        assert!(store.get("a").unwrap().is_none());
    }

    #[test]
    fn secretos_referencias() {
        let cfg = Config::from_str(
            "[proveedores.ant]\ntipo = \"anthropic\"\nurl = \"https://api.example\"\nclave = \"{llavero:b}\"\n[mcp.test]\norden = [\"npx\"]\nentorno = { TOKEN = \"{llavero:a}\" }\n",
        )
        .unwrap();
        assert_eq!(secret_refs(&cfg), ["a", "b"]);
    }
}
