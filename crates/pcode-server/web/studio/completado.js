// Completado de Studio (prefijo, filtro e inserción) como funciones puras. Sin dependencias.

/** Máximo de sugerencias que devuelve `filter`. */
const MAX_ITEMS = 50;

/** Caracteres que forman parte de una palabra: letras ASCII, dígitos, `_`, `$` y letras latinas acentuadas. */
const PALABRA = /[A-Za-z0-9_$À-ɏ]/;

/** Lenguajes con comentario de línea `//`. */
const LENGUAJES_SLASH = ["rust", "js", "go", "java", "c"];

/** Lenguajes con comentario de línea `#`. */
const LENGUAJES_ALMOHADILLA = ["py", "sh", "toml"];

/** Prefijo (palabra que termina justo antes de `pos`) y su índice de inicio. Sin palabra: texto vacío en `pos`. */
export function prefix(text, pos) {
  let start = pos;
  while (start > 0 && PALABRA.test(text[start - 1])) start--;
  return { text: text.slice(start, pos), start };
}

/** Items cuyo `label` empieza por `pref` sin distinguir mayúsculas; primero los que respetan mayúsculas. Máximo 50. No modifica `items`. */
export function filter(items, pref) {
  if (pref === "") return items.slice(0, MAX_ITEMS);
  const minPref = pref.toLowerCase();
  const coinciden = items.filter((it) => it.label.toLowerCase().startsWith(minPref));
  const exactas = coinciden.filter((it) => it.label.startsWith(pref));
  const resto = coinciden.filter((it) => !it.label.startsWith(pref));
  return [...exactas, ...resto].slice(0, MAX_ITEMS);
}

/** Inserta `item.insertText` en `text`. Con `replaceStart`/`replaceEnd` (columnas de la línea del cursor) sustituye ese tramo; si no, sustituye el prefijo. `cursor` queda tras lo insertado. */
export function apply(text, pos, item) {
  if (item.replaceStart != null && item.replaceEnd != null) {
    const inicioLinea = pos > 0 ? text.lastIndexOf("\n", pos - 1) + 1 : 0;
    const desde = inicioLinea + item.replaceStart;
    const hasta = inicioLinea + item.replaceEnd;
    return {
      text: text.slice(0, desde) + item.insertText + text.slice(hasta),
      cursor: desde + item.insertText.length,
    };
  }
  const { start } = prefix(text, pos);
  return {
    text: text.slice(0, start) + item.insertText + text.slice(pos),
    cursor: start + item.insertText.length,
  };
}

/** `true` si la línea hasta el cursor ya abrió un comentario de línea del lenguaje `lang`. Otros lenguajes: `false`. */
export function inComment(lineToCursor, lang) {
  if (LENGUAJES_SLASH.includes(lang)) return lineToCursor.includes("//");
  if (LENGUAJES_ALMOHADILLA.includes(lang)) return lineToCursor.includes("#");
  return false;
}
