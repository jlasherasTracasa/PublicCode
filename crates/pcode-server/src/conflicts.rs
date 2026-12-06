//! Conflictos de fusión de git: parseo de los bloques `<<<<<<<` … `>>>>>>>` y resolución por
//! elección. Es lógica pura: no ejecuta `git` ni escribe archivos.

/// Un trozo de un archivo con marcas de conflicto.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Segment {
    /// Texto sin conflicto.
    Text {
        /// Texto tal cual, con sus saltos de línea.
        text: String,
    },
    /// Un conflicto: nuestra versión, la suya y, si git la dio, la base común.
    #[serde(rename_all = "camelCase")]
    Conflict {
        /// Texto de nuestra versión (entre `<<<<<<<` y `=======`).
        ours: String,
        /// Texto de la versión suya (entre `=======` y `>>>>>>>`).
        theirs: String,
        /// Texto de la base común (entre `|||||||` y `=======`), si git la incluyó.
        base: Option<String>,
        /// Etiqueta de nuestra versión (lo que sigue a `<<<<<<< `).
        ours_label: String,
        /// Etiqueta de la versión suya (lo que sigue a `>>>>>>> `).
        theirs_label: String,
    },
}

/// Marca de apertura de un conflicto.
const OURS_MARK: &str = "<<<<<<< ";
/// Marca de la base común (estilo diff3).
const BASE_MARK: &str = "||||||| ";
/// Marca que separa nuestra versión de la suya.
const SEP_MARK: &str = "=======";
/// Marca de cierre de un conflicto.
const THEIRS_MARK: &str = ">>>>>>> ";

/// En qué parte de un conflicto abierto está el parser.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Leyendo nuestra versión.
    Ours,
    /// Leyendo la base común.
    Base,
    /// Leyendo la versión suya.
    Theirs,
}

/// Conflicto abierto mientras se recorre el texto.
struct Open {
    /// Desplazamiento en bytes de la línea `<<<<<<<`.
    start: usize,
    /// Etiqueta de nuestra versión.
    ours_label: String,
    /// Texto acumulado de nuestra versión.
    ours: String,
    /// Texto acumulado de la base, si hay marca `|||||||`.
    base: Option<String>,
    /// Texto acumulado de la versión suya.
    theirs: String,
    /// Parte del conflicto que se está leyendo.
    phase: Phase,
}

/// Etiqueta de una marca: lo que sigue, sin el salto de línea.
fn label_of(rest: &str) -> String {
    rest.trim_end_matches(['\r', '\n']).to_string()
}

/// Separa `text` en trozos de texto y conflictos, conservando los saltos de línea. Un conflicto
/// sin cerrar se devuelve como texto, desde su `<<<<<<<` hasta el final.
pub fn parse_conflicts(text: &str) -> Vec<Segment> {
    let mut out = Vec::new();
    // Inicio del texto sin conflicto que aún no se ha volcado.
    let mut plain_start = 0usize;
    // Desplazamiento en bytes de la línea actual.
    let mut pos = 0usize;
    let mut open: Option<Open> = None;
    for line in text.split_inclusive('\n') {
        let line_start = pos;
        pos += line.len();
        let Some(mut o) = open.take() else {
            if let Some(rest) = line.strip_prefix(OURS_MARK) {
                if line_start > plain_start {
                    out.push(Segment::Text {
                        text: text[plain_start..line_start].to_string(),
                    });
                }
                open = Some(Open {
                    start: line_start,
                    ours_label: label_of(rest),
                    ours: String::new(),
                    base: None,
                    theirs: String::new(),
                    phase: Phase::Ours,
                });
            }
            continue;
        };
        if let (Phase::Theirs, Some(rest)) = (o.phase, line.strip_prefix(THEIRS_MARK)) {
            out.push(Segment::Conflict {
                ours: o.ours,
                theirs: o.theirs,
                base: o.base,
                ours_label: o.ours_label,
                theirs_label: label_of(rest),
            });
            plain_start = pos;
            continue;
        }
        match o.phase {
            Phase::Ours if line.starts_with(BASE_MARK) => {
                o.base = Some(String::new());
                o.phase = Phase::Base;
            }
            Phase::Ours | Phase::Base if line.trim_end_matches(['\r', '\n']) == SEP_MARK => {
                o.phase = Phase::Theirs
            }
            Phase::Ours => o.ours.push_str(line),
            Phase::Base => {
                if let Some(b) = o.base.as_mut() {
                    b.push_str(line);
                }
            }
            Phase::Theirs => o.theirs.push_str(line),
        }
        open = Some(o);
    }
    match open {
        // Sin cerrar: desde su marca `<<<<<<<` hasta el final, tal cual.
        Some(o) => out.push(Segment::Text {
            text: text[o.start..].to_string(),
        }),
        None if plain_start < text.len() => out.push(Segment::Text {
            text: text[plain_start..].to_string(),
        }),
        None => {}
    }
    out
}

/// Cuántos conflictos hay en `segments`.
pub fn count_conflicts(segments: &[Segment]) -> usize {
    segments
        .iter()
        .filter(|s| matches!(s, Segment::Conflict { .. }))
        .count()
}

