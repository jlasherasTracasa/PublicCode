//! Lectura de `pcode.toml` con sustitución `{env:VAR}`, y edición de proveedores y preferencias
//! (módulo [`edit`]) para la pantalla de Ajustes de Studio y `pcode config proveedor`.
pub mod edit;
pub mod secrets;

use std::collections::BTreeMap;
use std::path::Path;

/// Errores de configuración.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// No se pudo leer el archivo.
    #[error("no se pudo leer {0}: {1}")]
    Io(String, std::io::Error),
    /// TOML inválido.
    #[error("TOML inválido: {0}")]
    Toml(#[from] toml::de::Error),
    /// Falta una variable de entorno referenciada.
    #[error("falta la variable de entorno {0}")]
    MissingEnv(String),
    /// Falta un secreto del llavero referenciado.
    #[error("falta el secreto «{0}» en el llavero: guárdalo con `pcode secreto poner {0}`")]
    MissingSecret(String),
    /// Un valor no es válido (nombre, URL, variable…).
    #[error("{0}")]
    Invalid(String),
}

/// Configuración completa del proyecto.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct Config {
    /// Datos del proyecto.
    #[serde(rename = "proyecto")]
    pub project: ProjectCfg,
    /// Proveedores de modelos.
    #[serde(rename = "proveedores")]
    pub providers: BTreeMap<String, ProviderCfg>,
    /// Backends de agentes.
    #[serde(rename = "backends")]
    pub backends: BTreeMap<String, BackendCfg>,
    /// Rol → backend.
    #[serde(rename = "roles")]
    pub roles: BTreeMap<String, String>,
    /// Sandbox.
    #[serde(rename = "sandbox")]
    pub sandbox: SandboxCfg,
    /// Preferencias del usuario.
    #[serde(rename = "preferencias")]
    pub preferences: PrefsCfg,
    /// Servidores MCP cuyas tools se añaden al agente.
    #[serde(rename = "mcp")]
    pub mcp: BTreeMap<String, McpCfg>,
    /// Servidores de lenguaje por grupo (`rust`, `typescript`, `python`, `go`, `c`).
    #[serde(rename = "lsp")]
    pub lsp: BTreeMap<String, LspCfg>,
    /// Uso de recursos del equipo (`[recursos]`): perfil ligero para equipos modestos.
    #[serde(rename = "recursos")]
    pub resources: ResourcesCfg,
    /// Precios por modelo (`[precios.<modelo>]`).
    #[serde(rename = "precios")]
    pub prices: BTreeMap<String, PriceCfg>,
}

/// Sección `[recursos]`: cuánto puede gastar PublicCode en este equipo. Todo es opcional; lo que
/// falte sale del perfil (`auto` lo elige según la RAM y los núcleos).
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
#[serde(default)]
pub struct ResourcesCfg {
    /// `auto` (por defecto), `ligero` o `normal`.
    #[serde(rename = "perfil")]
    pub profile: Option<String>,
    /// Servidores de lenguaje vivos a la vez; al pasar de aquí se para el que lleva más sin usarse.
    #[serde(rename = "lsp_max")]
    pub lsp_max: Option<usize>,
    /// Minutos sin usarse tras los que se para un servidor de lenguaje (0 = nunca).
    #[serde(rename = "lsp_inactivo_min")]
    pub lsp_idle_min: Option<u64>,
    /// Tareas de un flujo en paralelo como máximo.
    #[serde(rename = "flujo_paralelo")]
    pub flow_parallel: Option<usize>,
}

/// Lo que se sabe del equipo para elegir el perfil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemInfo {
    /// RAM total en MB (None si no se pudo leer).
    pub mem_total_mb: Option<u64>,
    /// Núcleos lógicos.
    pub cpus: usize,
}

impl SystemInfo {
    /// Lee la RAM total (`/proc/meminfo` en Linux) y los núcleos del equipo.
    pub fn detect() -> SystemInfo {
        SystemInfo {
            mem_total_mb: mem_total_mb(),
            cpus: std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1),
        }
    }
}

#[cfg(target_os = "linux")]
fn mem_total_mb() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/meminfo").ok()?;
    parse_meminfo_total_mb(&s)
}

#[cfg(not(target_os = "linux"))]
fn mem_total_mb() -> Option<u64> {
    None
}

