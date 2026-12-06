// Movimiento del foco con el teclado en Studio (zonas, árboles y pestañas). Sin dependencias ni DOM.

/** Zona siguiente (dir = 1) o anterior (dir = -1) a `current`. */
export function nextZone(zones, current, dir) {
  const n = zones.length;
  if (n === 0) return null;
  const idx = zones.indexOf(current);
  if (idx < 0) return dir === 1 ? zones[0] : zones[n - 1];
  return zones[(idx + dir + n) % n];
}

/** Movimiento con el teclado en un árbol: { index, action: null | "expand" | "collapse" } o null. */
export function treeMove(items, index, key) {
  const n = items.length;
  if (n === 0) return null;
  const stay = { index, action: null };
  const node = items[index];
  switch (key) {
    case "ArrowDown":
      return { index: Math.min(index + 1, n - 1), action: null };
    case "ArrowUp":
      return { index: Math.max(index - 1, 0), action: null };
    case "Home":
      return { index: 0, action: null };
    case "End":
      return { index: n - 1, action: null };
    case "ArrowRight":
      if (node.expanded === false) return { index, action: "expand" };
      if (node.expanded === true && index + 1 < n && items[index + 1].level > node.level) {
        return { index: index + 1, action: null };
      }
      return stay;
    case "ArrowLeft":
      if (node.expanded === true) return { index, action: "collapse" };
      for (let i = index - 1; i >= 0; i--) {
        if (items[i].level < node.level) return { index: i, action: null };
      }
      return stay;
    default:
      return null;
  }
}

/** Índice de la pestaña a la que lleva la tecla, o null. */
export function tabMove(count, index, key) {
  if (count === 0) return null;
  switch (key) {
    case "ArrowRight":
      return (index + 1) % count;
    case "ArrowLeft":
      return (index - 1 + count) % count;
    case "Home":
      return 0;
    case "End":
      return count - 1;
    default:
      return null;
  }
}
