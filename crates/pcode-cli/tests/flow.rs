//! `pcode flow comprobar`: salida legible, `--formato json` y tareas ya hechas.
use assert_cmd::Command;
use predicates::prelude::*;
use std::path::Path;

/// Tarea mal escrita: sin `Toca`, `Firmas` ni objetivo largo.
const MALA: &str = "<!-- acepta: true -->\n# mala\n**Fase** F1 · **Ejecutor** haiku · **Talla** S\n## Objetivo\nhaz algo\n";

/// Directorio temporal con `tareas/mala.md`.
fn proyecto() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("tareas")).unwrap();
    std::fs::write(d.path().join("tareas/mala.md"), MALA).unwrap();
    d
}

/// Lanza `pcode flow comprobar` (más `extra`) en `d`.
fn comprobar(d: &Path, extra: &[&str]) -> assert_cmd::assert::Assert {
    Command::cargo_bin("pcode")
        .unwrap()
        .current_dir(d)
        .env("NO_COLOR", "1")
        .args(["flow", "comprobar"])
        .args(extra)
        .assert()
}

#[test]
fn comprobar_tarea_mala_sale_con_2() {
    let d = proyecto();
    comprobar(d.path(), &[])
        .code(2)
        .stdout(predicate::str::contains("✗ mala: [objetivo]"))
        .stdout(predicate::str::contains(
            "1 tareas comprobadas, 1 con problemas",
        ));
}

#[test]
fn comprobar_json_lista_problemas() {
    let d = proyecto();
    let salida = comprobar(d.path(), &["--formato", "json"])
        .code(2)
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&salida).expect("salida JSON válida");
    assert_eq!(v["tareas"], 1);
    let problemas = v["problemas"].as_array().expect("problemas es una lista");
    assert!(!problemas.is_empty(), "debe haber algún problema");
    assert!(problemas[0]["regla"].is_string());
}

/// Tarea `a` y tarea `b` (depende de `a`) en `tareas/`.
fn tablero_proyecto() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("tareas")).unwrap();
    std::fs::write(
        d.path().join("tareas/a.md"),
        "<!-- acepta: true -->\n<!-- modo: aislado -->\n# a\n",
    )
    .unwrap();
    std::fs::write(
        d.path().join("tareas/b.md"),
        "<!-- acepta: true -->\n<!-- modo: aislado -->\n<!-- depende: a -->\n# b\n",
    )
    .unwrap();
    d
}

/// Lanza `pcode flow <sub>` con `args` en `d`.
fn flow(d: &Path, sub: &str, args: &[&str]) -> assert_cmd::assert::Assert {
    Command::cargo_bin("pcode")
        .unwrap()
        .current_dir(d)
        .env("NO_COLOR", "1")
        .args(["flow", sub])
        .args(args)
        .assert()
}

#[test]
fn tablero_siguiente_da_la_lista() {
    let d = tablero_proyecto();
    flow(d.path(), "siguiente", &["--ids"])
        .code(0)
        .stdout("a\n");
}

#[test]
fn tablero_estado_explica_el_bloqueo() {
    let d = tablero_proyecto();
    flow(d.path(), "estado", &[])
        .code(0)
        .stdout(predicate::str::contains("listas 1 · esperando 1"))
        .stdout(predicate::str::contains("… b — espera a a"));
}

#[test]
fn tablero_informe_cierra_la_tarea() {
    let d = tablero_proyecto();
    std::fs::create_dir(d.path().join("informes")).unwrap();
    std::fs::write(d.path().join("informes/a.md"), "# a\n").unwrap();
    flow(d.path(), "siguiente", &["--ids"])
        .code(0)
        .stdout("b\n");
}

#[test]
fn tablero_estado_json() {
    let d = tablero_proyecto();
    let salida = flow(d.path(), "estado", &["--formato", "json"])
        .code(0)
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&salida).expect("salida JSON válida");
    let filas = v.as_array().expect("la salida es una lista");
    assert_eq!(filas.len(), 2);
}

#[test]
fn comprobar_salta_las_hechas() {
    let d = proyecto();
    std::fs::create_dir(d.path().join("informes")).unwrap();
    std::fs::write(d.path().join("informes/mala.md"), "# mala\n").unwrap();
    comprobar(d.path(), &[])
        .code(0)
        .stdout(predicate::str::contains("0 tareas comprobadas"));
}

/// Respuesta del modelo simulado con `content` y sin tools.
fn respuesta(content: &str) -> serde_json::Value {
    serde_json::json!({"message":{"role":"assistant","content":content,"tool_calls":[]},
        "usage":{"input_tokens":1,"output_tokens":1,"cached_input_tokens":0},"stop_reason":"EndTurn"})
}

/// Lanza `pcode flow desglosar T1` en `d` con el guion `guion` para el modelo simulado.
fn desglosar(d: &Path, guion: serde_json::Value) -> assert_cmd::assert::Assert {
    let s = d.join(".guion.json");
    std::fs::write(&s, guion.to_string()).unwrap();
    Command::cargo_bin("pcode")
        .unwrap()
        .current_dir(d)
        .env("PCODE_MOCK_SCRIPT", &s)
        .env("NO_COLOR", "1")
        .args(["flow", "desglosar", "T1"])
        .assert()
}

