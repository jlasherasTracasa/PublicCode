//! Rango de líneas y nombre cualificado de cada símbolo, sobre [`outline`]. Sin servidor de
//! lenguaje ni tree-sitter: las líneas de cabecera y la sangría deciden dónde acaba cada símbolo.
use crate::outline::{Symbol, outline};

/// Un símbolo con su rango de líneas (desde 1, ambos extremos incluidos).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolRange {
    /// Nombre tal como sale del esquema.
    pub name: String,
    /// `Tipo::metodo`, `modulo::funcion` o el nombre si es de primer nivel.
    pub qualified: String,
    /// Tipo del símbolo (`fn`, `method`, `impl`…).
    pub kind: String,
    /// Línea de la cabecera.
    pub start_line: u32,
    /// Última línea del símbolo.
    pub end_line: u32,
}

/// Símbolos de `text` con su rango, en orden de aparición.
pub fn symbol_ranges(text: &str, lang: &str) -> Vec<SymbolRange> {
    if lang.is_empty() || lang == "markdown" {
        return vec![];
    }
    let lines: Vec<&str> = text.lines().collect();
    let syms = outline(text, lang);
    let mut out = Vec::with_capacity(syms.len());
    for (i, s) in syms.iter().enumerate() {
        let qualified = if s.depth == 0 {
            s.name.clone()
        } else {
            match syms[..i].iter().rev().find(|p| p.depth + 1 == s.depth) {
                Some(p) => format!("{}::{}", owner_name(p), s.name),
                None => s.name.clone(),
            }
        };
        out.push(SymbolRange {
            name: s.name.clone(),
            qualified,
            kind: s.kind.clone(),
            start_line: s.line,
            end_line: end_line(&lines, s.line),
        });
    }
    out
}

/// El símbolo que se llama `query` (cualificado o no); error con candidatos si no existe o es ambiguo.
pub fn find_symbol<'a>(
    ranges: &'a [SymbolRange],
    query: &str,
    line: Option<u32>,
) -> Result<&'a SymbolRange, String> {
    let mut cands: Vec<&SymbolRange> = ranges.iter().filter(|r| r.qualified == query).collect();
    if cands.is_empty() {
        cands = ranges.iter().filter(|r| r.name == query).collect();
    }
    if let Some(n) = line {
        cands.retain(|r| r.start_line <= n && n <= r.end_line);
    }
    match cands.as_slice() {
        [one] => Ok(*one),
        [] => Err(not_found(ranges, query)),
        many => Err(ambiguous(query, many)),
    }
}

/// Nombre del dueño de un símbolo anidado: el tipo si es un `impl`, o su nombre.
fn owner_name(p: &Symbol) -> String {
    if p.kind == "impl" {
        impl_type(&p.name).to_string()
    } else {
        p.name.clone()
    }
}

/// Tipo que implementa un `impl`: lo que sigue al último ` for `, sin genéricos ni ruta.
fn impl_type(name: &str) -> &str {
    let after = name.rsplit_once(" for ").map_or(name, |(_, t)| t);
    let sin_genericos = after.split('<').next().unwrap_or(after);
    sin_genericos
        .rsplit("::")
        .next()
        .unwrap_or(sin_genericos)
        .trim()
}

