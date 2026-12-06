// Traducción de Studio por clave en español (la clave es el texto original). Sin dependencias.

const tiene = (obj, clave) => obj != null && Object.prototype.hasOwnProperty.call(obj, clave);

/** Idioma de la interfaz: el guardado, o el primero preferido que esté disponible, o "es". */
export function pickLanguage(saved, preferred, available) {
  if (saved != null && available.includes(saved)) return saved;
  for (const lang of preferred) {
    const prefijo = String(lang).split("-")[0].toLowerCase();
    if (available.includes(prefijo)) return prefijo;
  }
  return "es";
}

/** Traduce `text` (clave en español) con `catalog` y rellena `{variables}`. */
export function translate(catalog, text, vars) {
  const base = tiene(catalog, text) ? catalog[text] : text;
  return base.replace(/\{([^{}]+)\}/g, (marca, nombre) => (tiene(vars, nombre) ? String(vars[nombre]) : marca));
}

/** Textos marcados para traducir en un HTML con JS (atributos data-i18n* y llamadas tr("…")). */
export function extractTexts(source) {
  const patron = /data-i18n(?:-title|-placeholder|-aria)?="([^"]*)"|\btr\("((?:[^"\\]|\\.)*)"/g;
  const textos = new Set();
  for (const m of source.matchAll(patron)) {
    textos.add(m[1] !== undefined ? m[1] : m[2].replace(/\\(["\\])/g, "$1"));
  }
  return [...textos];
}

/** Textos sin traducción en `catalog`. */
export function missing(texts, catalog) {
  return texts.filter((t) => !tiene(catalog, t));
}