/// Texto de una subtarea válida (talla S, pasa el lint) con id y dependencia dados.
fn valida(id: &str, depende: &str) -> String {
    let objetivo = format!(
        "1. Crea a.rs con una función. {}\n2. Comprueba que compila.",
        "Detalle del paso. ".repeat(20)
    );
    format!(
        "<!-- acepta: cargo test -p pcode-flow split:: -->\n<!-- modo: aislado -->\n<!-- depende: {depende} -->\n\
         # {id} — Crear a\n**Fase** F1 · **Ejecutor** haiku · **Talla** S · **Depende de** —\n\
         ## Toca (los únicos archivos)\n- `a.rs`\n## Contexto\n- nada que leer antes\n\
         ## Objetivo\n{objetivo}\n## Firmas\n```rust\npub fn a();\n```\n\
         ## Tests\n- `crea_a`: tras la tarea existe a.rs con la función\n"
    )
}

/// Respuesta del modelo con dos subtareas válidas `T1a` y `T1b`.
fn dos_subtareas() -> String {
    format!(
        "<<<T1a.md\n{}>>>\n<<<T1b.md\n{}>>>\n",
        valida("T1a", ""),
        valida("T1b", "T1a")
    )
}

/// Proyecto con una tarea `T1` que no pasa el lint (objetivo de una frase, sin `Toca`).
fn proyecto_desglosar() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("tareas")).unwrap();
    std::fs::write(
        d.path().join("tareas/T1.md"),
        "<!-- acepta: true -->\n# T1 — madre\n**Fase** F1 · **Ejecutor** haiku · **Talla** L\n## Objetivo\nPartir.\n",
    )
    .unwrap();
    d
}

#[test]
fn desglosar_escribe_borradores() {
    let d = proyecto_desglosar();
    desglosar(d.path(), serde_json::json!([respuesta(&dos_subtareas())]))
        .code(0)
        .stdout(predicate::str::contains(
            "borrador: tareas/borradores/T1a.md",
        ));
    assert!(d.path().join("tareas/borradores/T1a.md").exists());
    assert!(d.path().join("tareas/borradores/T1b.md").exists());
}

#[test]
fn desglosar_no_pisa_sin_permiso() {
    let d = proyecto_desglosar();
    desglosar(d.path(), serde_json::json!([respuesta(&dos_subtareas())])).code(0);
    let ruta = d.path().join("tareas/borradores/T1a.md");
    let antes = std::fs::read_to_string(&ruta).unwrap();
    let otra = format!("{}\n<!-- otra versión -->\n", dos_subtareas());
    desglosar(d.path(), serde_json::json!([respuesta(&otra)]))
        .code(2)
        .stderr(predicate::str::contains("ya existe"));
    assert_eq!(std::fs::read_to_string(&ruta).unwrap(), antes);
}

#[test]
fn desglosar_respuesta_mala_no_escribe() {
    let d = proyecto_desglosar();
    let mala = respuesta("no sé partirla, lo siento");
    desglosar(
        d.path(),
        serde_json::json!([mala.clone(), mala.clone(), mala]),
    )
    .code(2);
    assert!(!d.path().join("tareas/borradores").exists());
}

#[test]
fn desglosar_tarea_apta_no_llama_al_modelo() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("tareas")).unwrap();
    std::fs::write(d.path().join("a.rs"), "pub fn a() {}\n").unwrap();
    std::fs::write(d.path().join("tareas/T1.md"), valida("T1", "")).unwrap();
    desglosar(d.path(), serde_json::json!([]))
        .code(0)
        .stdout(predicate::str::contains("ya es apta"));
}

#[test]
fn reanudar_parar_crea_stop() {
    let d = tempfile::tempdir().unwrap();
    flow(d.path(), "parar", &[])
        .code(0)
        .stdout(predicate::str::contains("parada pedida"));
    assert!(d.path().join(".pcode/STOP").exists());
}

/// Proyecto con una sola tarea `a` en `tareas/` y sin `.pcode/flow.db`.
fn informe_proyecto() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("tareas")).unwrap();
    std::fs::write(
        d.path().join("tareas/a.md"),
        "<!-- acepta: true -->\n<!-- modo: aislado -->\n# a\n",
    )
    .unwrap();
    d
}

/// Lanza `pcode flow informe` (más `args`) en `d`, con una configuración que no existe en el equipo.
fn informe(d: &Path, args: &[&str]) -> assert_cmd::assert::Assert {
    Command::cargo_bin("pcode")
        .unwrap()
        .current_dir(d)
        .env("NO_COLOR", "1")
        .env("PCODE_CONFIG", d.join("pcode.toml"))
        .args(["flow", "informe"])
        .args(args)
        .assert()
}

#[test]
fn informe_sin_flujo_lista_pendientes() {
    let d = informe_proyecto();
    informe(d.path(), &[])
        .code(0)
        .stdout(predicate::str::contains("# Informe del flujo"))
        .stdout(predicate::str::contains("- Integradas: 0 de 1"))
        .stdout(predicate::str::contains(
            "| a | pendiente | 0 | — | — | 0 |",
        ));
    assert!(!d.path().join(".pcode/flow.db").exists());
}

#[test]
fn informe_a_un_archivo() {
    let d = informe_proyecto();
    let salida = informe(d.path(), &[]).code(0).get_output().stdout.clone();
    informe(d.path(), &["--salida", "out/i.md"])
        .code(0)
        .stdout("informe: out/i.md\n");
    let escrito = std::fs::read(d.path().join("out/i.md")).unwrap();
    assert_eq!(escrito, salida);
}
