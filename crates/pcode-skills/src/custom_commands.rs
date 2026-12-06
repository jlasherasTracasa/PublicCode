//! Órdenes propias: `.pcode/ordenes/<nombre>.md` → `/nombre`.
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Una orden propia.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomCommand {
    /// Nombre de la orden (el del archivo sin `.md`); se invoca como `/nombre`.
    pub name: String,
    /// Descripción del frontmatter o, si falta, la primera línea de la plantilla.
    pub description: String,
    /// Modelo que fija el frontmatter (`modelo:`), si lo hay.
    pub model: Option<String>,
    /// Si la orden se ejecuta en modo plan (`plan: true`).
    pub plan: bool,
    /// Texto que se envía al agente; `$ARGUMENTOS` se sustituye por los argumentos.
    pub template: String,
}

/// Frontmatter `clave: valor` y cuerpo de un Markdown.
pub fn split_frontmatter(text: &str) -> (BTreeMap<String, String>, String) {
    // En Windows git puede entregar los archivos con CRLF.
    let text = text.replace("\r\n", "\n");
    let Some(rest) = text.strip_prefix("---\n") else {
        return (BTreeMap::new(), text);
    };
    let Some(end) = rest.find("\n---") else {
        return (BTreeMap::new(), text);
    };
    let fm = &rest[..end];
    let body = rest[end + 4..].trim_start_matches('\n').to_string();
    let mut map = BTreeMap::new();
    for line in fm.lines() {
        if let Some((k, v)) = line.split_once(':') {
            let k = k.trim();
            if k.is_empty() {
                continue;
            }
            let v = v.trim().trim_matches(['"', '\'']).to_string();
            map.insert(k.to_string(), v);
        }
    }
    (map, body)
}

/// Lee una orden a partir de su nombre y su texto.
pub fn parse_command(name: &str, text: &str) -> Result<CustomCommand, String> {
    let (fm, body) = split_frontmatter(text);
    let template = body.trim_end().to_string();
    if template.trim().is_empty() {
        return Err(format!("la orden {name} está vacía"));
    }
    let description = match fm.get("descripcion").filter(|v| !v.is_empty()) {
        Some(d) => d.clone(),
        None => template
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or_default()
            .chars()
            .take(80)
            .collect(),
    };
    let model = fm.get("modelo").filter(|v| !v.is_empty()).cloned();
    let plan = fm.get("plan").is_some_and(|v| v == "true");
    Ok(CustomCommand {
        name: name.to_string(),
        description,
        model,
        plan,
        template,
    })
}

impl CustomCommand {
    /// El mensaje para el agente con estos argumentos.
    pub fn expand(&self, args: &str) -> String {
        let args = args.trim();
        if self.template.contains("$ARGUMENTOS") {
            self.template.replace("$ARGUMENTOS", args)
        } else if args.is_empty() {
            self.template.clone()
        } else {
            format!("{}\n\n{}", self.template, args)
        }
    }
}

/// Nombre válido de orden: minúsculas, cifras y guiones.
fn nombre_valido(nombre: &str) -> bool {
    !nombre.is_empty()
        && nombre
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Órdenes de varias carpetas; las posteriores mandan.
pub fn load_commands(dirs: &[PathBuf]) -> Vec<CustomCommand> {
    let mut por_nombre: BTreeMap<String, CustomCommand> = BTreeMap::new();
    for dir in dirs {
        let Ok(entradas) = std::fs::read_dir(dir) else {
            continue;
        };
        for entrada in entradas.flatten() {
            let path = entrada.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let Some(nombre) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if !nombre_valido(nombre) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Ok(orden) = parse_command(nombre, &text) {
                por_nombre.insert(nombre.to_string(), orden);
            }
        }
    }
    por_nombre.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_commands_plantilla_con_argumentos() {
        let orden = parse_command("revisar", "Revisa $ARGUMENTOS").unwrap();
        assert_eq!(orden.expand(" src/a.rs "), "Revisa src/a.rs");
    }

    #[test]
    fn custom_commands_sin_marcador_anade_al_final() {
        let orden = parse_command("explica", "Explica").unwrap();
        assert_eq!(orden.expand("x"), "Explica\n\nx");
    }

    #[test]
    fn custom_commands_frontmatter_activa_modo_plan() {
        let texto = "---\nplan: true\nmodelo: m1\n---\nHaz algo";
        let orden = parse_command("plan", texto).unwrap();
        assert!(orden.plan);
        assert_eq!(orden.model.as_deref(), Some("m1"));
        assert_eq!(orden.template, "Haz algo");
    }

    #[test]
    fn custom_commands_descripcion_por_defecto() {
        let orden = parse_command("x", "Haz X\nmás").unwrap();
        assert_eq!(orden.description, "Haz X");
    }

    #[test]
    fn custom_commands_proyecto_manda_sobre_global() {
        let global = tempfile::tempdir().unwrap();
        let proyecto = tempfile::tempdir().unwrap();
        std::fs::write(global.path().join("a.md"), "Global").unwrap();
        std::fs::write(proyecto.path().join("a.md"), "Proyecto").unwrap();
        std::fs::write(proyecto.path().join("B.md"), "Mayúscula").unwrap();
        std::fs::write(proyecto.path().join("c.txt"), "Texto").unwrap();
        let dirs = vec![
            global.path().to_path_buf(),
            proyecto.path().to_path_buf(),
            global.path().join("no-existe"),
        ];
        let ordenes = load_commands(&dirs);
        assert_eq!(ordenes.len(), 1);
        assert_eq!(ordenes[0].name, "a");
        assert_eq!(ordenes[0].template, "Proyecto");
    }
}
