//! Árbol de deshacer con agrupación por tiempo (tarea F13.04).
//!
//! Cada nodo es un estado del texto. Deshacer y rehacer recorren el árbol, así que una rama
//! abandonada no se pierde al escribir de nuevo. Las inserciones seguidas, sin saltos de línea y
//! dentro de [`GROUP_MS`], se agrupan en un solo paso.

use crate::buffer::Buffer;
use crate::selection::{Range, Selections};
use crate::transaction::{Change, Transaction};

/// Milisegundos dentro de los que se agrupan las inserciones seguidas en un solo paso de deshacer.
pub const GROUP_MS: u64 = 500;

/// Un estado del árbol: el nodo 0 es la raíz (estado inicial, sin pasos).
#[derive(Debug, Clone)]
struct Node {
    /// Nodo del que procede este; `None` solo en la raíz.
    parent: Option<usize>,
    /// Nodos hijos, en orden de creación.
    children: Vec<usize>,
    /// Pasos del nodo: cada transacción con su inversa, en orden de aplicación.
    steps: Vec<(Transaction, Transaction)>,
    /// Selecciones antes del primer paso del nodo.
    before: Selections,
    /// Selecciones después del último paso del nodo.
    after: Selections,
    /// Hora (ms) del último paso añadido al nodo.
    last_ms: u64,
}

/// Árbol de deshacer: no se pierde una rama al deshacer y volver a escribir.
#[derive(Debug, Clone)]
pub struct History {
    /// Todos los nodos; el índice 0 es la raíz.
    nodes: Vec<Node>,
    /// Nodo en el que está el texto ahora.
    current: usize,
}

/// `true` si el cambio es una inserción pura sin saltos de línea.
fn is_plain_insertion(change: &Change) -> bool {
    change.start == change.end && !change.text.contains(['\n', '\r'])
}

/// Aplica en orden inverso las inversas de los pasos de `node`; `None` si alguna falla.
fn undo_node(node: &Node, buf: &mut Buffer) -> Option<()> {
    for (_, inverse) in node.steps.iter().rev() {
        inverse.apply(buf).ok()?;
    }
    Some(())
}

/// Aplica en orden las transacciones de los pasos de `node`; `None` si alguna falla.
fn redo_node(node: &Node, buf: &mut Buffer) -> Option<()> {
    for (tx, _) in &node.steps {
        tx.apply(buf).ok()?;
    }
    Some(())
}

impl History {
    /// Crea un historial vacío: solo la raíz, sin nada que deshacer.
    pub fn new() -> History {
        let root = Node {
            parent: None,
            children: Vec::new(),
            steps: Vec::new(),
            before: Selections::single(Range::point(0)),
            after: Selections::single(Range::point(0)),
            last_ms: 0,
        };
        History {
            nodes: vec![root],
            current: 0,
        }
    }

    /// Registra una transacción ya aplicada al buffer, con su inversa y las selecciones antes y después.
    ///
    /// Si la transacción es vacía no hace nada. Si puede agruparse con el nodo actual (ver
    /// [`GROUP_MS`]), añade el paso a ese nodo; si no, crea un hijo y pasa a él.
    pub fn commit(
        &mut self,
        tx: Transaction,
        inverse: Transaction,
        before: Selections,
        after: Selections,
        now_ms: u64,
    ) {
        if tx.is_empty() {
            return;
        }
        if self.can_group(&tx, now_ms) {
            let node = &mut self.nodes[self.current];
            node.steps.push((tx, inverse));
            node.after = after;
            node.last_ms = now_ms;
            return;
        }
        let parent = self.current;
        let id = self.nodes.len();
        self.nodes.push(Node {
            parent: Some(parent),
            children: Vec::new(),
            steps: vec![(tx, inverse)],
            before,
            after,
            last_ms: now_ms,
        });
        self.nodes[parent].children.push(id);
        self.current = id;
    }

