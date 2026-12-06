//! Transacciones: varios cambios a la vez sobre el buffer, con inversa y mapeo de posiciones (tarea F13.03).
//!
//! Es la única forma de editar: el deshacer, el LSP incremental y tree-sitter consumen lo mismo.
//! Todas las posiciones son índices de carácter sobre el texto **anterior** a aplicar la transacción.

use crate::buffer::Buffer;
use crate::selection::{Range, Selections};

/// Sustituir `[start, end)` (caracteres del texto anterior) por `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Inicio del rango a sustituir (carácter, inclusive).
    pub start: usize,
    /// Fin del rango a sustituir (carácter, exclusivo).
    pub end: usize,
    /// Texto que sustituye al rango; vacío para borrar.
    pub text: String,
}

/// Hacia qué lado se mueve una posición que coincide con un cambio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assoc {
    /// La posición se queda delante del texto insertado.
    Before,
    /// La posición pasa detrás del texto insertado.
    After,
}

/// Error al construir o aplicar una transacción.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TxError {
    /// Dos cambios se solapan, o un cambio tiene inicio posterior a su fin.
    #[error("los cambios se solapan")]
    Overlap,
    /// Un cambio termina fuera del texto.
    #[error("un cambio queda fuera del texto")]
    OutOfRange,
}

/// Cambios ordenados y sin solapes que se aplican a la vez.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Transaction {
    /// Cambios ordenados por `start`; dos inserciones en la misma posición conservan su orden.
    changes: Vec<Change>,
}

impl Transaction {
    /// Crea una transacción validando los cambios: los ordena por `start` (estable) y rechaza solapes.
    ///
    /// Un cambio con `start > end` o dos consecutivos con `b.start < a.end` dan [`TxError::Overlap`].
    pub fn new(mut changes: Vec<Change>) -> Result<Transaction, TxError> {
        if changes.iter().any(|c| c.start > c.end) {
            return Err(TxError::Overlap);
        }
        changes.sort_by_key(|c| c.start);
        if changes.windows(2).any(|w| w[1].start < w[0].end) {
            return Err(TxError::Overlap);
        }
        Ok(Transaction { changes })
    }

    /// Transacción que inserta `text` en la posición `at`.
    pub fn insert(at: usize, text: &str) -> Transaction {
        Transaction {
            changes: vec![Change {
                start: at,
                end: at,
                text: text.to_string(),
            }],
        }
    }

    /// Transacción que borra `[start, end)`; vacía si `start >= end`.
    pub fn delete(start: usize, end: usize) -> Transaction {
        if start >= end {
            return Transaction::default();
        }
        Transaction {
            changes: vec![Change {
                start,
                end,
                text: String::new(),
            }],
        }
    }

    /// Escribe `text` en cada rango de `sel`: un cambio por rango que lo sustituye.
    pub fn from_selections(sel: &Selections, text: &str) -> Transaction {
        // Las selecciones ya están ordenadas y sin solapes, así que los cambios también lo están.
        let changes = sel
            .ranges()
            .iter()
            .map(|r| Change {
                start: r.start(),
                end: r.end(),
                text: text.to_string(),
            })
            .collect();
        Transaction { changes }
    }

    /// Devuelve los cambios, ordenados por `start`.
    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    /// `true` si la transacción no tiene cambios.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// Aplica la transacción a `buf` y devuelve la inversa, que deja el texto como estaba.
    ///
    /// Si algún cambio termina fuera del texto devuelve [`TxError::OutOfRange`] sin tocar el buffer.
    /// La inversa se expresa sobre el texto nuevo.
    pub fn apply(&self, buf: &mut Buffer) -> Result<Transaction, TxError> {
        let len = buf.len_chars();
        if self.changes.iter().any(|c| c.end > len) {
            return Err(TxError::OutOfRange);
        }
        // Texto que se borra de cada cambio, tomado antes de modificar nada.
        let removed: Vec<String> = self
            .changes
            .iter()
            .map(|c| buf.slice(c.start, c.end))
            .collect();

        // Inversa: el cambio i empieza en start_i + Σ_{j<i}(inserted_j − deleted_j) sobre el texto nuevo.
        // Los cambios previos quedan siempre antes de start_i, así que restar no desborda.
        let mut inserted = 0usize;
        let mut deleted = 0usize;
        let mut inverse = Vec::with_capacity(self.changes.len());
        for (c, old) in self.changes.iter().zip(removed) {
            let new_start = (c.start + inserted) - deleted;
            let n = c.text.chars().count();
            inverse.push(Change {
                start: new_start,
                end: new_start + n,
                text: old,
            });
            inserted += n;
            deleted += c.end - c.start;
        }

        // De atrás hacia delante: los cambios anteriores no se desplazan.
        for c in self.changes.iter().rev() {
            if c.end > c.start {
                buf.remove(c.start, c.end);
            }
            buf.insert(c.start, &c.text);
        }
        Ok(Transaction { changes: inverse })
    }

    /// Devuelve dónde queda la posición `pos` (carácter del texto anterior) tras aplicar la transacción.
    ///
    /// Antes de un cambio no se mueve; después se desplaza; dentro del rango borrado va al principio
    /// (`Before`) o al final del texto insertado (`After`). En una inserción en su misma posición,
    /// `Before` se queda delante y `After` pasa detrás.
    pub fn map_pos(&self, pos: usize, assoc: Assoc) -> usize {
        let mut delta: isize = 0;
        for c in &self.changes {
            if pos < c.start {
                break;
            }
            let n = c.text.chars().count();
            if c.start == c.end && pos == c.start {
                // Inserción en la misma posición: `After` pasa detrás y sigue con las siguientes.
                match assoc {
                    Assoc::Before => break,
                    Assoc::After => {
                        delta += n as isize;
                        continue;
                    }
                }
            }
            if pos < c.end {
                // Dentro del rango borrado, o en su inicio.
                let base = c.start as isize + delta;
                let out = match assoc {
                    Assoc::Before => base,
                    Assoc::After => base + n as isize,
                };
                return out as usize;
            }
            delta += n as isize - (c.end - c.start) as isize;
        }
        (pos as isize + delta) as usize
    }

