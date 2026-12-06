//! Lectura de las secciones de una tarea escrita en Markdown (ficha, `Toca`, `Contexto`, `Firmas`, `Tests`…).
//!
//! Se recorre el texto línea a línea, sin expresiones regulares.

/// Secciones de una tarea escrita en Markdown (lo que necesita el lint y el control de `toca`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Brief {
    /// Ejecutor de la ficha (`**Ejecutor**`); vacío si no hay ficha.
    pub executor: String,
    /// Talla de la ficha (`**Talla**`), si la hay.
    pub size: Option<String>,
    /// Hito de la ficha (`**Hito**`), si lo hay.
    pub milestone: Option<String>,
    /// Motivo de que la tarea sea del coordinador (`> **Por qué es del coordinador:**`).
    pub coordinator_reason: Option<String>,
    /// `true` si la tarea tiene una sección `Subtareas` (es de cierre).
    pub closing: bool,
    /// Rutas de la sección `Toca` que puede crear o modificar la tarea.
    pub touches: Vec<String>,
    /// Rutas de configuración marcadas con `(configuración)` en `Toca`.
    pub extra: Vec<String>,
    /// Líneas de la sección `Contexto`, sin el guion y sin `(nada)`.
    pub context: Vec<String>,
    /// Texto de la sección `Objetivo`.
    pub objective: String,
    /// Código de la sección `Firmas`, sin las vallas.
    pub signatures: String,
    /// `true` si alguna línea empieza por `Sin firmas:`.
    pub no_signatures: bool,
    /// Texto de la sección `Ejemplo`, sin las vallas.
    pub example: String,
    /// Texto de la sección `Notas`.
    pub notes: String,
    /// Tests de la sección `Tests`, sin el guion y sin comillas invertidas.
    pub tests: Vec<String>,
}

/// Sección reconocida por el título de un `## `.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Sec {
    Toca,
    Contexto,
    Objetivo,
    Firmas,
    Ejemplo,
    Tests,
    Notas,
    Subtareas,
}

/// Clave de sección (minúsculas al inicio del título) y su variante.
const SECCIONES: [(&str, Sec); 8] = [
    ("toca", Sec::Toca),
    ("contexto", Sec::Contexto),
    ("objetivo", Sec::Objetivo),
    ("firmas", Sec::Firmas),
    ("ejemplo", Sec::Ejemplo),
    ("tests", Sec::Tests),
    ("notas", Sec::Notas),
    ("subtareas", Sec::Subtareas),
];

/// Lee las secciones del cuerpo de una tarea (`TaskDef::body`).
pub fn parse_brief(body: &str) -> Brief {
    let mut brief = Brief::default();
    let mut actual: Option<Sec> = None;
    let mut lineas: Vec<&str> = Vec::new();
    let mut ficha_leida = false;
    let mut valla = Fence::default();
    for linea in body.lines() {
        // Dentro de un bloque de código (p. ej. un ejemplo que es otra tarea) nada es sección ni ficha.
        if valla.inside_after(linea) {
            lineas.push(linea);
            continue;
        }
        if let Some(titulo) = linea.strip_prefix("## ") {
            volcar(actual, &lineas, &mut brief);
            lineas.clear();
            actual = seccion(titulo);
            continue;
        }
        if !ficha_leida && linea.starts_with("**Fase**") {
            leer_ficha(linea, &mut brief);
            ficha_leida = true;
        }
        if let Some(resto) = linea.strip_prefix("> **Por qué es del coordinador:**")
            && brief.coordinator_reason.is_none()
        {
            brief.coordinator_reason = Some(resto.trim().to_string());
        }
        if linea.starts_with("Sin firmas:") {
            brief.no_signatures = true;
        }
        lineas.push(linea);
    }
    volcar(actual, &lineas, &mut brief);
    brief
}

/// Sigue los bloques de código Markdown (vallas de 3 o más acentos graves) al recorrer un texto línea a línea.
#[derive(Debug, Clone, Copy, Default)]
pub struct Fence {
    /// Longitud de la valla abierta; 0 si no hay bloque abierto.
    open: usize,
}

impl Fence {
    /// Procesa `line` y dice si pertenece a un bloque de código (las líneas de valla cuentan como dentro).
    pub fn inside_after(&mut self, line: &str) -> bool {
        let t = line.trim_start();
        let n = t.chars().take_while(|&c| c == '`').count();
        if self.open == 0 {
            if n >= 3 {
                self.open = n;
                return true;
            }
            return false;
        }
        if n >= self.open && t[n..].trim().is_empty() {
            self.open = 0;
        }
        true
    }
}

/// Líneas de `body` que están fuera de los bloques de código.
pub fn lines_outside_code(body: &str) -> Vec<&str> {
    let mut valla = Fence::default();
    body.lines().filter(|l| !valla.inside_after(l)).collect()
}

/// Devuelve la sección que corresponde a un título `## …`, si es una de las conocidas.
fn seccion(titulo: &str) -> Option<Sec> {
    let minusculas = titulo.to_lowercase();
    SECCIONES
        .iter()
        .find(|(clave, _)| minusculas.starts_with(clave))
        .map(|(_, sec)| *sec)
}

