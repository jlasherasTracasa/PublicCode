// Parser de diffs unificados y emparejado lado a lado para Studio. Puro: solo datos, sin DOM ni HTML.

/**
 * Parsea un diff unificado en archivos, cada uno con sus líneas de cabecera (`meta`) y sus trozos (`hunks`).
 * Cada línea de un trozo lleva `kind` ("ctx", "add" o "del"), los números antiguo y nuevo, y su texto sin el prefijo.
 */
export function parseUnifiedDiff(text) {
  const lineas = text.split("\n");
  if (lineas.length > 0 && lineas[lineas.length - 1] === "") lineas.pop();

  const archivos = [];
  let archivo = null;
  let trozo = null;
  let antiguo = 0;
  let nuevo = 0;

  for (const linea of lineas) {
    if (linea.startsWith("diff --git ")) {
      archivo = { meta: [linea], hunks: [] };
      archivos.push(archivo);
      trozo = null;
      continue;
    }
    if (linea.startsWith("@@")) {
      if (archivo === null) {
        archivo = { meta: [], hunks: [] };
        archivos.push(archivo);
      }
      const cab = /^@@ -(\d+)(?:,\d+)? \+(\d+)/.exec(linea);
      antiguo = cab ? Number(cab[1]) : 0;
      nuevo = cab ? Number(cab[2]) : 0;
      trozo = { header: linea, lines: [] };
      archivo.hunks.push(trozo);
      continue;
    }
    if (trozo === null) {
      if (archivo === null) {
        archivo = { meta: [], hunks: [] };
        archivos.push(archivo);
      }
      archivo.meta.push(linea);
      continue;
    }
    const prefijo = linea.charAt(0);
    const texto = linea.slice(1);
    if (prefijo === "+") {
      trozo.lines.push({ kind: "add", oldNo: null, newNo: nuevo, text: texto });
      nuevo += 1;
    } else if (prefijo === "-") {
      trozo.lines.push({ kind: "del", oldNo: antiguo, newNo: null, text: texto });
      antiguo += 1;
    } else if (prefijo === "\\") {
      continue;
    } else {
      trozo.lines.push({ kind: "ctx", oldNo: antiguo, newNo: nuevo, text: texto });
      antiguo += 1;
      nuevo += 1;
    }
  }
  return archivos;
}

/**
 * Convierte un trozo en filas `{ left, right }` para dos columnas. El contexto va en ambas; cada grupo de borradas
 * seguido de añadidas se empareja por orden, y el hueco que sobra queda en `null`.
 */
export function sideBySide(hunk) {
  const filas = [];
  const lineas = hunk.lines;
  let i = 0;
  while (i < lineas.length) {
    const l = lineas[i];
    if (l.kind === "ctx") {
      filas.push({ left: l, right: l });
      i += 1;
      continue;
    }
    const borradas = [];
    const anadidas = [];
    while (i < lineas.length && lineas[i].kind === "del") borradas.push(lineas[i++]);
    while (i < lineas.length && lineas[i].kind === "add") anadidas.push(lineas[i++]);
    const n = Math.max(borradas.length, anadidas.length);
    for (let k = 0; k < n; k += 1) {
      filas.push({ left: borradas[k] ?? null, right: anadidas[k] ?? null });
    }
  }
  return filas;
}
