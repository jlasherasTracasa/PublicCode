//! Línea de estado de la TUI: qué elementos muestra y su texto. Lógica pura, sin E/S.

use crate::app::human_tokens;
use crate::i18n::{Lang, t};
use pcode_models::Usage;

/// Un elemento de la línea de estado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusItem {
    /// Nombre del modelo en uso.
    Model,
    /// Tokens de entrada (↑) y salida (↓) de la sesión.
    Tokens,
    /// Porcentaje del contexto ocupado.
    Context,
    /// Coste estimado en dólares.
    Cost,
    /// Rama de git actual.
    Branch,
    /// Modo de trabajo (p. ej. plan).
    Mode,
}

/// Elementos a partir de sus nombres en `[preferencias] estado`.
///
/// Devuelve los elementos en el orden recibido. Un nombre desconocido da un error que lo cita.
pub fn parse_items(names: &[String]) -> Result<Vec<StatusItem>, String> {
    names
        .iter()
        .map(|name| match name.as_str() {
            "modelo" => Ok(StatusItem::Model),
            "tokens" => Ok(StatusItem::Tokens),
            "contexto" => Ok(StatusItem::Context),
            "coste" => Ok(StatusItem::Cost),
            "rama" => Ok(StatusItem::Branch),
            "modo" => Ok(StatusItem::Mode),
            otro => Err(format!(
                "elemento de estado desconocido «{otro}»: usa modelo, tokens, contexto, coste, rama o modo"
            )),
        })
        .collect()
}

/// Datos que puede mostrar la línea de estado.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusData<'a> {
    /// Nombre del modelo en uso.
    pub model: &'a str,
    /// Uso de tokens acumulado.
    pub usage: Usage,
    /// Porcentaje del contexto ocupado; `None` si no hay límite conocido.
    pub context_percent: Option<u64>,
    /// Coste en dólares; `None` si no se conoce.
    pub cost: Option<f64>,
    /// Rama de git; `None` si el proyecto no es un repositorio.
    pub branch: Option<&'a str>,
    /// `true` si está activo el modo plan.
    pub plan: bool,
}

/// Coste en dólares con precios por millón de tokens.
///
/// Los precios llegan de la configuración; esta función no conoce ningún modelo.
pub fn cost_usd(usage: &Usage, price_in: f64, price_out: f64) -> f64 {
    (usage.input_tokens as f64 * price_in + usage.output_tokens as f64 * price_out) / 1_000_000.0
}

/// Texto de la línea de estado.
///
/// Une el texto de cada elemento con « · ». Los elementos sin dato se omiten sin dejar separador.
pub fn status_text(items: &[StatusItem], d: &StatusData, lang: Lang) -> String {
    items
        .iter()
        .filter_map(|item| match item {
            StatusItem::Model => Some(d.model.to_string()),
            StatusItem::Tokens => Some(format!(
                "↑{} ↓{}",
                human_tokens(d.usage.input_tokens),
                human_tokens(d.usage.output_tokens)
            )),
            StatusItem::Context => d
                .context_percent
                .map(|pct| format!("{} {pct} %", t(lang, "context"))),
            StatusItem::Cost => d.cost.map(|c| format!("${c:.2}")),
            StatusItem::Branch => d.branch.map(|b| format!("⎇ {b}")),
            StatusItem::Mode => d.plan.then(|| t(lang, "plan").to_string()),
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn datos_completos<'a>() -> StatusData<'a> {
        StatusData {
            model: "glm-4",
            usage: Usage {
                input_tokens: 12_300,
                output_tokens: 950,
                cached_input_tokens: 0,
            },
            context_percent: Some(25),
            cost: Some(0.4267),
            branch: Some("main"),
            plan: true,
        }
    }

    #[test]
    fn status_texto_completo() {
        let d = datos_completos();
        assert_eq!(
            status_text(
                &[
                    StatusItem::Model,
                    StatusItem::Tokens,
                    StatusItem::Context,
                    StatusItem::Cost,
                    StatusItem::Branch,
                    StatusItem::Mode,
                ],
                &d,
                Lang::Es
            ),
            "glm-4 · ↑12.3k ↓950 · contexto 25 % · $0.43 · ⎇ main · PLAN"
        );
    }

    #[test]
    fn status_omite_lo_que_no_hay() {
        let d = StatusData {
            context_percent: None,
            cost: None,
            branch: None,
            plan: false,
            ..datos_completos()
        };
        assert_eq!(
            status_text(
                &[
                    StatusItem::Model,
                    StatusItem::Tokens,
                    StatusItem::Context,
                    StatusItem::Cost,
                    StatusItem::Branch,
                    StatusItem::Mode,
                ],
                &d,
                Lang::Es
            ),
            "glm-4 · ↑12.3k ↓950"
        );
    }

    #[test]
    fn status_sin_elementos_es_vacio() {
        let d = datos_completos();
        assert_eq!(status_text(&[], &d, Lang::Es), "");
    }

    #[test]
    fn status_coste_por_millon() {
        let usage = Usage {
            input_tokens: 1_000_000,
            output_tokens: 500_000,
            cached_input_tokens: 0,
        };
        assert_eq!(cost_usd(&usage, 3.0, 15.0), 10.5);
    }

    #[test]
    fn status_parse_respeta_el_orden_y_rechaza_desconocidos() {
        assert_eq!(
            parse_items(&["rama".into(), "modelo".into()]),
            Ok(vec![StatusItem::Branch, StatusItem::Model])
        );
        assert_eq!(
            parse_items(&["hora".into()]),
            Err("elemento de estado desconocido «hora»: usa modelo, tokens, contexto, coste, rama o modo".to_string())
        );
    }
}
