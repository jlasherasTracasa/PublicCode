// Pestañas de Studio: mover, fijar y cerrar varias. Módulo puro, sin dependencias ni DOM.
// Las pestañas son objetos con `id` y, si están fijadas, `pinned: true`. Las fijadas van delante.

/** Mueve la pestaña de `from` a `to` respetando que las fijadas van delante. */
export function move(tabs, from, to) {
  const n = tabs.length;
  if (!Number.isInteger(from) || !Number.isInteger(to) || from < 0 || from >= n || to < 0 || to >= n || from === to) {
    return tabs.slice();
  }
  const npin = tabs.filter((t) => t.pinned).length;
  const [min, max] = tabs[from].pinned ? [0, npin - 1] : [npin, n - 1];
  const dest = Math.min(Math.max(to, min), max);
  const copia = tabs.slice();
  const [pestana] = copia.splice(from, 1);
  copia.splice(dest, 0, pestana);
  return copia;
}

/** Fija o suelta la pestaña `id` y la recoloca. */
export function togglePin(tabs, id) {
  const i = tabs.findIndex((t) => t.id === id);
  if (i < 0) return tabs.slice();
  const pestana = tabs[i];
  const resto = tabs.filter((_, k) => k !== i);
  pestana.pinned = !pestana.pinned;
  const npin = resto.filter((t) => t.pinned).length;
  resto.splice(npin, 0, pestana);
  return resto;
}

/** Ids que se cierran con «Cerrar las demás». */
export function closeOthers(tabs, id) {
  return tabs.filter((t) => t.id !== id && !t.pinned).map((t) => t.id);
}

/** Ids que se cierran con «Cerrar las de la derecha». */
export function closeRight(tabs, id) {
  const i = tabs.findIndex((t) => t.id === id);
  if (i < 0) return [];
  return tabs.slice(i + 1).filter((t) => !t.pinned).map((t) => t.id);
}