/// MB de la línea `MemTotal:` de `/proc/meminfo` (viene en kB).
pub fn parse_meminfo_total_mb(meminfo: &str) -> Option<u64> {
    let l = meminfo.lines().find(|l| l.starts_with("MemTotal:"))?;
    let kb: u64 = l.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024)
}

/// RAM por debajo de la cual `auto` elige el perfil ligero.
pub const LIGHT_MEM_MB: u64 = 6 * 1024;

/// Límites efectivos tras aplicar el perfil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resources {
    /// Si se usa el perfil ligero.
    pub light: bool,
    /// Servidores de lenguaje vivos a la vez (al menos 1).
    pub lsp_max: usize,
    /// Minutos sin uso tras los que se para un servidor de lenguaje (0 = nunca).
    pub lsp_idle_min: u64,
}

impl ResourcesCfg {
    /// Aplica el perfil: `ligero` → 1 servidor LSP y 5 min de inactividad; `normal` → 4 y 30 min;
    /// `auto` → ligero si hay menos de [`LIGHT_MEM_MB`] de RAM o 2 núcleos o menos.
    pub fn resolve(&self, sys: SystemInfo) -> Resources {
        let light = match self.profile.as_deref() {
            Some("ligero") => true,
            Some("normal") => false,
            _ => sys.mem_total_mb.is_some_and(|m| m < LIGHT_MEM_MB) || sys.cpus <= 2,
        };
        let (max, idle) = if light { (1, 5) } else { (4, 30) };
        Resources {
            light,
            lsp_max: self.lsp_max.unwrap_or(max).max(1),
            lsp_idle_min: self.lsp_idle_min.unwrap_or(idle),
        }
    }

    /// Tareas de un flujo en paralelo como máximo: lo configurado o, si no, 1 en perfil ligero y 4 en normal.
    pub fn flow_parallel_limit(&self, sys: SystemInfo) -> usize {
        let por_perfil = if self.resolve(sys).light { 1 } else { 4 };
        self.flow_parallel.unwrap_or(por_perfil).max(1)
    }
}

/// Un servidor de lenguaje (`[lsp.<grupo>]`).
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct LspCfg {
    /// Orden y argumentos, p. ej. `["pylsp"]`.
    #[serde(rename = "orden")]
    pub command: Vec<String>,
}

/// Un servidor MCP (`[mcp.<nombre>]`).
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct McpCfg {
    /// Orden y argumentos, p. ej. `["npx", "-y", "@modelcontextprotocol/server-github"]`.
    #[serde(rename = "orden")]
    pub command: Vec<String>,
    /// Variables de entorno (admite `{env:VAR}`).
    #[serde(rename = "entorno")]
    pub env: BTreeMap<String, String>,
    /// Pedir aprobación antes de cada llamada a sus tools.
    #[serde(rename = "preguntar")]
    pub ask: bool,
    /// No conectar.
    #[serde(rename = "desactivado")]
    pub disabled: bool,
}

/// Precio de un modelo en dólares por millón de tokens.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Deserialize)]
#[serde(default)]
pub struct PriceCfg {
    /// Dólares por millón de tokens de entrada (`entrada`).
    #[serde(rename = "entrada")]
    pub input: f64,
    /// Dólares por millón de tokens de salida (`salida`).
    #[serde(rename = "salida")]
    pub output: f64,
    /// Dólares por millón de tokens leídos de la caché (`cache`); sin él se cobran a `entrada`.
    #[serde(rename = "cache")]
    pub cache_read: Option<f64>,
}

