//! Planificación de la compactación del historial: estimación de tokens, segmentos y qué mensajes
//! resumir. Es lógica pura: no hace E/S ni llama al modelo.
use pcode_models::{Message, Role};

/// Segmentos recientes que nunca se resumen.
pub const KEEP_RECENT_SEGMENTS: usize = 3;
/// Mensajes mínimos que tiene que haber para que merezca la pena resumir.
pub const MIN_SUMMARIZED: usize = 3;

/// Tokens aproximados de un historial (4 caracteres por token, redondeando hacia arriba).
pub fn estimate_tokens(messages: &[Message]) -> u64 {
    let chars: u64 = messages
        .iter()
        .map(|m| {
            let calls: u64 = m
                .tool_calls
                .iter()
                .map(|c| (c.name.chars().count() + c.arguments.to_string().chars().count()) as u64)
                .sum();
            m.content.chars().count() as u64 + calls
        })
        .sum();
    chars.div_ceil(4)
}

/// Longitud del prefijo estable: los mensajes de sistema iniciales, que nunca se modifican.
pub fn prefix_len(messages: &[Message]) -> usize {
    messages
        .iter()
        .take_while(|m| m.role == Role::System)
        .count()
}

/// Segmentos del historial tras el prefijo. Cada segmento empieza en un mensaje que no es de tool,
/// así que una llamada y sus resultados nunca se separan.
pub fn segments(messages: &[Message], prefix_len: usize) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for (i, m) in messages.iter().enumerate().skip(prefix_len) {
        match out.last_mut() {
            Some(last) if m.role == Role::Tool => last.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

/// Qué mensajes se sustituyen por un resumen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactPlan {
    /// Longitud del prefijo estable que se conserva intacto.
    pub prefix_len: usize,
    /// Índices de los mensajes que van al resumen, en orden.
    pub summarize: Vec<usize>,
}

/// Plan de compactación, o `None` si no hay bastante que resumir.
///
/// Conserva los `keep_recent` segmentos más nuevos y cualquier segmento antiguo con un mensaje
/// que cumpla `pinned`. El resto de mensajes antiguos va a `summarize`.
pub fn plan(
    messages: &[Message],
    prefix_len: usize,
    keep_recent: usize,
    pinned: &dyn Fn(&Message) -> bool,
) -> Option<CompactPlan> {
    let segs = segments(messages, prefix_len);
    if segs.len() <= keep_recent {
        return None;
    }
    let old = segs.len() - keep_recent;
    let mut summarize = Vec::new();
    for seg in &segs[..old] {
        let fijado = seg.clone().any(|i| pinned(&messages[i]));
        if !fijado {
            summarize.extend(seg.clone());
        }
    }
    if summarize.len() < MIN_SUMMARIZED {
        return None;
    }
    Some(CompactPlan {
        prefix_len,
        summarize,
    })
}

/// Cabecera del mensaje que lleva el resumen.
pub const SUMMARY_HEAD: &str = "[Resumen de la conversación anterior]";

/// Recorta `s` a `n` caracteres y añade `…` si había más.
fn clip(s: &str, n: usize) -> String {
    if s.chars().count() > n {
        format!("{}…", s.chars().take(n).collect::<String>())
    } else {
        s.to_string()
    }
}

/// Texto de los mensajes para pedirle el resumen al modelo.
///
/// Cada mensaje sale como `### {rol}` seguido de su contenido; cada llamada a tool, como una línea
/// `→ nombre(argumentos)`. Los resultados de tool se recortan a 1500 caracteres y el resto a 4000.
pub fn transcript_text(messages: &[&Message]) -> String {
    let mut text = String::new();
    for m in messages {
        let role = match m.role {
            Role::User => "usuario",
            Role::Assistant => "asistente",
            Role::Tool => "resultado de tool",
            Role::System => "sistema",
        };
        let limit = if m.role == Role::Tool { 1500 } else { 4000 };
        text.push_str(&format!("### {role}\n{}\n", clip(&m.content, limit)));
        for c in &m.tool_calls {
            text.push_str(&format!(
                "→ {}({})\n",
                c.name,
                clip(&c.arguments.to_string(), 300)
            ));
        }
    }
    text
}

/// Rutas (`path`) de las llamadas a tools de estos mensajes, sin repetir.
///
/// Salen en orden de aparición y como mucho 30.
pub fn mentioned_paths(messages: &[&Message]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for m in messages {
        for c in &m.tool_calls {
            let Some(p) = c.arguments.get("path").and_then(|v| v.as_str()) else {
                continue;
            };
            if !out.iter().any(|x| x == p) {
                out.push(p.to_string());
            }
        }
    }
    out.truncate(30);
    out
}

/// Historial compactado: prefijo intacto, resumen y mensajes conservados.
///
/// Los mensajes de `plan.summarize` se sustituyen por el resumen. Si el resumen no nombra alguna
/// ruta de esos mensajes, la añade en una línea `Archivos mencionados:`. El resumen se funde con el
/// primer mensaje conservado si es de usuario; si no, va en un mensaje de usuario nuevo.
pub fn apply(messages: &[Message], plan: &CompactPlan, summary: &str) -> Vec<Message> {
    let summarized: Vec<&Message> = plan.summarize.iter().map(|&i| &messages[i]).collect();
    let mut head = format!("{SUMMARY_HEAD}\n{summary}");
    let missing: Vec<String> = mentioned_paths(&summarized)
        .into_iter()
        .filter(|p| !summary.contains(p.as_str()))
        .collect();
    if !missing.is_empty() {
        head.push_str(&format!("\nArchivos mencionados: {}", missing.join(", ")));
    }

    let mut out: Vec<Message> = messages[..plan.prefix_len].to_vec();
    let mut kept: Vec<Message> = messages
        .iter()
        .enumerate()
        .skip(plan.prefix_len)
        .filter(|(i, _)| !plan.summarize.contains(i))
        .map(|(_, m)| m.clone())
        .collect();
    if kept.first().is_some_and(|m| m.role == Role::User) {
        let first = &mut kept[0];
        first.content = format!("{head}\n\n---\n{}", first.content);
    } else {
        out.push(Message::user(head));
    }
    out.extend(kept);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcode_models::ToolCall;

    /// Historial de ejemplo: roles S, U, A, T, A, T, T, U, A.
    fn ejemplo() -> Vec<Message> {
        vec![
            Message::system("s"),
            Message::user("u1"),
            Message::assistant("a1"),
            Message::tool_result("c1", "t1"),
            Message::assistant("a2"),
            Message::tool_result("c2", "t2"),
            Message::tool_result("c3", "t3"),
            Message::user("u2"),
            Message::assistant("a3"),
        ]
    }

    #[test]
    fn plan_estima_tokens_con_llamadas() {
        assert_eq!(estimate_tokens(&[Message::user("abcde")]), 2);

        let mut asistente = Message::assistant("");
        asistente.tool_calls.push(ToolCall {
            id: "1".into(),
            name: "leer".into(),
            arguments: serde_json::json!({}),
        });
        // 4 caracteres del nombre + 2 de "{}" = 6 -> 2 tokens.
        assert_eq!(estimate_tokens(&[asistente]), 2);
    }

    #[test]
    fn plan_prefijo_cuenta_sistemas_iniciales() {
        let mezcla = vec![
            Message::system("s1"),
            Message::system("s2"),
            Message::user("u"),
            Message::system("s3"),
        ];
        assert_eq!(prefix_len(&mezcla), 2);
        assert_eq!(prefix_len(&[]), 0);
    }

    #[test]
    fn plan_segmentos_no_separan_llamada_y_resultados() {
        let v = ejemplo();
        assert_eq!(segments(&v, 1), vec![1..2, 2..4, 4..7, 7..8, 8..9]);
    }

    #[test]
    fn plan_resume_los_antiguos() {
        let v = ejemplo();
        assert_eq!(
            plan(&v, 1, 3, &|_| false),
            Some(CompactPlan {
                prefix_len: 1,
                summarize: vec![1, 2, 3],
            })
        );
    }

    #[test]
    fn plan_respeta_segmentos_fijados() {
        // Roles: S, U, T, T, A, T, U, A, U, A -> 6 segmentos.
        // El resultado de la tool del segundo segmento (índice 5) va fijado.
        let v = vec![
            Message::system("s"),
            Message::user("u1"),
            Message::tool_result("c1", "t1"),
            Message::tool_result("c2", "t2"),
            Message::assistant("a1"),
            Message::tool_result("c3", "fijado"),
            Message::user("u2"),
            Message::assistant("a2"),
            Message::user("u3"),
            Message::assistant("a3"),
        ];
        assert_eq!(segments(&v, 1).len(), 6);
        let p =
            plan(&v, 1, 3, &|m: &Message| m.content == "fijado").expect("hay bastante que resumir");
        assert_eq!(p.summarize, vec![1, 2, 3, 6]);
        assert!(!p.summarize.contains(&4));
        assert!(!p.summarize.contains(&5));
    }

    #[test]
    fn plan_nada_si_hay_pocos_segmentos() {
        // Tres segmentos tras el prefijo, con keep_recent 3: no hay nada que resumir.
        let v = vec![
            Message::system("s"),
            Message::user("u1"),
            Message::assistant("a1"),
            Message::user("u2"),
        ];
        assert_eq!(plan(&v, 1, 3, &|_| false), None);
    }

    /// Asistente que llama a una tool con sus argumentos.
    fn llamada(name: &str, arguments: serde_json::Value) -> Message {
        let mut m = Message::assistant("");
        m.tool_calls.push(ToolCall {
            id: "id".into(),
            name: name.into(),
            arguments,
        });
        m
    }

    /// Historial del ejemplo de la tarea: S, U, A (llama leer), T, A, U.
    fn ejemplo_resumen() -> Vec<Message> {
        vec![
            Message::system("sis"),
            Message::user("haz x"),
            llamada("leer", serde_json::json!({"path": "src/a.rs"})),
            Message::tool_result("c1", "contenido"),
            Message::assistant("sigo"),
            Message::user("y ahora y"),
        ]
    }

    #[test]
    fn resumen_texto_con_roles_y_llamadas() {
        let v = ejemplo_resumen();
        let texto = transcript_text(&[&v[1], &v[2]]);
        assert_eq!(
            texto,
            "### usuario\nhaz x\n### asistente\n\n→ leer({\"path\":\"src/a.rs\"})\n"
        );
    }

    #[test]
    fn resumen_texto_recorta_resultados_largos() {
        let grande = Message::tool_result("c1", "x".repeat(2000));
        let texto = transcript_text(&[&grande]);
        let esperado = format!("### resultado de tool\n{}…\n", "x".repeat(1500));
        assert_eq!(texto, esperado);
    }

    #[test]
    fn resumen_rutas_sin_repetir() {
        let a = llamada("leer", serde_json::json!({"path": "src/a.rs"}));
        let a_otra = llamada("leer", serde_json::json!({"path": "src/a.rs"}));
        let b = llamada(
            "escribir",
            serde_json::json!({"path": "src/b.rs", "content": "x"}),
        );
        assert_eq!(
            mentioned_paths(&[&a, &a_otra, &b]),
            vec!["src/a.rs".to_string(), "src/b.rs".to_string()]
        );
    }

    #[test]
    fn resumen_prefijo_intacto_byte_a_byte() {
        let v = ejemplo_resumen();
        let plan = CompactPlan {
            prefix_len: 1,
            summarize: vec![1, 2, 3],
        };
        let out = apply(&v, &plan, "RES");
        assert_eq!(&out[..1], &v[..1]);
    }

    #[test]
    fn resumen_conserva_rutas() {
        let v = ejemplo_resumen();
        let plan = CompactPlan {
            prefix_len: 1,
            summarize: vec![1, 2, 3],
        };
        let out = apply(&v, &plan, "RES");
        assert_eq!(out.len(), 4);
        assert_eq!(out[1].role, Role::User);
        assert_eq!(
            out[1].content,
            "[Resumen de la conversación anterior]\nRES\nArchivos mencionados: src/a.rs"
        );
        assert_eq!(out[2].content, "sigo");
        assert_eq!(out[3].content, "y ahora y");

        // Si el resumen ya nombra la ruta, no se añade la línea.
        let out = apply(&v, &plan, "RES src/a.rs");
        assert_eq!(
            out[1].content,
            "[Resumen de la conversación anterior]\nRES src/a.rs"
        );
    }

    #[test]
    fn resumen_se_funde_con_el_usuario_siguiente() {
        let v = ejemplo_resumen();
        let plan = CompactPlan {
            prefix_len: 1,
            summarize: vec![1, 2, 3, 4],
        };
        let out = apply(&v, &plan, "RES");
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].role, Role::User);
        assert_eq!(
            out[1].content,
            "[Resumen de la conversación anterior]\nRES\nArchivos mencionados: src/a.rs\n\n---\ny ahora y"
        );
    }
}
