//! Restricciones Landlock para limitar las escrituras del proceso.

use std::path::PathBuf;

/// Qué puede escribir el proceso restringido.
#[derive(Debug, Clone, Default)]
pub struct LandlockRules {
    /// Directorios y archivos en los que se permite escribir.
    pub writable: Vec<PathBuf>,
}

/// Versión de la ABI de Landlock del kernel (0 = no disponible).
#[cfg(target_os = "linux")]
pub fn landlock_abi() -> i32 {
    // SAFETY: la llamada usa argumentos nulos y tamaños cero válidos para consultar la versión.
    let version = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<libc::c_void>(),
            0usize,
            1u32,
        )
    };
    if version < 0 { 0 } else { version as i32 }
}

/// Versión de la ABI de Landlock del kernel (0 = no disponible).
#[cfg(not(target_os = "linux"))]
pub fn landlock_abi() -> i32 {
    0
}

/// Restringe ESTE hilo y sus hijos: lectura en todo `/`, escritura solo en `rules.writable`.
/// `Ok(false)` si el kernel no tiene Landlock.
#[cfg(target_os = "linux")]
pub fn restrict_self(rules: &LandlockRules) -> Result<bool, crate::SandboxError> {
    use landlock::{
        ABI, Access, AccessFs, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus,
        path_beneath_rules,
    };

    if landlock_abi() == 0 {
        tracing::warn!("Landlock no está disponible en este kernel");
        return Ok(false);
    }

    let invalid =
        |e: landlock::RulesetError| crate::SandboxError::Invalid(format!("landlock: {e}"));
    let abi = ABI::V1;
    let existing: Vec<&std::path::Path> = rules
        .writable
        .iter()
        .map(PathBuf::as_path)
        .filter(|path| path.exists())
        .collect();
    let status = Ruleset::default()
        .handle_access(AccessFs::from_all(abi))
        .map_err(invalid)?
        .create()
        .map_err(invalid)?
        .add_rules(path_beneath_rules(&["/"], AccessFs::from_read(abi)))
        .map_err(invalid)?
        .add_rules(path_beneath_rules(existing, AccessFs::from_all(abi)))
        .map_err(invalid)?
        .restrict_self()
        .map_err(invalid)?;
    Ok(status.ruleset != RulesetStatus::NotEnforced)
}

/// Restringe ESTE hilo y sus hijos: lectura en todo `/`, escritura solo en `rules.writable`.
/// `Ok(false)` si el kernel no tiene Landlock.
#[cfg(not(target_os = "linux"))]
pub fn restrict_self(_rules: &LandlockRules) -> Result<bool, crate::SandboxError> {
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::child_test::{child_role, run_child};

    #[test]
    fn landlock_abi_no_es_negativo() {
        assert!(landlock_abi() >= 0);
    }

    #[test]
    fn restrict_permite_escribir_en_writable() {
        if landlock_abi() == 0 {
            return;
        }
        if let Some(role) = child_role() {
            let (writable, output) = role.split_once('|').unwrap();
            restrict_self(&LandlockRules {
                writable: vec![writable.into()],
            })
            .unwrap();
            let ok = std::fs::write(output, "ok").is_ok();
            std::process::exit(if ok { 0 } else { 1 });
        }
        let writable = tempfile::tempdir().unwrap();
        let output = writable.path().join("ok.txt");
        let role = format!("{}|{}", writable.path().display(), output.display());
        assert_eq!(
            run_child(
                "restrict::tests::restrict_permite_escribir_en_writable",
                &role
            ),
            0
        );
    }

    #[test]
    fn restrict_deniega_fuera() {
        if landlock_abi() == 0 {
            return;
        }
        if let Some(role) = child_role() {
            let (writable, outside) = role.split_once('|').unwrap();
            restrict_self(&LandlockRules {
                writable: vec![writable.into()],
            })
            .unwrap();
            let denied = std::fs::write(format!("{outside}/b.txt"), "x").is_err();
            std::process::exit(if denied { 0 } else { 1 });
        }
        let writable = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let role = format!("{}|{}", writable.path().display(), outside.path().display());
        assert_eq!(
            run_child("restrict::tests::restrict_deniega_fuera", &role),
            0
        );
    }

    #[test]
    fn restrict_permite_leer_fuera() {
        if landlock_abi() == 0 {
            return;
        }
        if let Some(role) = child_role() {
            let (writable, outside_file) = role.split_once('|').unwrap();
            restrict_self(&LandlockRules {
                writable: vec![writable.into()],
            })
            .unwrap();
            let readable = std::fs::read_to_string(outside_file).ok().as_deref() == Some("ok");
            std::process::exit(if readable { 0 } else { 1 });
        }
        let writable = tempfile::tempdir().unwrap();
        let outside = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(outside.path(), "ok").unwrap();
        let role = format!("{}|{}", writable.path().display(), outside.path().display());
        assert_eq!(
            run_child("restrict::tests::restrict_permite_leer_fuera", &role),
            0
        );
    }
}
