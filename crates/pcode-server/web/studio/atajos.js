// Atajos de teclado de Studio: forma canónica, resolución y conflictos. Sin dependencias.

const MODIFICADORES = ["Control", "Shift", "Alt", "Meta"];

/** Forma canónica de una tecla: una letra en mayúscula, el espacio como `Space`, el resto tal cual. */
function tecla(k) {
  if (k === " ") return "Space";
  return k.length === 1 ? k.toUpperCase() : k;
}

/** Forma canónica de la combinación de un evento de teclado, o null si solo es un modificador. */
export function combo(e) {
  if (MODIFICADORES.includes(e.key)) return null;
  const partes = [];
  if (e.ctrlKey || e.metaKey) partes.push("Ctrl");
  if (e.altKey) partes.push("Alt");
  if (e.shiftKey) partes.push("Shift");
  partes.push(tecla(e.key));
  return partes.join("+");
}

/** Forma canónica de una combinación escrita por el usuario, o null si no es válida. */
export function parseCombo(text) {
  const partes = String(text).split("+").map((p) => p.trim());
  if (partes.some((p) => p === "")) return null;
  let ctrl = false, alt = false, shift = false;
  const teclas = [];
  for (const p of partes) {
    const bajo = p.toLowerCase();
    if (bajo === "ctrl" || bajo === "control" || bajo === "cmd") ctrl = true;
    else if (bajo === "alt") alt = true;
    else if (bajo === "shift" || bajo === "mayús" || bajo === "mayus") shift = true;
    else teclas.push(p);
  }
  if (teclas.length !== 1) return null;
  const partesCanonicas = [];
  if (ctrl) partesCanonicas.push("Ctrl");
  if (alt) partesCanonicas.push("Alt");
  if (shift) partesCanonicas.push("Shift");
  partesCanonicas.push(tecla(teclas[0]));
  return partesCanonicas.join("+");
}

/** Orden asignada por el usuario a la combinación: nombre, "" (desactivada) o undefined. */
export function resolve(bindings, c) {
  return Object.prototype.hasOwnProperty.call(bindings, c) ? bindings[c] : undefined;
}

/** Copia de `bindings` con el cambio (command null = quitar). */
export function setBinding(bindings, c, command) {
  const copia = { ...bindings };
  if (command === null) delete copia[c];
  else copia[c] = command;
  return copia;
}

/** Atajos del usuario que pisan uno de fábrica: [{ combo, was, now }]. */
export function conflicts(bindings, defaults) {
  return Object.keys(bindings)
    .filter((c) => Object.prototype.hasOwnProperty.call(defaults, c) && defaults[c] !== bindings[c])
    .map((c) => ({ combo: c, was: defaults[c], now: bindings[c] }));
}