/// Última línea del símbolo cuya cabecera está en `start` (desde 1).
fn end_line(lines: &[&str], start: u32) -> u32 {
    let h = (start as usize).saturating_sub(1);
    let Some(head) = lines.get(h) else {
        return start;
    };
    if one_line(head) {
        return start;
    }
    let ind = indent(head);
    let mut end = start;
    for (j, l) in lines.iter().enumerate().skip(h + 1) {
        if l.trim().is_empty() {
            continue;
        }
        let num = j as u32 + 1;
        let li = indent(l);
        let t = l.trim_start();
        if li > ind {
            end = num;
        } else if li == ind {
            if t.starts_with('}') {
                return num;
            }
            if t.starts_with([')', ']', '{']) || t.starts_with("where") {
                end = num;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    end
}

/// Cabecera que ya es el símbolo entero (`struct X;`, `fn f() {}`).
fn one_line(head: &str) -> bool {
    let t = head.trim_end();
    t.ends_with(';') || (t.ends_with('}') && t.matches('{').count() == t.matches('}').count())
}

/// Sangría de una línea: un tabulador cuenta 4 espacios.
fn indent(line: &str) -> usize {
    line.chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

fn not_found(ranges: &[SymbolRange], query: &str) -> String {
    let ultimo = query.rsplit("::").next().unwrap_or(query).to_lowercase();
    let parecidos: Vec<&str> = ranges
        .iter()
        .map(|r| r.qualified.as_str())
        .filter(|q| q.to_lowercase().contains(&ultimo))
        .take(10)
        .collect();
    let lista = if parecidos.is_empty() {
        "ninguno".to_string()
    } else {
        parecidos.join(", ")
    };
    format!("no existe el símbolo «{query}»; parecidos: {lista}")
}

fn ambiguous(query: &str, many: &[&SymbolRange]) -> String {
    let lista = many
        .iter()
        .map(|r| format!("{} (línea {})", r.qualified, r.start_line))
        .collect::<Vec<_>>()
        .join(", ");
    format!("«{query}» es ambiguo: {lista}; usa el nombre cualificado o `line`")
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUST_EJEMPLO: &str = "pub struct Punto { x: i32 }\n\nimpl fmt::Display for Punto {\n    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {\n        Ok(())\n    }\n}\n\npub fn nuevo(\n    x: i32,\n) -> Punto {\n    Punto { x }\n}\n";

    fn resumen(v: &[SymbolRange]) -> Vec<(String, String, u32, u32)> {
        v.iter()
            .map(|r| {
                (
                    r.qualified.clone(),
                    r.kind.clone(),
                    r.start_line,
                    r.end_line,
                )
            })
            .collect()
    }

    fn t(q: &str, k: &str, a: u32, b: u32) -> (String, String, u32, u32) {
        (q.to_string(), k.to_string(), a, b)
    }

    #[test]
    fn rangos_rust_como_en_el_ejemplo() {
        let r = symbol_ranges(RUST_EJEMPLO, "rust");
        assert_eq!(
            resumen(&r),
            vec![
                t("Punto", "struct", 1, 1),
                t("fmt::Display for Punto", "impl", 3, 7),
                t("Punto::fmt", "method", 4, 6),
                t("nuevo", "fn", 9, 13),
            ]
        );
    }

    #[test]
    fn rangos_python_por_sangria() {
        let py = "class A:\n    def f(self):\n        return 1\n\ndef g():\n    pass\n";
        let r = symbol_ranges(py, "python");
        assert_eq!(
            resumen(&r),
            vec![
                t("A", "class", 1, 3),
                t("A::f", "method", 2, 3),
                t("g", "fn", 5, 6),
            ]
        );
    }

    #[test]
    fn metodo_cualificado_por_impl() {
        let src = "impl<T> Caja<T> {\n    fn abre(&self) {}\n}\n";
        let r = symbol_ranges(src, "rust");
        assert_eq!(r[1].qualified, "Caja::abre");
        assert_eq!(r[1].kind, "method");
    }

    #[test]
    fn markdown_y_lenguaje_desconocido_sin_rangos() {
        assert!(symbol_ranges("# Título\n", "markdown").is_empty());
        assert!(symbol_ranges("# Título\n", "").is_empty());
    }

    #[test]
    fn buscar_por_nombre_y_cualificado() {
        let r = symbol_ranges(RUST_EJEMPLO, "rust");
        let por_nombre = find_symbol(&r, "fmt", None).unwrap();
        let por_cualificado = find_symbol(&r, "Punto::fmt", None).unwrap();
        assert_eq!(por_nombre, por_cualificado);
        assert_eq!(por_nombre.qualified, "Punto::fmt");
    }

    #[test]
    fn buscar_ambiguo_lista_candidatos() {
        let src = "impl A {\n    fn nuevo() {}\n}\nimpl B {\n    fn nuevo() {}\n}\n";
        let r = symbol_ranges(src, "rust");
        let err = find_symbol(&r, "nuevo", None).unwrap_err();
        assert!(err.contains("A::nuevo"), "{err}");
        assert!(err.contains("B::nuevo"), "{err}");
        let ok = find_symbol(&r, "nuevo", Some(2)).unwrap();
        assert_eq!(ok.qualified, "A::nuevo");
    }

    #[test]
    fn buscar_inexistente_sugiere_parecidos() {
        let r = symbol_ranges(RUST_EJEMPLO, "rust");
        let err = find_symbol(&r, "fmtt", None).unwrap_err();
        assert!(err.contains("no existe"), "{err}");
        let err = find_symbol(&r, "fm", None).unwrap_err();
        assert!(err.contains("Punto::fmt"), "{err}");
    }
}
