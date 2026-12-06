// Porcentajes, barras y formato de tokens del banco de agentes de Studio. Puro: sin DOM ni dependencias.

/** Porcentaje entero (0–100) de `part` sobre `total`, redondeado. Con `total` 0 devuelve 0. */
export function rate(part, total) {
  if (total === 0) return 0;
  return Math.round((100 * part) / total);
}

/** Formato corto de tokens: `999`, `12.3k` o `1.2M`. */
export function formatTokens(n) {
  if (n < 1000) return String(n);
  if (n < 1000000) return `${(n / 1000).toFixed(1)}k`;
  return `${(n / 1000000).toFixed(1)}M`;
}

/** Barras horizontales del porcentaje de aceptación a la primera por resumen, con su alto total. */
export function bars(summaries, width, barHeight, gap) {
  const list = summaries.map((s, i) => {
    const value = rate(s.okFirst, s.tasks);
    return {
      label: s.backend,
      value,
      x: 0,
      y: i * (barHeight + gap),
      width: Math.round((width * value) / 100),
      height: barHeight,
    };
  });
  const n = list.length;
  return { bars: list, height: n === 0 ? 0 : n * barHeight + (n - 1) * gap };
}
