// Minimapa de Studio: filas, zona visible y clic en línea. Módulo puro: sin DOM, solo números y cadenas.

const TAB = 4;

/** Columna siguiente tras escribir `ch` en la columna `col` (tabulador = hasta el siguiente múltiplo de 4). */
function avance(col, ch) {
  return ch === "\t" ? col + TAB - (col % TAB) : col + 1;
}

/** Ancho de una línea: sangría (espacios iniciales) y largo sin los espacios finales. Línea en blanco: 0 y 0. */
function medir(linea) {
  let col = 0, sangria = -1, fin = 0;
  for (const ch of linea) {
    const antes = col;
    col = avance(col, ch);
    if (ch !== " " && ch !== "\t") {
      if (sangria < 0) sangria = antes;
      fin = col;
    }
  }
  return { indent: Math.max(sangria, 0), length: fin };
}

/** Filas del minimapa: [{ indent, length }], como mucho `maxRows`. */
export function rows(text, maxRows) {
  const lineas = text.split("\n");
  const total = lineas.length;
  if (total <= maxRows) return lineas.map(medir);
  const out = [];
  for (let i = 0; i < maxRows; i++) out.push(medir(lineas[Math.floor((i * total) / maxRows)]));
  return out;
}

/** Alto que ocupa el dibujo dentro del minimapa. */
export function usedHeight(totalLines, mapHeight) {
  return Math.min(mapHeight, totalLines * 3);
}

/** Rectángulo de la zona visible: { top, height }. */
export function viewport(scrollTop, clientHeight, totalLines, lineHeight, used) {
  const alto = totalLines * lineHeight || 1;
  const height = Math.max(8, (used * clientHeight) / alto);
  if (height > used) return { top: 0, height: used };
  const top = Math.min(Math.max((used * scrollTop) / alto, 0), used - height);
  return { top, height };
}

/** Línea (desde 1) que corresponde a un clic en la coordenada `y`. */
export function lineAt(y, used, totalLines) {
  if (!(used > 0)) return 1;
  const n = Math.floor((y / used) * totalLines) + 1;
  return Math.max(1, Math.min(n, totalLines));
}
