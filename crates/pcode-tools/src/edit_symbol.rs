//! Tool `editar_simbolo` (reemplaza un símbolo entero por su nombre).
use crate::outline::language_of;
use crate::registry::*;
use crate::symbols::{find_symbol, symbol_ranges};
use pcode_models::ToolSpec;
use serde_json::{Value, json};

/// Sustituye el símbolo `symbol` de `text` por `new_source`; devuelve el texto nuevo y un resumen.
pub fn replace_symbol(
    text: &str,
    lang: &str,
    symbol: &str,
    line: Option<u32>,
    new_source: &str,
) -> Result<(String, String), String> {
    if lang.is_empty() || lang == "markdown" {
        return Err("lenguaje sin símbolos: usa `editar`".into());
    }
    let ranges = symbol_ranges(text, lang);
    let r = find_symbol(&ranges, symbol, line)?;
    let lines: Vec<&str> = text.lines().collect();
    let (ini, fin) = (r.start_line as usize, r.end_line as usize);
    if lang != "python" {
        let bloque = &lines[(ini - 1)..fin.min(lines.len())];
        let abre: usize = bloque.iter().map(|l| l.matches('{').count()).sum();
        let cierra: usize = bloque.iter().map(|l| l.matches('}').count()).sum();
        if abre != cierra {
            return Err(format!(
                "no se pudo delimitar «{symbol}» con seguridad; usa `editar`"
            ));
        }
    }
    let nuevo_src = new_source.trim_end_matches('\n');
    let nuevas: Vec<&str> = if nuevo_src.is_empty() {
        vec![]
    } else {
        nuevo_src.split('\n').collect()
    };
    let mut out: Vec<&str> = lines[..ini - 1].to_vec();
    out.extend(nuevas.iter().copied());
    out.extend(lines[fin.min(lines.len())..].iter().copied());
    let mut texto = out.join("\n");
    if text.ends_with('\n') {
        texto.push('\n');
    }
    let resumen = format!(
        "{} (líneas {}-{} → {} líneas)",
        r.qualified,
        r.start_line,
        r.end_line,
        nuevas.len()
    );
    Ok((texto, resumen))
}

/// Tool `editar_simbolo`.
pub struct EditSymbol;

