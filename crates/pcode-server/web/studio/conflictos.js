// Elecciones y vista previa de los conflictos de fusión de Studio. Puro: sin dependencias ni DOM.

const ELECCIONES = ["ours", "theirs", "both", "none"];

/** `true` si el archivo de `git.status` `{ path, index, worktree }` está en conflicto (UU, AA, DU, etc.). */
export function isConflicted(f) {
  const { index, worktree } = f;
  return index === "U" || worktree === "U" || (index === "A" && worktree === "A") || (index === "D" && worktree === "D");
}

/** Texto que deja el conflicto `seg` según `choice` ("ours", "theirs", "both", "none"); `null` si no hay elección. */
export function blockResult(seg, choice) {
  switch (choice) {
    case "ours":
      return seg.ours;
    case "theirs":
      return seg.theirs;
    case "both":
      return seg.ours + seg.theirs;
    case "none":
      return "";
    default:
      return null;
  }
}

/** `true` si cada segmento de conflicto tiene una elección válida en `choices` (indexada por número de conflicto). */
export function complete(segments, choices) {
  let k = 0;
  for (const seg of segments) {
    if (seg.kind !== "conflict") continue;
    if (!ELECCIONES.includes(choices[k])) return false;
    k++;
  }
  return true;
}

/** Texto completo del archivo con las elecciones aplicadas; los conflictos sin decidir muestran una línea de aviso. */
export function preview(segments, choices) {
  let out = "";
  let k = 0;
  for (const seg of segments) {
    if (seg.kind !== "conflict") {
      out += seg.text;
      continue;
    }
    const texto = blockResult(seg, choices[k]);
    out += texto === null ? `⟪ conflicto ${k + 1} sin resolver ⟫\n` : texto;
    k++;
  }
  return out;
}