/// Texto final tras elegir en cada conflicto `ours`, `theirs`, `both` o `none`.
pub fn resolve(text: &str, choices: &[String]) -> Result<String, String> {
    let segments = parse_conflicts(text);
    let n = count_conflicts(&segments);
    if choices.len() != n {
        return Err(format!(
            "se esperaban {n} elecciones y llegaron {}",
            choices.len()
        ));
    }
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    for seg in segments {
        match seg {
            Segment::Text { text } => out.push_str(&text),
            Segment::Conflict { ours, theirs, .. } => {
                match choices[i].as_str() {
                    "ours" => out.push_str(&ours),
                    "theirs" => out.push_str(&theirs),
                    "both" => {
                        out.push_str(&ours);
                        out.push_str(&theirs);
                    }
                    "none" => {}
                    c => return Err(format!("elección desconocida: {c}")),
                }
                i += 1;
            }
        }
    }
    Ok(out)
}

/// Si un archivo de `git status` está en conflicto, según sus letras de índice y de árbol.
pub fn is_conflicted(index: &str, worktree: &str) -> bool {
    index == "U"
        || worktree == "U"
        || (index == "A" && worktree == "A")
        || (index == "D" && worktree == "D")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subrayado_markdown_no_es_separador() {
        let texto = "<<<<<<< HEAD\nTítulo\n==========\n=======\notro\n>>>>>>> rama\n";
        let segs = parse_conflicts(texto);
        assert_eq!(count_conflicts(&segs), 1);
        let Segment::Conflict { ours, theirs, .. } = &segs[0] else {
            panic!("{segs:?}");
        };
        assert_eq!(ours, "Título\n==========\n");
        assert_eq!(theirs, "otro\n");
    }

    #[test]
    fn parsea_tres_bloques() {
        let text = "a\n<<<<<<< HEAD\nuno\n=======\ndos\n>>>>>>> rama\nmedio\n\
                    <<<<<<< HEAD\ntres\n=======\ncuatro\n>>>>>>> rama\nfin\n\
                    <<<<<<< HEAD\ncinco\n=======\nseis\n>>>>>>> rama\n";
        let segs = parse_conflicts(text);
        assert_eq!(count_conflicts(&segs), 3);
        assert_eq!(segs.len(), 6);
        assert_eq!(
            segs[2],
            Segment::Text {
                text: "medio\n".into()
            }
        );
        assert_eq!(
            segs[4],
            Segment::Text {
                text: "fin\n".into()
            }
        );
    }

    #[test]
    fn parsea_base_diff3() {
        let text = "<<<<<<< HEAD\nuno\n||||||| base\norig\n=======\ndos\n>>>>>>> rama\n";
        let segs = parse_conflicts(text);
        assert_eq!(
            segs,
            vec![Segment::Conflict {
                ours: "uno\n".into(),
                theirs: "dos\n".into(),
                base: Some("orig\n".into()),
                ours_label: "HEAD".into(),
                theirs_label: "rama".into(),
            }]
        );
    }

    #[test]
    fn aceptar_ambos_conserva_orden() {
        let text = "a\n<<<<<<< HEAD\nuno\n=======\ndos\n>>>>>>> rama\nz\n";
        assert_eq!(
            resolve(text, &["both".into()]),
            Ok("a\nuno\ndos\nz\n".to_string())
        );
    }

    #[test]
    fn aceptar_nuestro_o_suyo() {
        let text = "a\n<<<<<<< HEAD\nuno\n=======\ndos\n>>>>>>> rama\nz\n";
        assert_eq!(
            resolve(text, &["ours".into()]),
            Ok("a\nuno\nz\n".to_string())
        );
        assert_eq!(
            resolve(text, &["theirs".into()]),
            Ok("a\ndos\nz\n".to_string())
        );
    }

    #[test]
    fn conflicto_sin_cerrar_se_deja_como_texto() {
        let text = "a\n<<<<<<< HEAD\nuno\n=======\ndos\n";
        let segs = parse_conflicts(text);
        assert_eq!(count_conflicts(&segs), 0);
        assert_eq!(
            segs,
            vec![
                Segment::Text { text: "a\n".into() },
                Segment::Text {
                    text: "<<<<<<< HEAD\nuno\n=======\ndos\n".into()
                },
            ]
        );
        let joined: String = segs
            .iter()
            .map(|s| match s {
                Segment::Text { text } => text.as_str(),
                Segment::Conflict { .. } => "",
            })
            .collect();
        assert_eq!(joined, text);
    }

    #[test]
    fn numero_de_elecciones_incorrecto() {
        let text = "a\n<<<<<<< HEAD\nuno\n=======\ndos\n>>>>>>> rama\nz\n";
        assert_eq!(
            resolve(text, &[]),
            Err("se esperaban 1 elecciones y llegaron 0".to_string())
        );
        assert_eq!(
            resolve(text, &["quizas".into()]),
            Err("elección desconocida: quizas".to_string())
        );
    }

    #[test]
    fn estado_en_conflicto() {
        assert!(is_conflicted("U", "U"));
        assert!(is_conflicted("A", "A"));
        assert!(is_conflicted("D", "U"));
        assert!(!is_conflicted("M", " "));
        assert!(!is_conflicted("A", " "));
    }
}