    /// Deshace el nodo actual y devuelve sus selecciones de antes; `None` si está en la raíz o falla.
    pub fn undo(&mut self, buf: &mut Buffer) -> Option<Selections> {
        if self.current == 0 {
            return None;
        }
        let node = &self.nodes[self.current];
        undo_node(node, buf)?;
        let before = node.before.clone();
        self.current = node.parent?;
        Some(before)
    }

    /// Rehace hacia el último hijo creado y devuelve sus selecciones de después; `None` si no hay hijos o falla.
    pub fn redo(&mut self, buf: &mut Buffer) -> Option<Selections> {
        let child = *self.nodes[self.current].children.last()?;
        redo_node(&self.nodes[child], buf)?;
        self.current = child;
        Some(self.nodes[child].after.clone())
    }

    /// Salta al nodo `node` deshaciendo hasta el antepasado común y rehaciendo el camino hasta él.
    ///
    /// Devuelve las selecciones del último paso: las de `after` de `node` si se rehizo algo, o las de
    /// `before` del último nodo deshecho si `node` es antepasado del actual. `None` si `node` no existe
    /// o si falla una aplicación (en ese caso el nodo actual queda en el último nodo completado).
    pub fn jump_to(&mut self, node: usize, buf: &mut Buffer) -> Option<Selections> {
        if node >= self.nodes.len() {
            return None;
        }
        let from_current = self.path_to_root(self.current);
        let to_target = self.path_to_root(node);
        let common = from_current
            .iter()
            .copied()
            .find(|n| to_target.contains(n))
            .unwrap_or(0);

        let mut last_undone_before = None;
        while self.current != common {
            let undone = self.current;
            undo_node(&self.nodes[undone], buf)?;
            last_undone_before = Some(self.nodes[undone].before.clone());
            self.current = self.nodes[undone].parent?;
        }

        // Nodos a rehacer, de la raíz hacia el destino (sin el antepasado común).
        let down: Vec<usize> = to_target
            .iter()
            .take_while(|&&n| n != common)
            .copied()
            .collect();
        for &id in down.iter().rev() {
            redo_node(&self.nodes[id], buf)?;
            self.current = id;
        }

        match last_undone_before {
            Some(before) if down.is_empty() => Some(before),
            _ => Some(self.nodes[node].after.clone()),
        }
    }

    /// `true` si hay algún paso que deshacer (el nodo actual no es la raíz).
    pub fn can_undo(&self) -> bool {
        self.current != 0
    }

    /// `true` si el nodo actual tiene algún hijo al que rehacer.
    pub fn can_redo(&self) -> bool {
        !self.nodes[self.current].children.is_empty()
    }

    /// Índice del nodo en el que está el texto ahora.
    pub fn current(&self) -> usize {
        self.current
    }

    /// Número de pasos registrados, sin contar la raíz.
    pub fn len(&self) -> usize {
        self.nodes.len() - 1
    }

    /// `true` si no hay ningún paso registrado.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `true` si `tx` puede añadirse como paso al nodo actual en vez de abrir uno nuevo.
    fn can_group(&self, tx: &Transaction, now_ms: u64) -> bool {
        if self.current == 0 {
            return false;
        }
        let node = &self.nodes[self.current];
        now_ms.saturating_sub(node.last_ms) < GROUP_MS
            && node.children.is_empty()
            && tx.changes().iter().all(is_plain_insertion)
            && node
                .steps
                .iter()
                .all(|(step, _)| step.changes().iter().all(is_plain_insertion))
    }

    /// Ids desde `node` hasta la raíz, ambos incluidos.
    fn path_to_root(&self, node: usize) -> Vec<usize> {
        let mut path = vec![node];
        let mut cursor = node;
        while let Some(parent) = self.nodes[cursor].parent {
            path.push(parent);
            cursor = parent;
        }
        path
    }
}

