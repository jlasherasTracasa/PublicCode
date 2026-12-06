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
}
