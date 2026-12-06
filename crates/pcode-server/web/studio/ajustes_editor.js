// Ajustes del editor de Studio: valores válidos, unidad de sangría y limpieza al guardar. Sin dependencias.

/** Ajustes por defecto del editor. */
export const DEFAULTS = { fontSize: 13.5, tabSize: 4, insertSpaces: true, trimTrailingWhitespace: false, insertFinalNewline: false };

const BOOLEANOS = ["insertSpaces", "trimTrailingWhitespace", "insertFinalNewline"];

/** Ajustes válidos a partir de cualquier valor. */
export function normalize(raw) {
  const r = typeof raw === "object" && raw !== null ? raw : {};
  const out = {};
  const tamanio = typeof r.fontSize === "number" && Number.isFinite(r.fontSize) ? r.fontSize : DEFAULTS.fontSize;
  out.fontSize = Math.round(Math.min(16, Math.max(11, tamanio)) * 2) / 2;
  const sangria = typeof r.tabSize === "number" && Number.isFinite(r.tabSize) ? r.tabSize : DEFAULTS.tabSize;
  out.tabSize = Math.min(8, Math.max(1, Math.trunc(sangria)));
  for (const k of BOOLEANOS) {
    out[k] = typeof r[k] === "boolean" ? r[k] : DEFAULTS[k];
  }
  return out;
}

/** `base` con lo que defina `override`. */
export function merge(base, override) {
  const o = typeof override === "object" && override !== null ? override : {};
  const copia = { ...base };
  for (const k of Object.keys(DEFAULTS)) {
    if (o[k] !== undefined) copia[k] = o[k];
  }
  return normalize(copia);
}

/** Texto que inserta la tecla Tab. */
export function indentUnit(s) {
  return !s.insertSpaces ? "\t" : " ".repeat(s.tabSize);
}

/** Expresión regular (gm) de lo que quita Mayús+Tab al principio de cada línea. */
export function dedentPattern(s) {
  return new RegExp(`^(?:\\t| {1,${s.tabSize}})`, "gm");
}

/** Texto tal como debe guardarse. */
export function onSave(text, s) {
  let t = text;
  if (s.trimTrailingWhitespace) t = t.replace(/[ \t]+$/gm, "");
  if (s.insertFinalNewline && t !== "" && !t.endsWith("\n")) t += "\n";
  return t;
}
