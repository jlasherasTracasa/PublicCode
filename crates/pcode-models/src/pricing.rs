//! Precios por millón de tokens y presupuesto en dólares.
use crate::types::Usage;

/// Precio de un modelo en dólares por millón de tokens.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Price {
    /// Dólares por millón de tokens de entrada sin caché.
    pub input: f64,
    /// Dólares por millón de tokens de salida.
    pub output: f64,
    /// Dólares por millón de tokens leídos de la caché; `None` cobra la entrada a `input`.
    pub cache_read: Option<f64>,
}

/// Estado del presupuesto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetState {
    /// Por debajo del 80 % del límite (o sin límite).
    Ok,
    /// Entre el 80 % y el 100 % del límite: avisar.
    Warn,
    /// Límite alcanzado: parar.
    Stop,
}

/// Coste en dólares de un uso.
pub fn cost_usd(usage: &Usage, price: &Price) -> f64 {
    let sin_cache = usage.input_tokens.saturating_sub(usage.cached_input_tokens);
    let precio_cache = price.cache_read.unwrap_or(price.input);
    (sin_cache as f64 * price.input
        + usage.cached_input_tokens as f64 * precio_cache
        + usage.output_tokens as f64 * price.output)
        / 1_000_000.0
}

/// Avisa al 80 % y para al 100 %.
pub fn budget_state(spent: f64, limit: f64) -> BudgetState {
    if limit <= 0.0 {
        BudgetState::Ok
    } else if spent >= limit {
        BudgetState::Stop
    } else if spent >= 0.8 * limit {
        BudgetState::Warn
    } else {
        BudgetState::Ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Usage;

    #[test]
    fn pricing_coste_con_cache() {
        let usage = Usage {
            input_tokens: 1_000_000,
            output_tokens: 100_000,
            cached_input_tokens: 400_000,
        };
        let price = Price {
            input: 3.0,
            output: 15.0,
            cache_read: Some(0.3),
        };
        // 600 000 sin caché a 3 $/M + 400 000 en caché a 0,3 $/M + 100 000 de salida a 15 $/M
        // = 1,8 + 0,12 + 1,5 = 3,42
        assert!((cost_usd(&usage, &price) - 3.42).abs() < 1e-9);
    }

    #[test]
    fn pricing_cache_sin_precio_usa_entrada() {
        let usage = Usage {
            input_tokens: 1_000_000,
            output_tokens: 0,
            cached_input_tokens: 500_000,
        };
        let price = Price {
            input: 2.0,
            output: 5.0,
            cache_read: None,
        };
        // Sin precio de caché, la entrada cacheada se cobra a `input`:
        // (500 000 + 500 000) * 2 / 1e6 = 2,0
        assert!((cost_usd(&usage, &price) - 2.0).abs() < 1e-9);
    }

    #[test]
    fn pricing_presupuesto_para_al_100() {
        assert_eq!(budget_state(0.79, 1.0), BudgetState::Ok);
        assert_eq!(budget_state(0.8, 1.0), BudgetState::Warn);
        assert_eq!(budget_state(1.0, 1.0), BudgetState::Stop);
        assert_eq!(budget_state(5.0, 0.0), BudgetState::Ok);
    }
}
