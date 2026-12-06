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