    /// Aplica [`Transaction::map_pos`] con `After` a anclaje y cabeza de cada rango, y normaliza.
    pub fn map_selections(&self, sel: &Selections) -> Selections {
        sel.map(|r| {
            Range::new(
                self.map_pos(r.anchor, Assoc::After),
                self.map_pos(r.head, Assoc::After),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Generador lineal congruente de semilla fija: sin dependencias y reproducible.
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            self.0 >> 33
        }

        /// Número en `0..n` (0 si `n` es 0).
        fn below(&mut self, n: usize) -> usize {
            if n == 0 {
                0
            } else {
                (self.next() as usize) % n
            }
        }
    }

    fn cambio(start: usize, end: usize, text: &str) -> Change {
        Change {
            start,
            end,
            text: text.to_string(),
        }
    }

    #[test]
    fn transaccion_aplicar_e_invertir() {
        let mut buf = Buffer::new("ñandú cañón");
        let tx = Transaction::new(vec![
            cambio(0, 0, "¡"),
            cambio(6, 8, ""),
            cambio(9, 11, "ó!"),
        ])
        .expect("cambios válidos");
        let inversa = tx.apply(&mut buf).expect("en rango");
        assert_eq!(buf.text(), "¡ñandú ñó!");
        inversa.apply(&mut buf).expect("la inversa está en rango");
        assert_eq!(buf.text(), "ñandú cañón");
    }

    #[test]
    fn transaccion_solape_es_error() {
        assert_eq!(
            Transaction::new(vec![cambio(0, 3, ""), cambio(2, 4, "")]),
            Err(TxError::Overlap)
        );
        assert_eq!(
            Transaction::new(vec![cambio(5, 3, "")]),
            Err(TxError::Overlap)
        );
    }

    #[test]
    fn transaccion_fuera_de_rango_no_toca() {
        let mut buf = Buffer::new("abc");
        let version = buf.version();
        let tx = Transaction::delete(1, 10);
        assert_eq!(tx.apply(&mut buf), Err(TxError::OutOfRange));
        assert_eq!(buf.text(), "abc");
        assert_eq!(buf.version(), version);
    }

    #[test]
    fn transaccion_mapear_posiciones() {
        // Inserción pura en 2.
        let ins = Transaction::insert(2, "XY");
        assert_eq!(ins.map_pos(1, Assoc::Before), 1);
        assert_eq!(ins.map_pos(4, Assoc::Before), 6);
        assert_eq!(ins.map_pos(2, Assoc::Before), 2);
        assert_eq!(ins.map_pos(2, Assoc::After), 4);

        // Sustitución de 2..5 por "Z" sobre "abcdefgh": queda "abZfgh".
        let rep = Transaction::new(vec![cambio(2, 5, "Z")]).expect("válida");
        assert_eq!(rep.map_pos(3, Assoc::Before), 2);
        assert_eq!(rep.map_pos(3, Assoc::After), 3);
        assert_eq!(rep.map_pos(5, Assoc::Before), 3);
        assert_eq!(rep.map_pos(7, Assoc::Before), 5);

        // Dos inserciones en la misma posición: Before queda delante de ambas, After detrás de ambas.
        let dos = Transaction::new(vec![cambio(2, 2, "X"), cambio(2, 2, "Y")]).expect("válida");
        assert_eq!(dos.map_pos(2, Assoc::Before), 2);
        assert_eq!(dos.map_pos(2, Assoc::After), 4);
    }

    #[test]
    fn transaccion_escribir_con_tres_cursores() {
        let mut buf = Buffer::new("abcdefghij");
        let sel = Selections::new(vec![Range::point(1), Range::point(4), Range::point(7)], 0);
        let tx = Transaction::from_selections(&sel, "x");
        tx.apply(&mut buf).expect("en rango");
        assert_eq!(buf.text(), "axbcdxefgxhij");
        assert_eq!(
            tx.map_selections(&sel).ranges(),
            &[Range::point(2), Range::point(6), Range::point(10)]
        );
    }

    #[test]
    fn transaccion_ida_y_vuelta_aleatoria() {
        let mut rng = Lcg(42);
        let alfabeto: Vec<char> = "abñé😀 \n".chars().collect();
        let mut buf = Buffer::new("ñandú\ncañón 😀");
        for _ in 0..200 {
            let antes = buf.text();
            let len = buf.len_chars();
            let k = rng.below(4);
            let mut cambios = Vec::new();
            let mut cursor = 0;
            for _ in 0..k {
                let start = cursor + rng.below(len - cursor + 1);
                let end = start + rng.below(len - start + 1);
                let n = rng.below(4);
                let text: String = (0..n)
                    .map(|_| alfabeto[rng.below(alfabeto.len())])
                    .collect();
                cambios.push(cambio(start, end, &text));
                cursor = end;
            }
            let tx = Transaction::new(cambios).expect("cambios válidos por construcción");
            let inversa = tx.apply(&mut buf).expect("en rango por construcción");
            inversa.apply(&mut buf).expect("la inversa está en rango");
            assert_eq!(buf.text(), antes);
        }
    }
}