/// Sección `[preferencias]` (sobre todo en la configuración global del usuario).
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct PrefsCfg {
    /// Proveedor por defecto (nombre de `[proveedores.*]`).
    #[serde(rename = "proveedor")]
    pub provider: Option<String>,
    /// Modelo por defecto.
    #[serde(rename = "modelo")]
    pub model: Option<String>,
    /// Tema de la TUI: `oscuro`, `claro` o `alto-contraste`.
    #[serde(rename = "tema")]
    pub theme: Option<String>,
    /// Tokens de entrada a partir de los que se compacta la conversación.
    #[serde(rename = "contexto_max")]
    pub max_context_tokens: Option<u64>,
    /// Capturar el ratón en la TUI (rueda y clic). Por defecto no, para no quitar la selección de texto de la terminal.
    #[serde(rename = "raton")]
    pub mouse: Option<bool>,
    /// Modo vi en la entrada de la TUI.
    #[serde(rename = "modo_vi")]
    pub vi_mode: Option<bool>,
    /// Presupuesto de una sesión en dólares: avisa al 80 % y para al 100 %.
    #[serde(rename = "presupuesto")]
    pub budget_usd: Option<f64>,
    /// Elementos de la línea de estado de la TUI, en orden: `modelo`, `tokens`, `contexto`, `coste`, `rama`, `modo`.
    #[serde(rename = "estado")]
    pub status: Option<Vec<String>>,
    /// Precio de los tokens de entrada, en dólares por millón (para el elemento `coste`).
    #[serde(rename = "precio_entrada")]
    pub price_in: Option<f64>,
    /// Precio de los tokens de salida, en dólares por millón.
    #[serde(rename = "precio_salida")]
    pub price_out: Option<f64>,
}

/// Ruta de la configuración global del usuario: `PCODE_CONFIG`, o
/// `%APPDATA%\\pcode\\pcode.toml` en Windows, o `$XDG_CONFIG_HOME/pcode/pcode.toml`
/// (por defecto `~/.config/pcode/pcode.toml`) en el resto.
pub fn user_config_path() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    if let Some(p) = std::env::var_os("PCODE_CONFIG").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.map(|b| b.join("pcode").join("pcode.toml"))
}

/// Sección `[proyecto]`.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct ProjectCfg {
    /// Archivos de instrucciones.
    #[serde(rename = "instrucciones")]
    pub instructions: Vec<String>,
    /// Forma de desarrollar: `tradicional` (por defecto) o `specs` (escribes la especificación y
    /// PublicCode planifica, implementa y verifica). Solo con `specs` se activa ese flujo.
    #[serde(rename = "desarrollo")]
    pub development: Option<String>,
}

impl ProjectCfg {
    /// ¿Está elegido el desarrollo guiado por especificaciones?
    pub fn specs_mode(&self) -> bool {
        self.development
            .as_deref()
            .is_some_and(|d| d.trim().eq_ignore_ascii_case("specs"))
    }
}

/// Un proveedor de modelos.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct ProviderCfg {
    /// Tipo: openai-compatible, anthropic, gemini.
    #[serde(rename = "tipo")]
    pub kind: String,
    /// URL base.
    pub url: String,
    /// Clave de API.
    #[serde(rename = "clave")]
    pub api_key: Option<String>,
    /// Modelo por defecto de este proveedor (si no se pide otro).
    #[serde(rename = "modelo")]
    pub model: Option<String>,
    /// Variable de entorno de la clave que no estaba definida al cargar (`clave = "{env:X}"`): el
    /// proveedor solo falla si se elige, no estropea el resto de la configuración.
    #[serde(skip)]
    pub missing_key_env: Option<String>,
}

/// Agentes externos que funcionan sin declararlos en `[backends.*]` (con su CLI oficial y la cuenta
/// del propio usuario): `pcode run --backend copilot` basta.
pub const BUILTIN_AGENTS: &[&str] = &["claude-code", "copilot", "gemini", "opencode"];

/// Un backend de agente.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct BackendCfg {
    /// Tipo: agente-cli, agente-github, modelo.
    #[serde(rename = "tipo")]
    pub kind: String,
    /// Binario de la CLI.
    #[serde(rename = "binario")]
    pub binary: Option<String>,
    /// Modelo.
    #[serde(rename = "modelo")]
    pub model: Option<String>,
}

/// Sección `[sandbox]`.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(default)]
pub struct SandboxCfg {
    /// Nivel por defecto.
    #[serde(rename = "nivel_por_defecto")]
    pub default_level: String,
    /// Política de red.
    #[serde(rename = "red")]
    pub network: String,
}

impl Default for SandboxCfg {
    fn default() -> Self {
        SandboxCfg {
            default_level: "N1".into(),
            network: "denegar".into(),
        }
    }
}

