// Borradores de Studio: lo que el usuario tecleó y aún no guardó. Sin dependencias, sin localStorage ni DOM.

/** Prefijo de las claves de borradores en localStorage. */
export const PREFIX = "pcode.borrador.";

/** Clave de un borrador. */
export function draftKey(project, path) {
  return PREFIX + project + ":" + path;
}

/** Huella determinista de un texto (djb2 en hexadecimal). */
export function hash(text) {
  let h = 5381;
  for (let i = 0; i < text.length; i++) {
    h = ((h * 33) ^ text.charCodeAt(i)) >>> 0;
  }
  return h.toString(16);
}

/** Borrador nuevo: { content, base, at }. */
export function makeDraft(content, saved, now) {
  return { content, base: hash(saved), at: now };
}

/** Borrador leído de localStorage, o null si no es válido. */
export function parseDraft(json) {
  let obj;
  try {
    obj = JSON.parse(json);
  } catch {
    return null;
  }
  if (obj === null || typeof obj !== "object") return null;
  if (typeof obj.content !== "string" || typeof obj.base !== "string" || typeof obj.at !== "number") {
    return null;
  }
  return obj;
}

/** "none" | "recover" | "conflict". */
export function status(draft, disk) {
  if (!draft || draft.content === disk) return "none";
  if (draft.base === hash(disk)) return "recover";
  return "conflict";
}

/** Claves que sobran para quedarse con las `max` más recientes. */
export function prune(entries, max) {
  const sobran = entries.length - max;
  if (sobran <= 0) return [];
  return [...entries].sort((a, b) => a.at - b.at).slice(0, sobran).map((e) => e.key);
}
