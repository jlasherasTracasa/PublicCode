// Tests de las elecciones y la vista previa de conflictos de Studio (conflictos.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { isConflicted, blockResult, complete, preview } from "../conflictos.js";

const conflicto = (ours, theirs) => ({ kind: "conflict", ours, theirs, base: null, oursLabel: "HEAD", theirsLabel: "rama" });
const segs = [
  { kind: "text", text: "a\n" },
  { kind: "conflict", ours: "uno\n", theirs: "dos\n", base: null, oursLabel: "HEAD", theirsLabel: "rama" },
  { kind: "text", text: "z\n" },
];

test("en_conflicto_por_letras", () => {
  assert.equal(isConflicted({ path: "a", index: "U", worktree: "U" }), true);
  assert.equal(isConflicted({ path: "a", index: "A", worktree: "A" }), true);
  assert.equal(isConflicted({ path: "a", index: "D", worktree: "U" }), true);
  assert.equal(isConflicted({ path: "a", index: "M", worktree: " " }), false);
});

test("resultado_de_cada_eleccion", () => {
  const seg = conflicto("uno\n", "dos\n");
  assert.equal(blockResult(seg, "ours"), "uno\n");
  assert.equal(blockResult(seg, "theirs"), "dos\n");
  assert.equal(blockResult(seg, "both"), "uno\ndos\n");
  assert.equal(blockResult(seg, "none"), "");
  assert.equal(blockResult(seg, undefined), null);
  assert.equal(blockResult(seg, null), null);
});

test("aceptar_ambos_conserva_orden", () => {
  assert.equal(preview(segs, ["both"]), "a\nuno\ndos\nz\n");
});

test("vista_previa_marca_lo_pendiente", () => {
  assert.equal(preview(segs, []), "a\n⟪ conflicto 1 sin resolver ⟫\nz\n");
});

test("completas_exige_una_eleccion_por_conflicto", () => {
  const dos = [conflicto("a\n", "b\n"), { kind: "text", text: "medio\n" }, conflicto("c\n", "d\n")];
  assert.equal(complete(dos, ["ours"]), false);
  assert.equal(complete(dos, ["ours", "theirs"]), true);
  assert.equal(complete(segs, ["ours"]), true);
  assert.equal(complete(segs, []), false);
});
