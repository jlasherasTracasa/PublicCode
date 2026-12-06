// Lógica pura del completado con modelo (texto fantasma) de Studio. Sin dependencias ni DOM.

/** `true` si el cursor `pos` está al final de su línea y la línea tiene al menos 3 caracteres que no son espacio ni tabulador. */
export function shouldSuggest(text, pos) {
  if (!(pos === text.length || text[pos] === "\n")) return false;
  const inicio = text.lastIndexOf("\n", pos - 1) + 1;
  const linea = text.slice(inicio, pos);
  let utiles = 0;
  for (const ch of linea) {
    if (ch !== " " && ch !== "\t") utiles += 1;
  }
  return utiles >= 3;
}

/** Inserta `suggestion` en `pos` y devuelve el texto resultante con el cursor al final de lo insertado. */
export function accept(text, pos, suggestion) {
  return {
    text: text.slice(0, pos) + suggestion + text.slice(pos),
    cursor: pos + suggestion.length,
  };
}

/** Lo que queda de `suggestion` tras teclear `typed`; `""` si la sugerencia ya no encaja con lo tecleado. */
export function advance(suggestion, typed) {
  return suggestion.startsWith(typed) ? suggestion.slice(typed.length) : "";
}

/** Primera línea de `suggestion` (`inline`) y cuántas líneas más tiene (`more`). */
export function display(suggestion) {
  const lineas = suggestion.split("\n");
  return { inline: lineas[0], more: lineas.length - 1 };
}
