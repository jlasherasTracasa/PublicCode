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

#[test]
fn comprobar_salta_las_hechas() {
    let d = proyecto();
    std::fs::create_dir(d.path().join("informes")).unwrap();
    std::fs::write(d.path().join("informes/mala.md"), "# mala\n").unwrap();
    comprobar(d.path(), &[])
        .code(0)
        .stdout(predicate::str::contains("0 tareas comprobadas"));
}
