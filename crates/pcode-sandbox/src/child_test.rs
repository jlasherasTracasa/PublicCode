//! Ayudas para pruebas que deben ejecutarse en un proceso hijo separado.

/// Rol asignado al proceso hijo, si existe.
pub(crate) fn child_role() -> Option<String> {
    std::env::var("PCODE_HIJO").ok()
}

/// Relanza el binario actual de tests con un único test y devuelve su código de salida.
pub(crate) fn run_child(test: &str, role: &str) -> i32 {
    let status = std::process::Command::new(std::env::current_exe().expect("ruta del test actual"))
        .args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env("PCODE_HIJO", role)
        .status()
        .expect("lanzar el test hijo");
    status.code().unwrap_or(-1)
}
