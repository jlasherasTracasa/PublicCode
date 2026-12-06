// Opciones del selector de ramas y resumen de pull/push de Studio. Puro: sin DOM ni dependencias.

/** Opciones del selector de ramas: primero la rama actual y después el resto por nombre. `label` indica la remota o si no está publicada. */
export function options(branches) {
  const ordenadas = [...branches].sort((a, b) => {
    if (a.current !== b.current) return a.current ? -1 : 1;
    return a.name < b.name ? -1 : a.name > b.name ? 1 : 0;
  });
  return ordenadas.map((b) => {
    let label = b.name;
    if (b.upstream) label += " ↑ " + b.upstream;
    else if (b.upstream == null) label += " (sin publicar)";
    return { value: b.name, label, current: b.current };
  });
}

/** Última línea no vacía de la salida de `git pull` o `git push`, sin espacios y recortada a 120 caracteres; "Hecho" si está vacía. */
export function syncSummary(text) {
  const lineas = String(text).split("\n").map((l) => l.trim()).filter((l) => l !== "");
  if (lineas.length === 0) return "Hecho";
  const ultima = lineas[lineas.length - 1];
  return ultima.length > 120 ? ultima.slice(0, 119) + "…" : ultima;
}
