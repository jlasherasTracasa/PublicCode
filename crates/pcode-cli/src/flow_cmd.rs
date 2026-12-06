//! `pcode flow run|estado|siguiente|comprobar|desglosar`.
use crate::backend_run::build_backend;
use crate::provider::{build_provider, pick_model};
use anyhow::Context;
use pcode_backends::Backend;
use pcode_config::Config;
use pcode_flow::board::{board, next, render_board};
use pcode_flow::brief::parse_brief;
use pcode_flow::budget::FlowBudget;
use pcode_flow::lint::lint_task;
use pcode_flow::report::flow_report;
use pcode_flow::retry::RetryPolicy;
use pcode_flow::runner::{Runner, RunnerCfg};
use pcode_flow::scheduler::Limits;
use pcode_flow::split::{check_split, parse_blocks, split_prompt};
use pcode_flow::{Dag, task};
use pcode_models::{ChatRequest, Message};
use pcode_sandbox::Network;
use pcode_store::Store;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// Subcomandos de flujo.
#[derive(Debug, clap::Subcommand)]
pub enum FlowCmd {
    /// Ejecuta las tareas hasta que no quede nada por hacer.
    Run {
        /// Directorio con las tareas `.md`.
        #[arg(long, default_value = "tareas")]
        tareas: PathBuf,
        /// Tareas en paralelo como máximo (por defecto, el límite del perfil de recursos).
        #[arg(long)]
        paralelo: Option<usize>,
        /// Intentos máximos por tarea.
        #[arg(long, default_value_t = 3)]
        intentos: u32,
        /// Backend por defecto (de `[backends.*]`).
        #[arg(long)]
        backend: String,
        /// Backend al que escalar en el tercer intento.
        #[arg(long)]
        escalar: Option<String>,
        /// Ciclos máximos (0 = hasta quedar ocioso).
        #[arg(long, default_value_t = 1000)]
        ciclos: u32,
        /// Archivo de configuración.
        #[arg(long, default_value = "pcode.toml")]
        config: PathBuf,
        /// No rechazar los cambios fuera de la lista `toca` de cada tarea.
        #[arg(long)]
        sin_toca: bool,
        /// Empieza un flujo nuevo en lugar de retomar el anterior.
        #[arg(long)]
        nuevo: bool,
        /// Tokens totales (entrada más salida) que puede gastar el flujo.
        #[arg(long)]
        max_tokens: Option<u64>,
        /// Coste máximo estimado del flujo, en euros.
        #[arg(long)]
        max_euros: Option<f64>,
        /// Duración máxima del flujo, en minutos.
        #[arg(long)]
        max_minutos: Option<u64>,
        /// Euros por millón de tokens de entrada.
        #[arg(long, default_value_t = 0.0)]
        precio_entrada: f64,
        /// Euros por millón de tokens de salida.
        #[arg(long, default_value_t = 0.0)]
        precio_salida: f64,
    },
    /// Pide parar el flujo: no se lanzan más tareas.
    Parar,
    /// Muestra el estado del flujo.
    Estado {
        /// Directorio con las tareas `.md`.
        #[arg(long, default_value = "tareas")]
        tareas: PathBuf,
        /// Formato de salida: `texto` o `json`.
        #[arg(long = "formato", default_value = "texto")]
        format: String,
    },
    /// Muestra las tareas listas que más desbloquean.
    Siguiente {
        /// Directorio con las tareas `.md`.
        #[arg(long, default_value = "tareas")]
        tareas: PathBuf,
        /// Número máximo de tareas.
        #[arg(short, default_value_t = 5)]
        n: usize,
        /// Imprime solo los ids, uno por línea.
        #[arg(long)]
        ids: bool,
        /// Formato de salida: `texto` o `json`.
        #[arg(long = "formato", default_value = "texto")]
        format: String,
    },
    /// Comprueba que las tareas son aptas para un modelo pequeño.
    Comprobar {
        /// Directorio con las tareas `.md`.
        #[arg(long, default_value = "tareas")]
        tareas: PathBuf,
        /// Formato de salida: `texto` o `json`.
        #[arg(long = "formato", default_value = "texto")]
        format: String,
    },
    /// Parte una tarea grande en subtareas y las deja como borrador en `borradores/`.
    Desglosar {
        /// Id de la tarea a partir.
        tarea: String,
        /// Directorio con las tareas `.md`.
        #[arg(long, default_value = "tareas")]
        tareas: PathBuf,
        /// Permite sobrescribir borradores que ya existen.
        #[arg(long = "sobrescribir")]
        overwrite: bool,
        /// Modelo.
        #[arg(long = "modelo")]
        model: Option<String>,
        /// Proveedor de `[proveedores]`.
        #[arg(long = "proveedor")]
        provider: Option<String>,
        /// Configuración del proyecto.
        #[arg(long = "config", default_value = "pcode.toml")]
        config: PathBuf,
    },
    /// Informe final del flujo: qué se integró, intentos, coste y bloqueos.
    Informe {
        /// Directorio con las tareas `.md`.
        #[arg(long, default_value = "tareas")]
        tareas: PathBuf,
        /// Archivo donde escribir el informe (por defecto, stdout).
        #[arg(long)]
        salida: Option<PathBuf>,
    },
}

