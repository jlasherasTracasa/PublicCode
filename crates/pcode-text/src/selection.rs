//! Cursores y selecciones múltiples (tarea F13.02).
//!
//! Selecciones puras sobre índices de carácter (no usan `Buffer`): un [Selections]
//! siempre tiene al menos un rango y está normalizado: ordenado por `start` y
//! sin solapes. Uno de los rangos es el **principal** (el cursor activo).

/// Selección: `anchor` es donde empezó y `head` donde está el cursor (índices de carácter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    /// Extremo fijo: donde empezó la selección.
    pub anchor: usize,
    /// Extremo móvil: donde está el cursor.
    pub head: usize,
}

impl Range {
    /// Crea una selección entre `anchor` y `head` (sin ordenar: el anchor puede estar después del head).
    pub fn new(anchor: usize, head: usize) -> Range {
        Range { anchor, head }
    }

    /// Selección de un solo carácter: cursor en `at` sin selección.
    pub fn point(at: usize) -> Range {
        Range::new(at, at)
    }

    /// Inicio de la selección (mínimo entre `anchor` y `head`).
    pub fn start(&self) -> usize {
        self.anchor.min(self.head)
    }

    /// Fin de la selección (máximo entre `anchor` y `head`).
    pub fn end(&self) -> usize {
        self.anchor.max(self.head)
    }

    /// `true` si no hay texto seleccionado (cursor sobre un solo carácter).
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
}

/// Varios cursores o selecciones, ordenados y sin solapes; uno es el principal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selections {
    ranges: Vec<Range>,
    primary: usize,
}

impl Selections {
    /// Crear una selección con un único rango, principal.
    pub fn single(range: Range) -> Selections {
        Selections::new(vec![range], 0)
    }

    /// Crear una selección a partir de `ranges` y el índice principal (recortado al último si sale de rango).
    pub fn new(ranges: Vec<Range>, primary: usize) -> Selections {
        let mut s = Selections { ranges, primary };
        s.normalize();
        s
    }

    /// Todos los rangos, ordenados por `start` y sin solapes.
    pub fn ranges(&self) -> &[Range] {
        &self.ranges
    }

    /// El rango principal.
    pub fn primary(&self) -> Range {
        self.ranges[self.primary]
    }

    /// Índice del rango principal dentro de [`Selections::ranges`].
    pub fn primary_index(&self) -> usize {
        self.primary
    }

    /// Añadir un rango como nuevo principal y normalizar.
    pub fn push(&mut self, range: Range) {
        self.ranges.push(range);
        self.primary = self.ranges.len() - 1;
        self.normalize();
    }

    /// Aplicar `f` a cada rango y normalizar el resultado (el principal sigue a su rango).
    pub fn map<F: FnMut(Range) -> Range>(&self, mut f: F) -> Selections {
        let ranges: Vec<Range> = self.ranges.iter().map(|r| f(*r)).collect();
        Selections::new(ranges, self.primary)
    }

    /// Recortar `anchor` y `head` de cada rango a `len` y normalizar.
    pub fn clamp(&mut self, len: usize) {
        for r in &mut self.ranges {
            r.anchor = r.anchor.min(len);
            r.head = r.head.min(len);
        }
        self.normalize();
    }

