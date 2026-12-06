//! Parada temprana y puerta de incertidumbre. Lógica pura, sin E/S ni red.
//!
//! Complementa a [`crate::stuck::StuckDetector`]: aquí no se detecta un bucle, sino que
//! una tarea lleva el doble de pasos que lo habitual sin escribir nada.

/// Lo que se sabe de tareas parecidas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Experience {
    /// Mediana de pasos hasta aceptar.
    pub median_steps: u32,
}

/// Expresiones de duda que activan la puerta (en minúsculas).
pub const DOUBT_MARKERS: [&str; 6] = [
    "no estoy seguro",
    "no estoy segura",
    "quizá",
    "quizás",
    "probablemente",
    "not sure",
];

impl Experience {
    /// Experiencia a partir de los pasos de tareas parecidas ya aceptadas.
    ///
    /// Devuelve `None` si no hay muestras. Con número par de muestras, la mediana es la
    /// media entera (redondeo hacia abajo) de las dos centrales.
    pub fn from_samples(steps: &[u32]) -> Option<Experience> {
        if steps.is_empty() {
            return None;
        }
        let mut sorted = steps.to_vec();
        sorted.sort_unstable();
        let n = sorted.len();
        let median = if n % 2 == 1 {
            sorted[n / 2]
        } else {
            let a = u64::from(sorted[n / 2 - 1]);
            let b = u64::from(sorted[n / 2]);
            // La media de dos u32 cabe en u64; el resultado vuelve a caber en u32.
            ((a + b) / 2) as u32
        };
        Some(Experience {
            median_steps: median,
        })
    }
}

/// ¿Conviene parar ya? (lleva el doble de la mediana y no escribe)
///
/// Es true solo si hay experiencia, `steps > 2 * median_steps` y `steps_since_write >= 5`.
/// Sin experiencia siempre devuelve false.
pub fn should_stop_early(steps: u32, steps_since_write: u32, exp: Option<&Experience>) -> bool {
    match exp {
        None => false,
        Some(e) => {
            let doble = 2 * u64::from(e.median_steps);
            u64::from(steps) > doble && steps_since_write >= 5
        }
    }
}

/// ¿Hay que pedir confirmación antes de una acción irreversible?
///
/// Es true si `had_repaired_call` es true o si el texto del asistente, en minúsculas,
/// contiene alguno de [`DOUBT_MARKERS`].
pub fn uncertainty_gate(assistant_text: &str, had_repaired_call: bool) -> bool {
    if had_repaired_call {
        return true;
    }
    let minusculas = assistant_text.to_lowercase();
    DOUBT_MARKERS
        .iter()
        .any(|marcador| minusculas.contains(marcador))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mediana_de_las_muestras() {
        assert_eq!(
            Experience::from_samples(&[10, 4, 6]),
            Some(Experience { median_steps: 6 })
        );
        assert_eq!(
            Experience::from_samples(&[4, 8]),
            Some(Experience { median_steps: 6 })
        );
        assert_eq!(Experience::from_samples(&[]), None);
    }

    #[test]
    fn para_si_dobla_mediana_sin_escribir() {
        let exp = Experience { median_steps: 6 };
        assert!(should_stop_early(13, 5, Some(&exp)));
    }

    #[test]
    fn no_para_si_escribe() {
        let exp = Experience { median_steps: 6 };
        assert!(!should_stop_early(13, 2, Some(&exp)));
    }

    #[test]
    fn no_para_en_el_doble_exacto() {
        let exp = Experience { median_steps: 6 };
        assert!(!should_stop_early(12, 9, Some(&exp)));
    }

    #[test]
    fn sin_experiencia_no_para() {
        assert!(!should_stop_early(99, 99, None));
    }

    #[test]
    fn puerta_por_duda() {
        assert!(uncertainty_gate("Quizá convenga borrar la carpeta", false));
        assert!(!uncertainty_gate("Borro la carpeta", false));
    }

    #[test]
    fn puerta_por_reparacion() {
        assert!(uncertainty_gate("", true));
    }
}
