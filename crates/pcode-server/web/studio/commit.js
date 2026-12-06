// Cabecera y resumen de archivos de un commit de Studio. Puro: sin imports ni DOM.

/** Suma los archivos de un commit: `{ files, added, deleted }`. Los binarios (`null`) cuentan 0. */
export function totals(files) {
  let added = 0, deleted = 0;
  for (const f of files) {
    added += f.added ?? 0;
    deleted += f.deleted ?? 0;
  }
  return { files: files.length, added, deleted };
}

/** Texto de una fila de archivo: `+3 −1  ruta` o `bin  ruta` si el archivo es binario. */
export function fileRow(f) {
  if (f.added === null) return `bin  ${f.path}`;
  return `+${f.added} −${f.deleted ?? 0}  ${f.path}`;
}

/** Líneas de texto de la cabecera de un commit: sha, autor, fecha, asunto, cuerpo y resumen. `dateText` ya viene formateado. */
export function headerLines(info, dateText) {
  const lines = [
    `commit ${info.sha}`,
    `Autor: ${info.author} <${info.email}>`,
    `Fecha: ${dateText}`,
    "",
    info.subject,
  ];
  if (info.body && info.body.trim() !== "") {
    lines.push("", ...info.body.trimEnd().split("\n"));
  }
  const t = totals(info.files);
  const archivos = t.files === 1 ? "1 archivo" : `${t.files} archivos`;
  lines.push("", `${archivos}, +${t.added} −${t.deleted}`);
  return lines;
}
