// Núcleo del multicursor de Studio: apariciones, edición en varios rangos y cursores en columna. Puro: sin dependencias ni DOM.

const esPalabra = (ch) => ch !== undefined && /[A-Za-z0-9_]/.test(ch);

/** Copia de las selecciones `{ a, b }` ordenadas por `a`, sin repetidas ni solapes. */
export function normalize(sels) {
  const ordenadas = sels.map((s) => ({ a: s.a, b: s.b })).sort((x, y) => x.a - y.a || x.b - y.b);
  const salida = [];
  for (const s of ordenadas) {
    const ultima = salida[salida.length - 1];
    if (ultima && ((s.a === ultima.a && s.b === ultima.b) || s.a < ultima.b)) continue;
    salida.push(s);
  }
  return salida;
}

/** Palabra que toca `offset` (por la izquierda o la derecha): `{ a, b }`; sin palabra, `{ a: offset, b: offset }`. */
export function wordAt(text, offset) {
  let inicio = null;
  if (esPalabra(text[offset])) inicio = offset;
  else if (offset > 0 && esPalabra(text[offset - 1])) inicio = offset - 1;
  if (inicio === null) return { a: offset, b: offset };
  let a = inicio;
  while (a > 0 && esPalabra(text[a - 1])) a -= 1;
  let b = inicio + 1;
  while (b < text.length && esPalabra(text[b])) b += 1;
  return { a, b };
}

/** Siguiente aparición del texto de la última selección de `sels` (desde su `b`, con vuelta), o `null`. */
export function nextOccurrence(text, sels) {
  const ultima = sels[sels.length - 1];
  if (!ultima || ultima.a === ultima.b) return null;
  const aguja = text.slice(ultima.a, ultima.b);
  const enUso = (i) => sels.some((s) => s.a === i && s.b === i + aguja.length);
  for (let i = text.indexOf(aguja, ultima.b); i >= 0; i = text.indexOf(aguja, i + 1)) {
    if (!enUso(i)) return { a: i, b: i + aguja.length };
  }
  for (let i = text.indexOf(aguja); i >= 0 && i < ultima.b; i = text.indexOf(aguja, i + 1)) {
    if (!enUso(i)) return { a: i, b: i + aguja.length };
  }
  return null;
}

/** Todas las apariciones sin solape de `text.slice(a, b)`, en orden; `[]` si `a === b`. */
export function allOccurrences(text, a, b) {
  if (a === b) return [];
  const aguja = text.slice(a, b);
  const salida = [];
  let pos = 0;
  for (let i = text.indexOf(aguja, pos); i >= 0; i = text.indexOf(aguja, pos)) {
    salida.push({ a: i, b: i + aguja.length });
    pos = i + aguja.length;
  }
  return salida;
}

/** Aplica `edit` a todas las selecciones (`insert`, `backspace` o `delete`): `{ text, sels }` con un cursor por selección. */
export function applyEdit(text, sels, edit) {
  if (!["insert", "backspace", "delete"].includes(edit.type)) {
    throw new Error(`edición desconocida: ${edit.type}`);
  }
  let salida = "";
  let pos = 0;
  const cursores = [];
  for (const s of normalize(sels)) {
    let desde = s.a;
    let hasta = s.b;
    let reemplazo = "";
    if (edit.type === "insert") {
      reemplazo = edit.text;
    } else if (s.a === s.b) {
      if (edit.type === "backspace" && s.a > 0) desde = s.a - 1;
      if (edit.type === "delete" && s.a < text.length) hasta = s.a + 1;
    }
    desde = Math.max(desde, pos);
    hasta = Math.max(hasta, desde);
    salida += text.slice(pos, desde) + reemplazo;
    pos = hasta;
    cursores.push({ a: salida.length, b: salida.length });
  }
  return { text: salida + text.slice(pos), sels: cursores };
}

/** Cursor nuevo encima (`dir = -1`) o debajo (`dir = 1`), en la misma columna recortada; `null` si no hay línea. */
export function caretVertical(text, sels, dir) {
  if (sels.length === 0) return null;
  const base = dir === 1
    ? sels.reduce((m, s) => (s.b > m.b ? s : m))
    : sels.reduce((m, s) => (s.a < m.a ? s : m));
  const p = dir === 1 ? base.b : base.a;
  const lineas = text.split("\n");
  const inicios = [];
  let acum = 0;
  for (const l of lineas) {
    inicios.push(acum);
    acum += l.length + 1;
  }
  let linea = 0;
  for (let i = 1; i < inicios.length && inicios[i] <= p; i += 1) linea = i;
  const destino = linea + dir;
  if (destino < 0 || destino >= lineas.length) return null;
  const columna = Math.min(p - inicios[linea], lineas[destino].length);
  const pos = inicios[destino] + columna;
  return { a: pos, b: pos };
}

/** Añade un cursor en `offset` o, si ya hay uno, lo quita. Devuelve una lista nueva. */
export function toggleCaret(sels, offset) {
  const existe = sels.some((s) => s.a === offset && s.b === offset);
  if (existe) return sels.filter((s) => !(s.a === offset && s.b === offset)).map((s) => ({ a: s.a, b: s.b }));
  return [...sels.map((s) => ({ a: s.a, b: s.b })), { a: offset, b: offset }];
}