/// Ids de las tareas que ya tienen informe en `root/informes/<id>.md` (y no está bloqueado).
pub fn done_ids(root: &Path, tasks: &[pcode_flow::TaskDef]) -> std::collections::HashSet<String> {
    tasks
        .iter()
        .filter(|t| task::report_done(&root.join("informes").join(format!("{}.md", t.id))))
        .map(|t| t.id.clone())
        .collect()
}

/// Tareas del directorio y eventos guardados del flujo (vacíos si aún no hay `.pcode/flow.db`).
pub fn load_flow(
    tareas: &Path,
) -> anyhow::Result<(Vec<pcode_flow::TaskDef>, Vec<pcode_flow::FlowEvent>)> {
    let tasks = task::load_dir(tareas).map_err(anyhow::Error::msg)?;
    let db = std::env::current_dir()?.join(".pcode/flow.db");
    if !db.exists() {
        return Ok((tasks, Vec::new()));
    }
    let store = Store::open(&db)?;
    let Some(s) = store.sessions(50)?.into_iter().find(|s| s.task == "flujo") else {
        return Ok((tasks, Vec::new()));
    };
    let eventos = pcode_flow::events::load(&store, s.id)?;
    Ok((tasks, eventos))
}

/// Sesión del flujo: reutiliza la más reciente con `task == "flujo"`, o crea una nueva si `fresh`.
fn session(store: &Store, fresh: bool) -> anyhow::Result<i64> {
    if !fresh && let Some(s) = store.sessions(50)?.into_iter().find(|s| s.task == "flujo") {
        return Ok(s.id);
    }
    Ok(store.create_session("flujo", "flujo")?)
}

fn runner(
    tareas: &Path,
    cfg: RunnerCfg,
    backends: HashMap<String, Arc<dyn Backend>>,
    fresh: bool,
) -> anyhow::Result<Runner> {
    let dag = Dag::new(task::load_dir(tareas).map_err(anyhow::Error::msg)?)
        .map_err(anyhow::Error::msg)?;
    let store = Store::open(&std::env::current_dir()?.join(".pcode/flow.db"))?;
    let sid = session(&store, fresh)?;
    Ok(Runner::new(dag, store, sid, backends, cfg))
}

/// Acepta solo los formatos `texto` y `json`.
fn comprobar_formato(format: &str) -> anyhow::Result<()> {
    if format != "texto" && format != "json" {
        anyhow::bail!("formato desconocido: {format} (usa texto o json)");
    }
    Ok(())
}

/// Ejecuta un subcomando de flujo.
/// Paralelismo real: lo pedido con `--paralelo`, sin pasar del límite del perfil.
pub fn effective_parallel(flag: Option<usize>, limit: usize) -> usize {
    flag.unwrap_or(limit).min(limit).max(1)
}