/// Rellena la ficha a partir de la línea `**Fase** F1 · **Ejecutor** haiku · …`.
fn leer_ficha(linea: &str, brief: &mut Brief) {
    for trozo in linea.split(" · ") {
        let Some(resto) = trozo.trim().strip_prefix("**") else {
            continue;
        };
        let Some((clave, valor)) = resto.split_once("**") else {
            continue;
        };
        let valor = valor.trim();
        match clave {
            "Ejecutor" => brief.executor = valor.to_string(),
            "Talla" => brief.size = si_no_vacio(valor),
            "Hito" => brief.milestone = si_no_vacio(valor),
            _ => {}
        }
    }
}

/// `Some(texto)` si no está vacío.
fn si_no_vacio(texto: &str) -> Option<String> {
    (!texto.is_empty()).then(|| texto.to_string())
}

/// Ruta entre el primer par de comillas invertidas de una línea.
fn ruta_entre_comillas(texto: &str) -> Option<&str> {
    let (_, despues) = texto.split_once('`')?;
    let (ruta, _) = despues.split_once('`')?;
    Some(ruta)
}

/// Aplica una sección ya completa a `brief`.
fn volcar(actual: Option<Sec>, lineas: &[&str], brief: &mut Brief) {
    let Some(sec) = actual else {
        return;
    };
    match sec {
        Sec::Toca => {
            for linea in lineas {
                let Some(resto) = linea.strip_prefix("- ") else {
                    continue;
                };
                let Some(ruta) = ruta_entre_comillas(resto) else {
                    continue;
                };
                if resto.contains("(configuración)") {
                    brief.extra.push(ruta.to_string());
                } else if ruta.starts_with("informes/") {
                    // El informe de la propia tarea no cuenta como archivo de trabajo.
                } else {
                    brief.touches.push(ruta.to_string());
                }
            }
        }
        Sec::Contexto => {
            for linea in lineas {
                let Some(resto) = linea.strip_prefix("- ") else {
                    continue;
                };
                let texto = resto.trim();
                if texto != "(nada)" {
                    brief.context.push(texto.to_string());
                }
            }
        }
        Sec::Objetivo => brief.objective = unir(lineas).trim().to_string(),
        Sec::Notas => brief.notes = unir(lineas).trim().to_string(),
        Sec::Firmas => brief.signatures = unir_sin_vallas(lineas),
        Sec::Ejemplo => brief.example = unir_sin_vallas(lineas),
        Sec::Tests => {
            for linea in lineas {
                let Some(resto) = linea.strip_prefix("- ") else {
                    continue;
                };
                brief.tests.push(resto.replace('`', "").trim().to_string());
            }
        }
        Sec::Subtareas => brief.closing = true,
    }
}

/// Une las líneas con saltos de línea.
fn unir(lineas: &[&str]) -> String {
    lineas.join("\n")
}

/// Une las líneas que no son vallas (no empiezan por tres comillas invertidas).
fn unir_sin_vallas(lineas: &[&str]) -> String {
    lineas
        .iter()
        .filter(|l| !l.starts_with("```"))
        .copied()
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EJEMPLO: &str = "# T1 — Saludo
**Fase** F1 · **Ejecutor** haiku · **Talla** S · **Depende de** —
## Toca (los únicos archivos)
- `src/a.rs`
- `Cargo.toml` (configuración)
- `informes/T1.md`
## Tests (con estos nombres)
- `saluda`: entra «Ana» y sale «hola Ana»
";

    #[test]
    fn lee_la_ficha() {
        let b = parse_brief(EJEMPLO);
        assert_eq!(b.executor, "haiku");
        assert_eq!(b.size.as_deref(), Some("S"));
        assert_eq!(b.milestone, None);
    }

    #[test]
    fn toca_separa_configuracion_e_informe() {
        let b = parse_brief(EJEMPLO);
        assert_eq!(b.touches, ["src/a.rs"]);
        assert_eq!(b.extra, ["Cargo.toml"]);
    }

    #[test]
    fn firmas_sin_las_vallas() {
        let b = parse_brief("## Firmas (cópialas tal cual)\n```rust\npub fn f() -> u8;\n```\n");
        assert_eq!(b.signatures, "pub fn f() -> u8;");
    }

    #[test]
    fn tests_sin_comillas_invertidas() {
        let b = parse_brief(EJEMPLO);
        assert_eq!(
            b.tests,
            ["saluda: entra «Ana» y sale «hola Ana»".to_string()]
        );
    }

    #[test]
    fn subtareas_marca_cierre() {
        let b = parse_brief("## Subtareas\n- F1.1\n");
        assert!(b.closing);
    }

    #[test]
    fn cuerpo_vacio() {
        assert_eq!(parse_brief(""), Brief::default());
    }

    #[test]
    fn lee_una_tarea_real_del_repo() {
        let ruta =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tareas/F3.10-cli-flow.md");
        let texto = std::fs::read_to_string(ruta).unwrap();
        let b = parse_brief(&texto);
        assert_eq!(b.touches.len(), 4);
    }
}