    /// Ordenar por `start`, fusionar solapes y actualizar el índice principal.
    ///
    /// Dos rangos consecutivos `a` y `b` se fusionan si `b.start() < a.end()` o
    /// `b.start() == a.start()`; el fusionado cubre `min(start)..max(end)` y conserva
    /// la dirección de `a`. Los que solo se tocan (`a.end() == b.start()` con `a`
    /// no vacío) no se fusionan.
    fn normalize(&mut self) {
        if self.ranges.is_empty() {
            self.ranges = vec![Range::point(0)];
            self.primary = 0;
            return;
        }
        let primary = self.primary.min(self.ranges.len() - 1);
        let mut idx: Vec<usize> = (0..self.ranges.len()).collect();
        idx.sort_by_key(|&i| self.ranges[i].start());
        let mut out: Vec<Range> = Vec::new();
        for i in idx {
            let r = self.ranges[i];
            if let Some(last) = out.last_mut()
                && (r.start() < last.end() || r.start() == last.start())
            {
                let start = last.start().min(r.start());
                let end = last.end().max(r.end());
                // Conserva la dirección de `last`: si va de adelante hacia atrás,
                // el fusionado también va de adelante hacia atrás.
                let merged = if last.anchor <= last.head {
                    Range::new(start, end)
                } else {
                    Range::new(end, start)
                };
                *last = merged;
                if i == primary {
                    self.primary = out.len() - 1;
                }
                continue;
            }
            out.push(r);
            if i == primary {
                self.primary = out.len() - 1;
            }
        }
        self.ranges = out;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seleccion_punto_vacio() {
        let r = Range::point(3);
        assert!(r.is_empty());
        assert_eq!(r.start(), 3);
        assert_eq!(r.end(), 3);
    }

    #[test]
    fn seleccion_normaliza_ordena_y_fusiona() {
        let s = Selections::new(
            vec![
                Range::new(8, 10),
                Range::new(0, 2),
                Range::new(1, 4),
                Range::point(5),
                Range::point(5),
            ],
            0,
        );
        assert_eq!(
            s.ranges(),
            &[Range::new(0, 4), Range::point(5), Range::new(8, 10)]
        );
        // 0..2 y 2..4 solo se tocan: no se fusionan.
        let t = Selections::new(vec![Range::new(0, 2), Range::new(2, 4)], 0);
        assert_eq!(t.ranges(), &[Range::new(0, 2), Range::new(2, 4)]);
    }

    #[test]
    fn seleccion_principal_sigue_a_la_fusion() {
        // La principal (0..2) se fusiona con 1..4 en 0..4; debe seguir siendo ese rango.
        let s = Selections::new(
            vec![Range::new(8, 10), Range::new(0, 2), Range::new(1, 4)],
            1,
        );
        assert_eq!(s.ranges(), &[Range::new(0, 4), Range::new(8, 10)]);
        assert_eq!(s.primary_index(), 0);
        assert_eq!(s.primary(), Range::new(0, 4));
    }

    #[test]
    fn seleccion_push_es_principal() {
        let mut s = Selections::single(Range::new(0, 2));
        s.push(Range::new(10, 12));
        assert_eq!(s.ranges(), &[Range::new(0, 2), Range::new(10, 12)]);
        assert_eq!(s.primary_index(), 1);
        assert_eq!(s.primary(), Range::new(10, 12));
    }

    #[test]
    fn seleccion_map_y_clamp() {
        let s = Selections::new(vec![Range::new(3, 5), Range::new(5, 7)], 1);
        // map desplaza +2: [5..7, 7..9]; clamp(5) recorta ambos a 5..5 y los fusiona.
        let mut m = s.map(|r| Range::new(r.anchor + 2, r.head + 2));
        assert_eq!(m.ranges(), &[Range::new(5, 7), Range::new(7, 9)]);
        m.clamp(5);
        assert_eq!(m.ranges(), &[Range::point(5)]);
        assert_eq!(m.primary_index(), 0);
    }

    #[test]
    fn seleccion_vacia_es_punto_cero() {
        let s = Selections::new(vec![], 7);
        assert_eq!(s.ranges(), &[Range::point(0)]);
        assert_eq!(s.primary_index(), 0);
    }

    #[test]
    fn seleccion_conserva_direccion() {
        // Rango hacia atrás (anchor > head): fusionado con otro conserva la dirección.
        let s = Selections::new(vec![Range::new(10, 2), Range::new(5, 8)], 0);
        assert_eq!(s.ranges(), &[Range::new(10, 2)]);
        assert!(s.primary().anchor > s.primary().head);
    }
}
