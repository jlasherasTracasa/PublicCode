// Plegado de bloques de Studio: rangos por sangría y proyección del texto visible. Sin dependencias.

/** Ancho en columnas de la sangría de `line` (espacio = 1, tabulador hasta el múltiplo de `tabSize`). -1 si la línea está en blanco. */
function sangria(line, tabSize) {
  if (/^[ \t]*$/.test(line)) return -1;
  let col = 0;
  for (const ch of line) {
    if (ch === " ") col += 1;
    else if (ch === "\t") col = (Math.floor(col / tabSize) + 1) * tabSize;
    else break;
  }
  return col;
}

/** Rangos plegables por sangría: [{ start, end }] (líneas desde 0), ordenados por `start`. */
export function foldRanges(text, tabSize = 4) {
  const lineas = text.split("\n");
  const ind = lineas.map((l) => sangria(l, tabSize));
  const noBlancas = [];
  ind.forEach((v, i) => { if (v >= 0) noBlancas.push(i); });
  const ultima = noBlancas.length ? noBlancas[noBlancas.length - 1] : -1;
  const rangos = [];
  for (let k = 0; k < noBlancas.length; k++) {
    const i = noBlancas[k];
    if (k + 1 >= noBlancas.length || ind[noBlancas[k + 1]] <= ind[i]) continue;
    // Primera no en blanco posterior con sangría menor o igual; si no hay, la última del texto.
    let fin = ultima;
    for (let m = k + 1; m < noBlancas.length; m++) {
      if (ind[noBlancas[m]] <= ind[i]) {
        fin = noBlancas[m - 1];
        break;
      }
    }
    rangos.push({ start: i, end: fin });
  }
  return rangos;
}

/** Texto sin las líneas ocultas de los rangos plegados: { shown: string, lines: number[] }. */
export function project(text, ranges, folded) {
  const pliegues = new Set(folded);
  const ocultas = new Set();
  for (const r of ranges) {
    if (!pliegues.has(r.start)) continue;
    for (let i = r.start + 1; i <= r.end; i++) ocultas.add(i);
  }
  const lineas = text.split("\n");
  const lines = [];
  for (let i = 0; i < lineas.length; i++) {
    if (!ocultas.has(i)) lines.push(i);
  }
  return { shown: lines.map((i) => lineas[i]).join("\n"), lines };
}

/** Inicios (índice de carácter) de cada línea de `text`, y de cada línea de `shown` según `lines`. */
function inicios(text, lines) {
  const lineas = text.split("\n");
  const real = [];
  let p = 0;
  for (const l of lineas) {
    real.push(p);
    p += l.length + 1;
  }
  const mostrado = [];
  let q = 0;
  for (const i of lines) {
    mostrado.push(q);
    q += lineas[i].length + 1;
  }
  return { lineas, real, mostrado };
}

/** Posición en `shown` → posición en el texto real. */
export function toRealOffset(text, lines, shownOffset) {
  const { lineas, real, mostrado } = inicios(text, lines);
  let k = 0;
  for (let m = 0; m < mostrado.length; m++) {
    if (mostrado[m] <= shownOffset) k = m;
  }
  const col = shownOffset - mostrado[k];
  return real[lines[k]] + col;
}

/** Posición en el texto real → posición en `shown`. */
export function toShownOffset(text, lines, realOffset) {
  const { lineas, real, mostrado } = inicios(text, lines);
  let li = 0;
  for (let i = 0; i < real.length; i++) {
    if (real[i] <= realOffset) li = i;
  }
  const col = realOffset - real[li];
  const k = lines.indexOf(li);
  if (k >= 0) return mostrado[k] + col;
  // Línea oculta: final de la línea visible anterior (la cabecera del pliegue).
  let prev = -1;
  for (let m = 0; m < lines.length; m++) {
    if (lines[m] < li) prev = m;
  }
  if (prev < 0) return 0;
  return mostrado[prev] + lineas[lines[prev]].length;
}

/** Rango más interno que contiene `line`, o null. */
export function rangeAt(ranges, line) {
  let mejor = null;
  for (const r of ranges) {
    if (r.start <= line && line <= r.end && (mejor === null || r.start > mejor.start)) mejor = r;
  }
  return mejor;
}
