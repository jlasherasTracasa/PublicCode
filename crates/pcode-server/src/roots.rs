//! Lista de carpetas abiertas en Studio: la principal y las extra, cada una con nombre.
use std::path::{Path, PathBuf};

/// Nombre de la raíz cuando la ruta no tiene último componente.
const NOMBRE_POR_DEFECTO: &str = "proyecto";

/// Número máximo de sufijos (`nombre-2` … `nombre-99`) antes de rendirse.
const MAX_SUFIJO: u32 = 99;

/// Una carpeta abierta en Studio.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Root {
    /// Nombre visible y clave de la raíz.
    pub name: String,
    /// Ruta de la carpeta.
    pub path: PathBuf,
}

/// Carpetas abiertas: la principal y las extra.
#[derive(Debug, Clone)]
pub struct Roots {
    items: Vec<Root>,
}

/// Nombre de una ruta: su último componente, o `proyecto` si no tiene.
fn nombre_de(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_owned)
        .unwrap_or_else(|| NOMBRE_POR_DEFECTO.to_owned())
}

/// Ruta canonizada si se puede; si no, la ruta tal cual.
fn canonica_o_igual(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

impl Roots {
    /// Solo la raíz principal, con la ruta tal cual llega.
    pub fn new(primary: PathBuf) -> Roots {
        let name = nombre_de(&primary);
        Roots {
            items: vec![Root {
                name,
                path: primary,
            }],
        }
    }

    /// Añade una carpeta y devuelve su nombre. Si ya está abierta, devuelve su nombre sin duplicarla.
    pub fn add(&mut self, path: &Path) -> Result<String, String> {
        let canonica = path
            .canonicalize()
            .ok()
            .filter(|p| p.is_dir())
            .ok_or_else(|| format!("no es una carpeta: {}", path.display()))?;

        // Misma carpeta que una raíz ya abierta (comparando también la principal canonizada).
        if let Some(existente) = self
            .items
            .iter()
            .find(|r| canonica_o_igual(&r.path) == canonica)
        {
            return Ok(existente.name.clone());
        }

        let base = nombre_de(&canonica);
        let nombre = self.nombre_libre(&base)?;
        self.items.push(Root {
            name: nombre.clone(),
            path: canonica,
        });
        Ok(nombre)
    }

    /// Ruta de la raíz `name` (vacío = principal).
    pub fn resolve(&self, name: &str) -> Result<PathBuf, String> {
        if name.is_empty() {
            return Ok(self.items[0].path.clone());
        }
        self.items
            .iter()
            .find(|r| r.name == name)
            .map(|r| r.path.clone())
            .ok_or_else(|| format!("raíz desconocida: {name}"))
    }

    /// Todas las raíces, la principal primero.
    pub fn list(&self) -> &[Root] {
        &self.items
    }

    /// Primer nombre libre a partir de `base`: `base`, `base-2`… hasta `base-99`.
    fn nombre_libre(&self, base: &str) -> Result<String, String> {
        let libre = |n: &str| !self.items.iter().any(|r| r.name == n);
        if libre(base) {
            return Ok(base.to_owned());
        }
        (2..=MAX_SUFIJO)
            .map(|i| format!("{base}-{i}"))
            .find(|n| libre(n))
            .ok_or_else(|| format!("demasiadas carpetas llamadas {base}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_principal_es_la_primera() {
        let dir = tempfile::tempdir().unwrap();
        let principal = dir.path().join("app");
        let r = Roots::new(principal.clone());
        let lista = r.list();
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].name, "app");
        assert_eq!(lista[0].path, principal);
    }

    #[test]
    fn añadir_devuelve_el_nombre() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path().join("lib");
        std::fs::create_dir(&lib).unwrap();
        let mut r = Roots::new(dir.path().join("app"));
        assert_eq!(r.add(&lib).unwrap(), "lib");
        assert_eq!(r.list().len(), 2);
    }

    #[test]
    fn nombres_repetidos_llevan_sufijo() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a").join("app");
        let b = dir.path().join("b").join("app");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let mut r = Roots::new(a);
        assert_eq!(r.add(&b).unwrap(), "app-2");
        assert_eq!(r.list()[1].name, "app-2");
    }

    #[test]
    fn misma_carpeta_no_se_duplica() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path().join("lib");
        std::fs::create_dir(&lib).unwrap();
        let mut r = Roots::new(dir.path().join("app"));
        let primero = r.add(&lib).unwrap();
        let segundo = r.add(&lib).unwrap();
        assert_eq!(primero, segundo);
        assert_eq!(r.list().len(), 2);
    }

    #[test]
    fn lo_que_no_es_carpeta_se_rechaza() {
        let dir = tempfile::tempdir().unwrap();
        let mut r = Roots::new(dir.path().join("app"));
        let no_existe = dir.path().join("no-existe");
        let err = r.add(&no_existe).unwrap_err();
        assert!(err.starts_with("no es una carpeta"), "{err}");
        let archivo = dir.path().join("fichero.txt");
        std::fs::write(&archivo, "x").unwrap();
        let err = r.add(&archivo).unwrap_err();
        assert!(err.starts_with("no es una carpeta"), "{err}");
        assert_eq!(r.list().len(), 1);
    }

    #[test]
    fn resolver_vacio_es_la_principal() {
        let dir = tempfile::tempdir().unwrap();
        let principal = dir.path().join("app");
        let r = Roots::new(principal.clone());
        assert_eq!(r.resolve("").unwrap(), principal);
        let err = r.resolve("otra").unwrap_err();
        assert_eq!(err, "raíz desconocida: otra");
    }
}
