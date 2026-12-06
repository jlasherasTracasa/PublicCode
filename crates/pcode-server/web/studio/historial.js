// Texto del blame y fechas relativas del historial git de Studio. Puro: sin DOM ni reloj propio.

/** Tiempo transcurrido en español entre `sec` y `nowSec` (ambos en segundos Unix), p. ej. "hace 3 días". */
export function ago(sec, nowSec) {
  const d = nowSec - sec;
  if (d < 60) return "ahora";
  if (d < 3600) return `hace ${Math.floor(d / 60)} min`;
  if (d < 86400) return `hace ${Math.floor(d / 3600)} h`;
  const dias = Math.floor(d / 86400);
  if (d < 30 * 86400) return dias === 1 ? "hace 1 día" : `hace ${dias} días`;
  const meses = Math.floor(d / (30 * 86400));
  if (d < 365 * 86400) return meses === 1 ? "hace 1 mes" : `hace ${meses} meses`;
  const anios = Math.floor(d / (365 * 86400));
  return anios === 1 ? "hace 1 año" : `hace ${anios} años`;
}

/** Elemento del blame cuyo número de línea (desde 1) es `line`, o `null` si no existe. */
export function blameLine(blame, line) {
  return blame.find((b) => b.line === line) ?? null;
}

/** Texto al final de la línea: "<autor>, <hace…> · <resumen>", o "" si `b` es `null`. */
export function annotation(b, nowSec) {
  if (b === null) return "";
  if (b.author === "") return "Sin confirmar todavía";
  const resumen = b.summary.length > 60 ? `${b.summary.slice(0, 60)}…` : b.summary;
  return `${b.author}, ${ago(b.time, nowSec)} · ${resumen}`;
}
