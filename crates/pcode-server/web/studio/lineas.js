// Acciones de línea del editor de Studio (mover, duplicar y comentar). Sin dependencias.

const PREFIJOS = new Map([
  ["rust", "//"], ["js", "//"], ["go", "//"], ["java", "//"], ["c", "//"],
  ["py", "#"], ["sh", "#"], ["toml", "#"],
  ["sql", "--"],
]);

/** Recorta un desplazamiento al rango válido del texto. */
function acotar(text, x) {
  return Math.max(0, Math.min(text.length, Math.floor(x)));
}

/** Índice de línea que contiene el desplazamiento `off`, dados los inicios de línea. */
function lineaDe(starts, off) {
  let i = 0;
  while (i + 1 < starts.length && starts[i + 1] <= off) i++;
  return i;
}

/** Líneas afectadas por la selección [a, b]: de la línea de a a la de b (sin la última si b está al principio). */
function rango(text, a, b) {
  const lo = acotar(text, Math.min(a, b));
  const hi = acotar(text, Math.max(a, b));
  const starts = [0];
  for (let i = 0; i < text.length; i++) {
    if (text[i] === "\n") starts.push(i + 1);
  }
  const la = lineaDe(starts, lo);
  let lb = lineaDe(starts, hi);
  if (hi > lo && lb > la && hi === starts[lb]) lb -= 1;
  return { lines: text.split("\n"), starts, la, lb, lo, hi };
}

/** Mueve las líneas de la selección una posición arriba (dir = -1) o abajo (dir = 1). */
export function moveLines(text, a, b, dir) {
  const { lines, la, lb, lo, hi } = rango(text, a, b);
  let nuevo;
  let delta;
  if (dir < 0) {
    if (la === 0) return null;
    const salto = lines[la - 1];
    nuevo = [...lines.slice(0, la - 1), ...lines.slice(la, lb + 1), salto, ...lines.slice(lb + 1)];
    delta = -(salto.length + 1);
  } else {
    if (lb === lines.length - 1) return null;
    const salto = lines[lb + 1];
    nuevo = [...lines.slice(0, la), salto, ...lines.slice(la, lb + 1), ...lines.slice(lb + 2)];
    delta = salto.length + 1;
  }
  return { text: nuevo.join("\n"), a: lo + delta, b: hi + delta };
}

/** Duplica las líneas de la selección debajo. */
export function duplicateLines(text, a, b) {
  const { lines, la, lb, lo, hi } = rango(text, a, b);
  const bloque = lines.slice(la, lb + 1);
  const nuevo = [...lines.slice(0, lb + 1), ...bloque, ...lines.slice(lb + 1)];
  const delta = bloque.join("\n").length + 1;
  return { text: nuevo.join("\n"), a: lo + delta, b: hi + delta };
}

/** Prefijo de comentario de línea del lenguaje, o null. */
export function commentPrefix(lang) {
  return PREFIJOS.get(lang) ?? null;
}

/** Comenta o descomenta las líneas de la selección. */
export function toggleComment(text, a, b, prefix) {
  const { lines, starts, la, lb } = rango(text, a, b);
  const bloque = lines.slice(la, lb + 1);
  const conTexto = bloque.filter((l) => /\S/.test(l));
  if (conTexto.length === 0) return null;
  const sangriaDe = (l) => l.match(/^[ \t]*/)[0];
  const todas = conTexto.every((l) => l.slice(sangriaDe(l).length).startsWith(prefix));
  let nuevoBloque;
  if (todas) {
    nuevoBloque = bloque.map((l) => {
      if (!/\S/.test(l)) return l;
      const sangria = sangriaDe(l);
      let resto = l.slice(sangria.length).slice(prefix.length);
      if (resto.startsWith(" ")) resto = resto.slice(1);
      return sangria + resto;
    });
  } else {
    const col = Math.min(...conTexto.map((l) => sangriaDe(l).length));
    nuevoBloque = bloque.map((l) => {
      if (!/\S/.test(l)) return l;
      return l.slice(0, col) + prefix + " " + l.slice(col);
    });
  }
  const nuevo = [...lines.slice(0, la), ...nuevoBloque, ...lines.slice(lb + 1)];
  const inicio = starts[la];
  return { text: nuevo.join("\n"), a: inicio, b: inicio + nuevoBloque.join("\n").length };
}