/// Sustituye cada `{env:NOMBRE}` por su valor.
pub fn expand_env(s: &str) -> Result<String, ConfigError> {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("{env:") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 5..];
        let Some(j) = after.find('}') else {
            out.push_str(&rest[i..]);
            return Ok(out);
        };
        let name = &after[..j];
        let val = std::env::var(name).map_err(|_| ConfigError::MissingEnv(name.to_string()))?;
        out.push_str(&val);
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

impl Config {
    /// Parsea un TOML y expande variables en proveedores.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Result<Config, ConfigError> {
        let mut c: Config = toml::from_str(s)?;
        for m in c.mcp.values_mut() {
            for a in m.command.iter_mut() {
                *a = expand_env(a)?;
            }
            for v in m.env.values_mut() {
                *v = expand_env(v)?;
            }
        }
        for p in c.providers.values_mut() {
            p.url = expand_env(&p.url)?;
            if let Some(k) = &p.api_key {
                match expand_env(k) {
                    Ok(v) => p.api_key = Some(v),
                    Err(ConfigError::MissingEnv(name)) => {
                        p.api_key = None;
                        p.missing_key_env = Some(name);
                    }
                    Err(e) => return Err(e),
                }
            }
            if let Some(m) = &p.model {
                p.model = Some(expand_env(m)?);
            }
        }
        Ok(c)
    }

    /// Precio del modelo (exacto o por el prefijo más largo).
    pub fn price_for(&self, model: &str) -> Option<PriceCfg> {
        if let Some(p) = self.prices.get(model) {
            return Some(*p);
        }
        self.prices
            .iter()
            .filter(|(k, _)| model.starts_with(k.as_str()))
            .max_by_key(|(k, _)| k.len())
            .map(|(_, p)| *p)
    }

    /// El backend `name`: el de `[backends.<name>]` si está, o el integrado para los agentes
    /// conocidos ([`BUILTIN_AGENTS`]), que no hace falta declarar.
    pub fn backend(&self, name: &str) -> Option<BackendCfg> {
        self.backends.get(name).cloned().or_else(|| {
            BUILTIN_AGENTS.contains(&name).then(|| BackendCfg {
                kind: "agente-cli".into(),
                binary: None,
                model: None,
            })
        })
    }

    /// Une la configuración global (`user`) y la del proyecto (`project`): el proyecto manda en
    /// los proveedores, backends y roles con el mismo nombre, en las instrucciones si las define y
    /// en cada preferencia que ponga. Si el proyecto define proveedores y no elige uno, se usa el
    /// primero del proyecto.
    pub fn merge(user: Config, project: Config) -> Config {
        let mut c = user;
        let project_first = project.providers.keys().next().cloned();
        c.providers.extend(project.providers);
        c.backends.extend(project.backends);
        c.roles.extend(project.roles);
        c.mcp.extend(project.mcp);
        c.lsp.extend(project.lsp);
        c.prices.extend(project.prices);
        let (dev, has_dev) = (
            project.project.development.clone(),
            project.project.development.is_some(),
        );
        if !project.project.instructions.is_empty() {
            c.project = project.project;
        }
        if has_dev {
            c.project.development = dev;
        }
        let p = project.preferences;
        c.preferences.provider = p
            .provider
            .or(project_first)
            .or(c.preferences.provider)
            .or_else(|| c.providers.keys().next().cloned());
        c.preferences.model = p.model.or(c.preferences.model);
        c.preferences.theme = p.theme.or(c.preferences.theme);
        c.preferences.mouse = p.mouse.or(c.preferences.mouse);
        c.preferences.vi_mode = p.vi_mode.or(c.preferences.vi_mode);
        c.preferences.max_context_tokens =
            p.max_context_tokens.or(c.preferences.max_context_tokens);
        c.preferences.budget_usd = p.budget_usd.or(c.preferences.budget_usd);
        c.preferences.status = p.status.or(c.preferences.status);
        c.preferences.price_in = p.price_in.or(c.preferences.price_in);
        c.preferences.price_out = p.price_out.or(c.preferences.price_out);
        c.sandbox = project.sandbox;
        let r = project.resources;
        c.resources.profile = r.profile.or(c.resources.profile);
        c.resources.lsp_max = r.lsp_max.or(c.resources.lsp_max);
        c.resources.lsp_idle_min = r.lsp_idle_min.or(c.resources.lsp_idle_min);
        c
    }

    /// Carga la configuración global del usuario (si existe) y la del proyecto, y las une con
    /// [`Config::merge`]. Devuelve también los archivos que se leyeron.
    pub fn load_layered(project: &Path) -> Result<(Config, Vec<std::path::PathBuf>), ConfigError> {
        let mut read = vec![];
        let user = match user_config_path() {
            Some(p) if p.is_file() => {
                read.push(p.clone());
                Config::load(&p)?
            }
            _ => Config::default(),
        };
        if project.is_file() {
            read.push(project.to_path_buf());
        }
        Ok((Config::merge(user, Config::load(project)?), read))
    }

    /// Lee un archivo; si no existe, devuelve la configuración por defecto.
    pub fn load(path: &Path) -> Result<Config, ConfigError> {
        match std::fs::read_to_string(path) {
            Ok(s) => Config::from_str(&s),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(ConfigError::Io(path.display().to_string(), e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_se_lee_y_expande_el_entorno() {
        // SAFETY de la prueba: solo este test usa PCODE_TEST_MCP_TOKEN.
        unsafe { std::env::set_var("PCODE_TEST_MCP_TOKEN", "secreto") };
        let c = Config::from_str(
            "[mcp.github]\norden = [\"npx\", \"-y\", \"srv\"]\nentorno = { TOKEN = \"{env:PCODE_TEST_MCP_TOKEN}\" }\npreguntar = true\n",
        )
        .unwrap();
        let m = &c.mcp["github"];
        assert_eq!(m.command, vec!["npx", "-y", "srv"]);
        assert_eq!(m.env["TOKEN"], "secreto");
        assert!(m.ask && !m.disabled);
    }

    #[test]
    fn clave_sin_variable_no_rompe_la_configuracion() {
        let c = Config::from_str(
            "[proveedores.raro]\ntipo = \"openai-compatible\"\nurl = \"http://x/v1\"\nclave = \"{env:PCODE_TEST_NO_EXISTE_JAMAS}\"\nmodelo = \"m1\"\n",
        )
        .unwrap();
        let p = &c.providers["raro"];
        assert!(p.api_key.is_none());
        assert_eq!(
            p.missing_key_env.as_deref(),
            Some("PCODE_TEST_NO_EXISTE_JAMAS")
        );
        assert_eq!(p.model.as_deref(), Some("m1"));
    }

    #[test]
    fn recursos_perfil_auto_ligero_y_normal() {
        let modesto = SystemInfo {
            mem_total_mb: Some(3735),
            cpus: 2,
        };
        let grande = SystemInfo {
            mem_total_mb: Some(32 * 1024),
            cpus: 16,
        };
        let auto = ResourcesCfg::default();
        assert_eq!(
            auto.resolve(modesto),
            Resources {
                light: true,
                lsp_max: 1,
                lsp_idle_min: 5
            }
        );
        assert!(!auto.resolve(grande).light);
        assert_eq!(auto.resolve(grande).lsp_max, 4);
        // Sin poder leer la RAM, mandan los núcleos.
        let sin_ram = SystemInfo {
            mem_total_mb: None,
            cpus: 8,
        };
        assert!(!auto.resolve(sin_ram).light);
        let c = Config::from_str(
            "[recursos]\nperfil = \"ligero\"\nlsp_max = 0\nlsp_inactivo_min = 0\n",
        )
        .unwrap();
        let r = c.resources.resolve(grande);
        assert!(r.light);
        assert_eq!(r.lsp_max, 1, "al menos un servidor");
        assert_eq!(r.lsp_idle_min, 0, "0 = no parar nunca");
        let normal = Config::from_str("[recursos]\nperfil = \"normal\"\n").unwrap();
        assert!(!normal.resources.resolve(modesto).light);
        assert_eq!(
            parse_meminfo_total_mb("MemTotal:        3824836 kB\nMemFree: 1 kB\n"),
            Some(3735)
        );
        assert_eq!(parse_meminfo_total_mb("nada"), None);
    }

    #[test]
    fn flujo_paralelo_por_perfil() {
        let modesto = SystemInfo {
            mem_total_mb: Some(3735),
            cpus: 2,
        };
        let grande = SystemInfo {
            mem_total_mb: Some(32 * 1024),
            cpus: 16,
        };
        assert_eq!(ResourcesCfg::default().flow_parallel_limit(modesto), 1);
        assert_eq!(ResourcesCfg::default().flow_parallel_limit(grande), 4);
    }

    #[test]
    fn flujo_paralelo_configurado_manda() {
        let modesto = SystemInfo {
            mem_total_mb: Some(3735),
            cpus: 2,
        };
        let c = Config::from_str("[recursos]\nflujo_paralelo = 8\n").unwrap();
        assert_eq!(c.resources.flow_parallel_limit(modesto), 8);
        let cero = Config::from_str("[recursos]\nflujo_paralelo = 0\n").unwrap();
        assert_eq!(cero.resources.flow_parallel_limit(modesto), 1);
    }

    #[test]
    fn recursos_el_proyecto_manda_campo_a_campo() {
        let user =
            Config::from_str("[recursos]\nperfil = \"ligero\"\nlsp_inactivo_min = 2\n").unwrap();
        let project = Config::from_str("[recursos]\nlsp_max = 3\n").unwrap();
        let c = Config::merge(user, project);
        assert_eq!(c.resources.profile.as_deref(), Some("ligero"));
        assert_eq!(c.resources.lsp_max, Some(3));
        assert_eq!(c.resources.lsp_idle_min, Some(2));
    }

    #[test]
    fn merge_proyecto_manda_y_global_rellena() {
        let user = Config::from_str(
            "[preferencias]\nmodelo = \"m-global\"\ntema = \"claro\"\n[proveedores.anthropic]\ntipo = \"anthropic\"\n",
        )
        .unwrap();
        let only_user = Config::merge(user.clone(), Config::default());
        assert_eq!(only_user.preferences.provider.as_deref(), Some("anthropic"));
        let project = Config::from_str(
            "[preferencias]\nmodelo = \"m-proyecto\"\n[proveedores.litellm]\ntipo = \"openai-compatible\"\nurl = \"http://x\"\n",
        )
        .unwrap();
        let c = Config::merge(user, project);
        assert_eq!(c.providers.len(), 2);
        assert_eq!(c.preferences.provider.as_deref(), Some("litellm"));
        assert_eq!(c.preferences.model.as_deref(), Some("m-proyecto"));
        assert_eq!(c.preferences.theme.as_deref(), Some("claro"));
    }

    #[test]
    fn load_layered_lee_pcode_config() {
        let d = tempfile::tempdir().unwrap();
        let g = d.path().join("global.toml");
        std::fs::write(&g, "[preferencias]\nmodelo = \"g\"\n").unwrap();
        // SAFETY de la prueba: ningún otro test de este crate lee PCODE_CONFIG.
        unsafe { std::env::set_var("PCODE_CONFIG", &g) };
        let (c, read) = Config::load_layered(&d.path().join("no-existe.toml")).unwrap();
        unsafe { std::env::remove_var("PCODE_CONFIG") };
        assert_eq!(c.preferences.model.as_deref(), Some("g"));
        assert_eq!(read, vec![g]);
    }

    const EJEMPLO: &str = r#"
[proyecto]
instrucciones = ["AGENTS.md"]
[proveedores.litellm]
tipo = "openai-compatible"
url = "http://127.0.0.1:30400/v1"
clave = "k"
[backends.claude-code]
tipo = "agente-cli"
binario = "claude"
[backends.copilot]
tipo = "agente-cli"
[backends.copilot-github]
tipo = "agente-github"
[backends.gemini]
tipo = "agente-cli"
[backends.glm]
tipo = "modelo"
modelo = "litellm/GLM-5.3-Flash"
[roles]
planificador = "claude-code"
[sandbox]
nivel_por_defecto = "N1"
red = "denegar"
"#;

    #[test]
    fn parsea_ejemplo_del_readme() {
        let c = Config::from_str(EJEMPLO).unwrap();
        assert_eq!(c.providers.len(), 1);
        assert_eq!(c.backends.len(), 5);
    }
    #[test]
    fn agentes_integrados_sin_declararlos() {
        let c = Config::default();
        let b = c.backend("copilot").unwrap();
        assert_eq!(b.kind, "agente-cli");
        assert!(b.binary.is_none());
        assert!(c.backend("claude-code").is_some() && c.backend("opencode").is_some());
        assert!(c.backend("glm").is_none());
        // Lo declarado manda sobre lo integrado.
        let c = Config::from_str(
            "[backends.copilot]\ntipo = \"agente-cli\"\nbinario = \"/opt/copilot\"\nmodelo = \"m\"",
        )
        .unwrap();
        let b = c.backend("copilot").unwrap();
        assert_eq!(b.binary.as_deref(), Some("/opt/copilot"));
        assert_eq!(b.model.as_deref(), Some("m"));
    }
    #[test]
    fn expand_env_sustituye() {
        // SAFETY-free: variable única de este test.
        unsafe { std::env::set_var("PCODE_TEST_X", "abc") };
        assert_eq!(expand_env("k={env:PCODE_TEST_X}").unwrap(), "k=abc");
    }
    #[test]
    fn expand_env_falta_variable() {
        assert!(matches!(
            expand_env("{env:PCODE_NO_EXISTE_9}"),
            Err(ConfigError::MissingEnv(_))
        ));
    }
    #[test]
    fn load_sin_archivo_da_default() {
        let c = Config::load(Path::new("/no/existe/pcode.toml")).unwrap();
        assert!(c.providers.is_empty());
    }
    #[test]
    fn sandbox_por_defecto_es_n1_sin_red() {
        let c = Config::default();
        assert_eq!(c.sandbox.default_level, "N1");
        assert_eq!(c.sandbox.network, "denegar");
    }

    #[test]
    fn raton_preferencia_se_lee() {
        let c = toml::from_str::<Config>("[preferencias]\nraton = true\n").unwrap();
        assert_eq!(c.preferences.mouse, Some(true));
        let sin = toml::from_str::<Config>("[preferencias]\n").unwrap();
        assert_eq!(sin.preferences.mouse, None);
    }

    #[test]
    fn modo_vi_preferencia_se_lee() {
        let c = toml::from_str::<Config>("[preferencias]\nmodo_vi = true\n").unwrap();
        assert_eq!(c.preferences.vi_mode, Some(true));
        let sin = toml::from_str::<Config>("[preferencias]\n").unwrap();
        assert_eq!(sin.preferences.vi_mode, None);
    }

    #[test]
    fn precios_se_leen() {
        let c = Config::from_str("[precios.m1]\nentrada = 3\nsalida = 15\ncache = 0.3\n").unwrap();
        let p = c.price_for("m1").unwrap();
        assert_eq!(p.input, 3.0);
        assert_eq!(p.output, 15.0);
        assert_eq!(p.cache_read, Some(0.3));
    }

    #[test]
    fn precios_por_prefijo_mas_largo() {
        let c = Config::from_str(
            "[precios.claude]\nentrada = 1\nsalida = 2\n[precios.claude-sonnet]\nentrada = 3\nsalida = 15\n",
        )
        .unwrap();
        let p = c.price_for("claude-sonnet-5-5").unwrap();
        assert_eq!(p.input, 3.0);
        assert_eq!(p.output, 15.0);
    }

    #[test]
    fn precios_proyecto_manda_y_presupuesto() {
        let user = Config::from_str("[preferencias]\npresupuesto = 5\n").unwrap();
        let project = Config::from_str("[preferencias]\npresupuesto = 2\n").unwrap();
        let c = Config::merge(user, project);
        assert_eq!(c.preferences.budget_usd, Some(2.0));
    }

    #[test]
    fn linea_de_estado_preferencias_se_leen() {
        let c = toml::from_str::<Config>(
            "[preferencias]\nestado = [\"modelo\", \"rama\", \"contexto\", \"coste\"]\nprecio_entrada = 3.0\nprecio_salida = 15.0\n",
        )
        .unwrap();
        assert_eq!(
            c.preferences.status,
            Some(vec![
                "modelo".to_string(),
                "rama".to_string(),
                "contexto".to_string(),
                "coste".to_string()
            ])
        );
        assert_eq!(c.preferences.price_in, Some(3.0));
        assert_eq!(c.preferences.price_out, Some(15.0));
        let sin = toml::from_str::<Config>("[preferencias]\n").unwrap();
        assert_eq!(sin.preferences.status, None);
        assert_eq!(sin.preferences.price_in, None);
        assert_eq!(sin.preferences.price_out, None);
    }
}