impl Default for History {
    /// Igual que [`History::new`].
    fn default() -> History {
        History::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Aplica `tx` al buffer y la registra en `h` con selecciones de un solo cursor.
    fn edit(
        h: &mut History,
        buf: &mut Buffer,
        tx: Transaction,
        before: usize,
        after: usize,
        now_ms: u64,
    ) {
        let inverse = tx.apply(buf).expect("en rango");
        h.commit(
            tx,
            inverse,
            Selections::single(Range::point(before)),
            Selections::single(Range::point(after)),
            now_ms,
        );
    }

    #[test]
    fn historial_deshacer_y_rehacer() {
        let mut buf = Buffer::new("");
        let mut h = History::new();
        edit(&mut h, &mut buf, Transaction::insert(0, "a"), 0, 1, 0);
        edit(&mut h, &mut buf, Transaction::insert(1, "b"), 1, 2, 1000);
        assert_eq!(buf.text(), "ab");

        h.undo(&mut buf).expect("hay pasos");
        h.undo(&mut buf).expect("hay pasos");
        assert_eq!(buf.text(), "");

        h.redo(&mut buf).expect("hay hijos");
        h.redo(&mut buf).expect("hay hijos");
        assert_eq!(buf.text(), "ab");
    }

    #[test]
    fn historial_agrupa_letras_seguidas() {
        let mut buf = Buffer::new("");
        let mut h = History::new();
        edit(&mut h, &mut buf, Transaction::insert(0, "h"), 0, 1, 0);
        edit(&mut h, &mut buf, Transaction::insert(1, "o"), 1, 2, 100);
        edit(&mut h, &mut buf, Transaction::insert(2, "l"), 2, 3, 200);
        edit(&mut h, &mut buf, Transaction::insert(3, "a"), 3, 4, 300);
        assert_eq!(buf.text(), "hola");

        h.undo(&mut buf).expect("hay pasos");
        assert_eq!(buf.text(), "");
        assert!(!h.can_undo());
    }

    #[test]
    fn historial_no_agrupa_saltos_de_linea_ni_borrados() {
        let mut buf = Buffer::new("");
        let mut h = History::new();
        edit(&mut h, &mut buf, Transaction::insert(0, "a"), 0, 1, 0);
        edit(&mut h, &mut buf, Transaction::insert(1, "\n"), 1, 2, 100);
        assert_eq!(buf.text(), "a\n");
        h.undo(&mut buf).expect("hay pasos");
        assert_eq!(buf.text(), "a");

        let mut buf = Buffer::new("");
        let mut h = History::new();
        edit(&mut h, &mut buf, Transaction::insert(0, "x"), 0, 1, 0);
        edit(&mut h, &mut buf, Transaction::delete(0, 1), 1, 0, 100);
        assert_eq!(buf.text(), "");
        h.undo(&mut buf).expect("hay pasos");
        assert_eq!(buf.text(), "x");
    }

    #[test]
    fn historial_rama_conservada() {
        let mut buf = Buffer::new("");
        let mut h = History::new();
        edit(&mut h, &mut buf, Transaction::insert(0, "A"), 0, 1, 0);
        let nodo_a = h.current();
        h.undo(&mut buf).expect("hay pasos");
        edit(&mut h, &mut buf, Transaction::insert(0, "B"), 0, 1, 5000);
        assert_eq!(buf.text(), "B");

        h.jump_to(nodo_a, &mut buf).expect("el nodo existe");
        assert_eq!(buf.text(), "A");
    }

    #[test]
    fn historial_devuelve_selecciones() {
        let mut buf = Buffer::new("");
        let mut h = History::new();
        edit(&mut h, &mut buf, Transaction::insert(0, "a"), 0, 1, 0);
        edit(&mut h, &mut buf, Transaction::insert(1, "b"), 1, 2, 2000);

        let antes = h.undo(&mut buf).expect("hay pasos");
        assert_eq!(antes, Selections::single(Range::point(1)));
        let despues = h.redo(&mut buf).expect("hay hijos");
        assert_eq!(despues, Selections::single(Range::point(2)));
    }

    #[test]
    fn historial_raiz_sin_deshacer() {
        let mut buf = Buffer::new("");
        let mut h = History::new();
        assert!(h.undo(&mut buf).is_none());
        assert!(h.redo(&mut buf).is_none());
        assert!(!h.can_undo());
        assert!(!h.can_redo());
        assert!(h.is_empty());
    }
}