#[async_trait::async_trait]
impl Tool for EditSymbol {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "editar_simbolo".into(),
            description: "Reemplaza entero un símbolo (función, método, struct, clase…) por `new_source`. `symbol` es su nombre o `Tipo::metodo`; `line` (opcional) desambigua. Más seguro que `editar` para cambiar una función completa: no hace falta copiar el texto antiguo.".into(),
            parameters: json!({"type":"object","properties":{"path":{"type":"string"},"symbol":{"type":"string"},"new_source":{"type":"string"},"line":{"type":"integer"}},"required":["path","symbol","new_source"]}),
        }
    }
    fn effects(&self) -> &'static [Effect] {
        &[Effect::Write]
    }
    async fn call(&self, args: Value, ctx: &ToolContext) -> ToolOutput {
        let g = |k: &str| args.get(k).and_then(Value::as_str);
        let (Some(p), Some(symbol), Some(new_source)) = (g("path"), g("symbol"), g("new_source"))
        else {
            return ToolOutput::error("faltan `path`, `symbol` o `new_source`");
        };
        let path = match resolve_in_root(&ctx.root, p) {
            Ok(x) => x,
            Err(e) => return ToolOutput::error(e),
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => return ToolOutput::error(format!("no se pudo leer {p}: {e}")),
        };
        let line = args
            .get("line")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok());
        match replace_symbol(&text, language_of(p), symbol, line, new_source) {
            Err(e) => ToolOutput::error(e),
            Ok((nuevo, resumen)) => match std::fs::write(&path, nuevo) {
                Ok(()) => ToolOutput::ok(format!("editado {p}: {resumen}")),
                Err(e) => ToolOutput::error(format!("no se pudo escribir {p}: {e}")),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EJEMPLO: &str =
        "/// Suma.\npub fn suma(a: u32, b: u32) -> u32 {\n    a + b\n}\n\npub fn resta() {}\n";

    fn ctx(d: &tempfile::TempDir) -> ToolContext {
        ToolContext {
            root: d.path().to_path_buf(),
            timeout: std::time::Duration::from_secs(5),
        }
    }

    #[test]
    fn editar_simbolo_reemplaza() {
        let (texto, resumen) = replace_symbol(
            EJEMPLO,
            "rust",
            "suma",
            None,
            "pub fn suma(a: u32, b: u32) -> u32 {\n    a.wrapping_add(b)\n}\n",
        )
        .unwrap();
        assert_eq!(
            texto,
            "/// Suma.\npub fn suma(a: u32, b: u32) -> u32 {\n    a.wrapping_add(b)\n}\n\npub fn resta() {}\n"
        );
        assert_eq!(resumen, "suma (líneas 2-4 → 3 líneas)");
    }

    #[test]
    fn editar_simbolo_metodo_cualificado() {
        let src = "struct Caja;\nimpl Caja {\n    fn nuevo() -> u8 { 1 }\n}\nimpl Otra {\n    fn nuevo() -> u8 { 2 }\n}\n";
        let (texto, resumen) = replace_symbol(
            src,
            "rust",
            "Caja::nuevo",
            None,
            "    fn nuevo() -> u8 { 9 }",
        )
        .unwrap();
        assert_eq!(
            texto,
            "struct Caja;\nimpl Caja {\n    fn nuevo() -> u8 { 9 }\n}\nimpl Otra {\n    fn nuevo() -> u8 { 2 }\n}\n"
        );
        assert!(resumen.starts_with("Caja::nuevo"), "{resumen}");
    }

    #[tokio::test]
    async fn editar_simbolo_ambiguo_lista_candidatos() {
        let d = tempfile::tempdir().unwrap();
        let original = "impl A {\n    fn nuevo() {}\n}\nimpl B {\n    fn nuevo() {}\n}\n";
        std::fs::write(d.path().join("a.rs"), original).unwrap();
        let o = EditSymbol
            .call(
                json!({"path":"a.rs","symbol":"nuevo","new_source":"fn x() {}"}),
                &ctx(&d),
            )
            .await;
        assert!(o.is_error);
        assert!(o.content.contains("A::nuevo"), "{}", o.content);
        assert!(o.content.contains("B::nuevo"), "{}", o.content);
        assert_eq!(
            std::fs::read_to_string(d.path().join("a.rs")).unwrap(),
            original
        );
    }

    #[test]
    fn editar_simbolo_llaves_descuadradas_no_edita() {
        let js = "function a() {\n  if (x) {\n    return 1;\n  const t = `\n}\n`;\n}\n";
        let err = replace_symbol(js, "js", "a", None, "function a() {}\n").unwrap_err();
        assert!(err.contains("no se pudo delimitar"), "{err}");
    }

    #[test]
    fn editar_simbolo_python() {
        let py =
            "class A:\n    def f(self):\n        return 1\n\n    def g(self):\n        return 2\n";
        let (texto, _) = replace_symbol(
            py,
            "python",
            "A::f",
            None,
            "    def f(self):\n        return 3\n",
        )
        .unwrap();
        assert_eq!(
            texto,
            "class A:\n    def f(self):\n        return 3\n\n    def g(self):\n        return 2\n"
        );
    }

    #[tokio::test]
    async fn tool_editar_simbolo_escribe_el_archivo() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.rs"), EJEMPLO).unwrap();
        let o = EditSymbol
            .call(
                json!({"path":"a.rs","symbol":"suma","new_source":"pub fn suma() {\n}\n"}),
                &ctx(&d),
            )
            .await;
        assert!(!o.is_error, "{}", o.content);
        assert!(
            o.content.starts_with("editado a.rs: suma (líneas 2-4"),
            "{}",
            o.content
        );
        let nuevo = std::fs::read_to_string(d.path().join("a.rs")).unwrap();
        assert!(nuevo.contains("pub fn suma() {\n}\n"), "{nuevo}");
        assert!(nuevo.ends_with("pub fn resta() {}\n"), "{nuevo}");

        let fuera = EditSymbol
            .call(
                json!({"path":"../x","symbol":"suma","new_source":"x"}),
                &ctx(&d),
            )
            .await;
        assert!(fuera.is_error);
    }

    #[test]
    fn tool_registrada_en_las_nativas() {
        assert!(crate::native_registry().get("editar_simbolo").is_some());
    }
}
