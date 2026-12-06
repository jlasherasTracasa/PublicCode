// Puntuación difusa de la apertura rápida (Ctrl+P) de Studio. Sin dependencias.

/** Puntuación difusa de `query` como subsecuencia de `text` (sin distinguir mayúsculas). -1 si no encaja. */
export function score(query, text) {
  const q = query.toLowerCase();
  const t = text.toLowerCase();
  let i = 0, p = 0, racha = 0, punt = 0;
  for (const ch of q) {
    const j = t.indexOf(ch, i);
    if (j < 0) return -1;
    racha = j === i ? racha + 1 : 0;
    punt += 1 + racha * 2 + (j === 0 || "/._-".includes(t[j - 1]) ? 3 : 0);
    i = j + 1;
    p = j;
  }
  return punt * 10 - p - (t.length - t.lastIndexOf("/")) / 4 + (t.slice(t.lastIndexOf("/") + 1).startsWith(q) ? 30 : 0);
}
