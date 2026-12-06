//! Presupuesto de un flujo (puro): límites de tokens, coste en euros y tiempo, sin leer el reloj.

/// Límites de un flujo entero (None = sin límite) y precios para estimar el coste.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FlowBudget {
    /// Tokens totales (entrada más salida) que puede gastar el flujo.
    pub max_tokens: Option<u64>,
    /// Coste máximo estimado, en euros.
    pub max_eur: Option<f64>,
    /// Duración máxima del flujo, en minutos.
    pub max_minutes: Option<u64>,
    /// Euros por millón de tokens de entrada.
    pub eur_per_mtok_in: f64,
    /// Euros por millón de tokens de salida.
    pub eur_per_mtok_out: f64,
}

/// Lo gastado hasta ahora.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Spent {
    /// Tokens de entrada gastados.
    pub tokens_in: u64,
    /// Tokens de salida gastados.
    pub tokens_out: u64,
    /// Segundos transcurridos.
    pub seconds: u64,
}

impl Spent {
    /// Suma otro gasto.
    pub fn add(&mut self, other: &Spent) {
        self.tokens_in = self.tokens_in.saturating_add(other.tokens_in);
        self.tokens_out = self.tokens_out.saturating_add(other.tokens_out);
        self.seconds = self.seconds.saturating_add(other.seconds);
    }
}

impl FlowBudget {
    /// Coste estimado en euros.
    pub fn cost_eur(&self, s: &Spent) -> f64 {
        s.tokens_in as f64 / 1_000_000.0 * self.eur_per_mtok_in
            + s.tokens_out as f64 / 1_000_000.0 * self.eur_per_mtok_out
    }

    /// Motivo de parada si se alcanzó algún límite.
    pub fn exceeded(&self, s: &Spent) -> Option<String> {
        if let Some(max) = self.max_tokens {
            let used = s.tokens_in.saturating_add(s.tokens_out);
            if used >= max {
                return Some(format!("presupuesto de tokens agotado: {used} de {max}"));
            }
        }
        if let Some(max) = self.max_eur {
            let cost = self.cost_eur(s);
            if cost >= max {
                return Some(format!(
                    "presupuesto de coste agotado: {cost:.2} € de {max:.2} €"
                ));
            }
        }
        if let Some(max) = self.max_minutes {
            let minutes = s.seconds / 60;
            if minutes >= max {
                return Some(format!(
                    "presupuesto de tiempo agotado: {minutes} min de {max} min"
                ));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_agotados() {
        let b = FlowBudget {
            max_tokens: Some(1000),
            ..Default::default()
        };
        let s = Spent {
            tokens_in: 900,
            tokens_out: 300,
            seconds: 0,
        };
        assert_eq!(
            b.exceeded(&s).as_deref(),
            Some("presupuesto de tokens agotado: 1200 de 1000")
        );
    }

    #[test]
    fn dentro_del_presupuesto() {
        let b = FlowBudget {
            max_tokens: Some(1000),
            ..Default::default()
        };
        let s = Spent {
            tokens_in: 500,
            tokens_out: 100,
            seconds: 0,
        };
        assert_eq!(b.exceeded(&s), None);
    }

    #[test]
    fn coste_en_euros() {
        let b = FlowBudget {
            max_eur: Some(1.0),
            eur_per_mtok_in: 2.0,
            eur_per_mtok_out: 10.0,
            ..Default::default()
        };
        let s = Spent {
            tokens_in: 250_000,
            tokens_out: 100_000,
            seconds: 0,
        };
        assert_eq!(
            b.exceeded(&s).as_deref(),
            Some("presupuesto de coste agotado: 1.50 € de 1.00 €")
        );
    }

    #[test]
    fn tiempo_agotado() {
        let b = FlowBudget {
            max_minutes: Some(60),
            ..Default::default()
        };
        let s = Spent {
            tokens_in: 0,
            tokens_out: 0,
            seconds: 3660,
        };
        assert_eq!(
            b.exceeded(&s).as_deref(),
            Some("presupuesto de tiempo agotado: 61 min de 60 min")
        );
    }

    #[test]
    fn sin_limites_nunca_para() {
        let b = FlowBudget::default();
        let s = Spent {
            tokens_in: u64::MAX / 2,
            tokens_out: u64::MAX / 2,
            seconds: u64::MAX / 2,
        };
        assert_eq!(b.exceeded(&s), None);
    }

    #[test]
    fn suma_de_gasto() {
        let mut total = Spent {
            tokens_in: 1,
            tokens_out: 2,
            seconds: 3,
        };
        total.add(&Spent {
            tokens_in: 10,
            tokens_out: 20,
            seconds: 30,
        });
        assert_eq!(
            total,
            Spent {
                tokens_in: 11,
                tokens_out: 22,
                seconds: 33,
            }
        );
    }
}