pub async fn flow_cmd(c: FlowCmd) -> anyhow::Result<i32> {
    match c {
        FlowCmd::Run {
            tareas,
            paralelo,
            intentos,
            backend,
            escalar,
            ciclos,
            config,
            sin_toca,
            nuevo,
            max_tokens,
            max_euros,
            max_minutos,
            precio_entrada,
            precio_salida,
        } => {
            let conf = Config::load(&config)?;
            let limit = conf
                .resources
                .flow_parallel_limit(pcode_config::SystemInfo::detect());
            if paralelo.is_some_and(|p| p > limit) {
                eprintln!(
                    "paralelo limitado a {limit} por el perfil de recursos (súbelo con [recursos] flujo_paralelo)"
                );
            }
            let mut backends: HashMap<String, Arc<dyn Backend>> = HashMap::new();
            for name in std::iter::once(&backend).chain(escalar.iter()) {
                backends.insert(name.clone(), Arc::from(build_backend(name, &conf, None)?));
            }
            let cfg = RunnerCfg {
                repo: std::env::current_dir()?,
                limits: Limits {
                    max_parallel: effective_parallel(paralelo, limit),
                    max_attempts: intentos,
                },
                default_backend: backend,
                retry: RetryPolicy {
                    max_attempts: intentos,
                    escalate_to: escalar,
                },
                task_timeout: Duration::from_secs(7200),
                network: if conf.sandbox.network == "permitir" {
                    Network::Open
                } else {
                    Network::None
                },
                enforce_scope: !sin_toca,
                budget: FlowBudget {
                    max_tokens,
                    max_eur: max_euros,
                    max_minutes: max_minutos,
                    eur_per_mtok_in: precio_entrada,
                    eur_per_mtok_out: precio_salida,
                },
            };
            let presupuesto = cfg.budget;
            let mut r = runner(&tareas, cfg, backends, nuevo)?;
            let _ = std::fs::remove_file(".pcode/STOP");
            let retomadas = r.recover().map_err(anyhow::Error::msg)?;
            if !retomadas.is_empty() {
                eprintln!(
                    "retomo {} tareas interrumpidas: {}",
                    retomadas.len(),
                    retomadas.join(", ")
                );
            }
            let s = r
                .run_until_idle(ciclos)
                .await
                .map_err(anyhow::Error::msg)
                .context("flujo")?;
            let md = r.status_md().map_err(anyhow::Error::msg)?;
            std::fs::create_dir_all(".pcode")?;
            std::fs::write(".pcode/estado.md", &md)?;
            let (tasks, eventos) = load_flow(&tareas)?;
            std::fs::write(
                ".pcode/informe-flujo.md",
                flow_report(&tasks, &eventos, &presupuesto),
            )?;
            eprintln!("informe: .pcode/informe-flujo.md");
            eprintln!(
                "integradas: {} · fallos: {} · bloqueadas: {}",
                s.integrated.len(),
                s.failed.len(),
                s.blocked.len()
            );
            if let Some(motivo) = &s.budget_stop {
                eprintln!("parado: {motivo}");
                return Ok(3);
            }
            Ok(if s.blocked.is_empty() { 0 } else { 3 })
        }
        FlowCmd::Parar => {
            std::fs::create_dir_all(".pcode")?;
            std::fs::write(".pcode/STOP", "")?;
            println!("parada pedida: las tareas en marcha terminan y no se lanzan más");
            Ok(0)
        }
        FlowCmd::Estado { tareas, format } => {
            comprobar_formato(&format)?;
            let (tasks, eventos) = load_flow(&tareas)?;
            let root = std::env::current_dir()?;
            let rows = board(
                &tasks,
                &done_ids(&root, &tasks),
                &pcode_flow::FlowState::replay(&eventos),
            );
            if format == "json" {
                println!("{}", serde_json::to_string(&rows)?);
            } else {
                print!("{}", render_board(&rows));
            }
            Ok(0)
        }
        FlowCmd::Siguiente {
            tareas,
            n,
            ids,
            format,
        } => {
            comprobar_formato(&format)?;
            let (tasks, eventos) = load_flow(&tareas)?;
            let root = std::env::current_dir()?;
            let rows = board(
                &tasks,
                &done_ids(&root, &tasks),
                &pcode_flow::FlowState::replay(&eventos),
            );
            let sel = next(&rows, n);
            if sel.is_empty() {
                eprintln!("no hay tareas listas");
                return Ok(0);
            }
            if ids {
                for r in &sel {
                    println!("{}", r.id);
                }
            } else if format == "json" {
                println!("{}", serde_json::to_string(&sel)?);
            } else {
                for r in &sel {
                    println!("▶ {}\tdesbloquea {}", r.id, r.unblocks);
                }
            }
            Ok(0)
        }
        FlowCmd::Comprobar { tareas, format } => {
            comprobar_formato(&format)?;
            let tasks = task::load_dir(&tareas).map_err(anyhow::Error::msg)?;
            let root = std::env::current_dir()?;
            let done = done_ids(&root, &tasks);
            let abiertas = tasks.iter().filter(|t| !done.contains(&t.id)).count();
            let problemas =
                pcode_flow::lint::lint_all(&tasks, &done, &|p: &str| root.join(p).exists());
            if format == "json" {
                println!(
                    "{}",
                    serde_json::json!({"tareas": abiertas, "problemas": problemas})
                );
            } else {
                for p in &problemas {
                    println!("✗ {}: [{}] {}", p.task, p.rule, p.message);
                }
                let con_problemas: std::collections::HashSet<&str> =
                    problemas.iter().map(|p| p.task.as_str()).collect();
                println!(
                    "{abiertas} tareas comprobadas, {} con problemas",
                    con_problemas.len()
                );
            }
            Ok(if problemas.is_empty() { 0 } else { 2 })
        }

        FlowCmd::Desglosar {
            tarea,
            tareas,
            overwrite,
            model,
            provider,
            config,
        } => {
            let tasks = task::load_dir(&tareas).map_err(anyhow::Error::msg)?;
            let root = std::env::current_dir()?;
            let exists = |p: &str| root.join(p).exists();
            let Some(madre) = tasks.iter().find(|t| t.id == tarea) else {
                anyhow::bail!("no existe la tarea {tarea}");
            };
            let issues = lint_task(madre, &parse_brief(&madre.body), &exists);
            if issues.is_empty() {
                println!("la tarea {tarea} ya es apta: no hace falta partirla");
                return Ok(0);
            }
            let (conf, _) = Config::load_layered(&config)?;
            let sel = build_provider(&conf, provider.as_deref())?;
            let modelo = pick_model(model.as_deref(), &conf, &sel);
            // Hasta 3 rondas: cada ronda corrige los problemas de la anterior.
            let mut anterior: Option<(String, Vec<String>)> = None;
            let mut aceptados: Option<Vec<(String, String)>> = None;
            let mut ultimos: Vec<String> = Vec::new();
            for _ronda in 0..3 {
                let prompt = match &anterior {
                    None => split_prompt(madre, &issues, None),
                    Some((resp, probs)) => {
                        split_prompt(madre, &issues, Some((resp.as_str(), probs.as_slice())))
                    }
                };
                let req = ChatRequest {
                    model: modelo.clone(),
                    messages: vec![Message::user(prompt)],
                    tools: vec![],
                    max_tokens: Some(8000),
                    ..Default::default()
                };
                let r = sel.provider.chat(&req).await?;
                let texto = r.message.content.clone();
                let bloques = parse_blocks(&texto);
                let (_, problemas) = check_split(madre, &bloques, &tasks, &exists);
                if problemas.is_empty() {
                    aceptados = Some(bloques);
                    break;
                }
                ultimos = problemas.clone();
                anterior = Some((texto, problemas));
            }
            let Some(bloques) = aceptados else {
                for p in &ultimos {
                    eprintln!("✗ {p}");
                }
                return Ok(2);
            };
            let dir = tareas.join("borradores");
            let rutas: Vec<PathBuf> = bloques
                .iter()
                .map(|(nombre, _)| dir.join(format!("{nombre}.md")))
                .collect();
            if !overwrite && let Some(ruta) = rutas.iter().find(|r| r.exists()) {
                eprintln!("ya existe {} (usa --sobrescribir)", ruta.display());
                return Ok(2);
            }
            std::fs::create_dir_all(&dir)?;
            for (ruta, (_, contenido)) in rutas.iter().zip(&bloques) {
                std::fs::write(ruta, format!("{contenido}\n"))?;
                println!("borrador: {}", ruta.display());
            }
            println!(
                "Revísalas y muévelas a {} cuando estén bien.",
                tareas.display()
            );
            Ok(0)
        }
        FlowCmd::Informe { tareas, salida } => {
            let (tasks, eventos) = load_flow(&tareas)?;
            let md = flow_report(&tasks, &eventos, &FlowBudget::default());
            match salida {
                Some(ruta) => {
                    if let Some(carpeta) = ruta.parent().filter(|p| !p.as_os_str().is_empty()) {
                        std::fs::create_dir_all(carpeta)?;
                    }
                    std::fs::write(&ruta, &md)?;
                    println!("informe: {}", ruta.display());
                }
                None => print!("{md}"),
            }
            Ok(0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{effective_parallel, session};
    use pcode_store::Store;

    /// El paralelismo pedido nunca pasa del límite del perfil y como mínimo es 1.
    #[test]
    fn paralelo_efectivo_respeta_el_limite() {
        assert_eq!(effective_parallel(None, 4), 4);
        assert_eq!(effective_parallel(Some(2), 4), 2);
        assert_eq!(effective_parallel(Some(9), 4), 4);
        assert_eq!(effective_parallel(Some(0), 4), 1);
    }

    /// Reutiliza la sesión del flujo y solo crea una nueva al pedirla con `fresh`.
    #[test]
    fn reanudar_sesion_existente_o_nueva() {
        let store = Store::open_in_memory().unwrap();
        let a = session(&store, false).unwrap();
        let b = session(&store, false).unwrap();
        assert_eq!(a, b);
        let c = session(&store, true).unwrap();
        assert_ne!(c, a);
        let d = session(&store, false).unwrap();
        assert_eq!(d, c);
    }
}
