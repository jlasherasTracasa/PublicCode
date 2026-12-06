// Parejas de paréntesis, corchetes, llaves y comillas del editor de Studio. Sin dependencias.
// Solo cuenta caracteres: no entiende cadenas ni comentarios.

/** Parejas de apertura y cierre. */
export const PAIRS = { "(": ")", "[": "]", "{": "}", '"': '"', "'": "'", "`": "`" };

const OPEN_BRACKETS = { "(": ")", "[": "]", "{": "}" };
const CLOSE_BRACKETS = { ")": "(", "]": "[", "}": "{" };
const CLOSERS = [")", "]", "}", '"', "'", "`"];
const QUOTES = ['"', "'", "`"];
const BEFORE_BRACKET_CLOSE = [")", "]", "}", ",", ";"];

/** Indica si `ch` es una clave propia de `PAIRS` (evita heredar propiedades del prototipo). */
function isPairKey(ch) {
  return typeof ch === "string" && Object.prototype.hasOwnProperty.call(PAIRS, ch);
}

/** Pareja del paréntesis que toca `offset`: { open, close } o null. */
export function matchBracket(text, offset, limit = 20000) {
  let idx = null;
  if (offset >= 0 && offset < text.length && (text[offset] in OPEN_BRACKETS || text[offset] in CLOSE_BRACKETS)) {
    idx = offset;
  } else if (offset - 1 >= 0 && offset - 1 < text.length && (text[offset - 1] in OPEN_BRACKETS || text[offset - 1] in CLOSE_BRACKETS)) {
    idx = offset - 1;
  }
  if (idx === null) return null;

  const ch = text[idx];
  let depth = 0;
  if (ch in OPEN_BRACKETS) {
    // Avanza buscando el cierre del mismo tipo que equilibra esta apertura.
    const close = OPEN_BRACKETS[ch];
    const end = Math.min(text.length - 1, idx + limit);
    for (let j = idx + 1; j <= end; j++) {
      const c = text[j];
      if (c === ch) depth++;
      else if (c === close) {
        if (depth === 0) return { open: idx, close: j };
        depth--;
      }
    }
    return null;
  }
  // Retrocede buscando la apertura del mismo tipo que equilibra este cierre.
  const open = CLOSE_BRACKETS[ch];
  const start = Math.max(0, idx - limit);
  for (let j = idx - 1; j >= start; j--) {
    const c = text[j];
    if (c === ch) depth++;
    else if (c === open) {
      if (depth === 0) return { open: j, close: idx };
      depth--;
    }
  }
  return null;
}

/** Efecto de teclear `key`: { text, a, b } o null si no hay nada especial. */
export function onKey(text, a, b, key) {
  const lo = Math.min(a, b);
  const hi = Math.max(a, b);

  // Envolver: hay selección y la tecla es una apertura.
  if (lo !== hi && isPairKey(key)) {
    const inner = text.slice(lo, hi);
    return {
      text: text.slice(0, lo) + key + inner + PAIRS[key] + text.slice(hi),
      a: lo + 1,
      b: hi + 1,
    };
  }

  if (lo !== hi) return null;

  // Saltar el cierre que ya está delante del cursor.
  if (CLOSERS.includes(key) && text[a] === key) {
    return { text, a: a + 1, b: a + 1 };
  }

  // Auto-cierre de una apertura sin selección.
  if (isPairKey(key)) {
    const next = text[a];
    const nextOk = next === undefined || /\s/.test(next) || BEFORE_BRACKET_CLOSE.includes(next);
    if (!nextOk) return null;
    if (QUOTES.includes(key)) {
      const prev = text[a - 1];
      if (prev !== undefined && (/[\p{L}\p{N}_]/u.test(prev) || prev === key)) return null;
    }
    return {
      text: text.slice(0, a) + key + PAIRS[key] + text.slice(a),
      a: a + 1,
      b: a + 1,
    };
  }

  return null;
}

/** Efecto de Retroceso entre una pareja vacía: { text, a, b } o null. */
export function onBackspace(text, a, b) {
  if (a !== b || a <= 0) return null;
  const left = text[a - 1];
  if (!isPairKey(left) || PAIRS[left] !== text[a]) return null;
  return { text: text.slice(0, a - 1) + text.slice(a + 1), a: a - 1, b: a - 1 };
}
