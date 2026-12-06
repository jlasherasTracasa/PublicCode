// Tests del parser de diffs y del emparejado lado a lado de Studio (diff.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { parseUnifiedDiff, sideBySide } from "../diff.js";

const EJEMPLO = "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1,3 +1,3 @@\n uno\n-dos\n+DOS\n tres\n";

test("parse_diff_numeros_de_linea", () => {
  const d = parseUnifiedDiff(EJEMPLO);
  assert.deepEqual(d[0].meta, ["diff --git a/a.txt b/a.txt", "--- a/a.txt", "+++ b/a.txt"]);
  assert.deepEqual(d[0].hunks[0].lines, [
    { kind: "ctx", oldNo: 1, newNo: 1, text: "uno" },
    { kind: "del", oldNo: 2, newNo: null, text: "dos" },
    { kind: "add", oldNo: null, newNo: 2, text: "DOS" },
    { kind: "ctx", oldNo: 3, newNo: 3, text: "tres" },
  ]);
});

test("parse_diff_de_dos_archivos", () => {
  const texto =
    EJEMPLO +
    "diff --git a/b.txt b/b.txt\n--- a/b.txt\n+++ b/b.txt\n@@ -5 +5 @@\n-x\n+y\n";
  const d = parseUnifiedDiff(texto);
  assert.equal(d.length, 2);
  assert.deepEqual(d[1].meta, ["diff --git a/b.txt b/b.txt", "--- a/b.txt", "+++ b/b.txt"]);
  assert.equal(d[1].hunks.length, 1);
  assert.equal(d[1].hunks[0].header, "@@ -5 +5 @@");
  assert.deepEqual(d[1].hunks[0].lines, [
    { kind: "del", oldNo: 5, newNo: null, text: "x" },
    { kind: "add", oldNo: null, newNo: 5, text: "y" },
  ]);
});

test("parse_diff_de_archivo_nuevo_sin_cabecera_git", () => {
  const texto = "--- /dev/null\n+++ b/nuevo.txt\n@@ -0,0 +1,2 @@\n+a\n+b\n";
  const d = parseUnifiedDiff(texto);
  assert.equal(d.length, 1);
  assert.deepEqual(d[0].meta, ["--- /dev/null", "+++ b/nuevo.txt"]);
  assert.ok(d[0].hunks[0].lines.length === 2);
  assert.ok(d[0].hunks[0].lines.every((l) => l.kind === "add"));
});

test("ignora_la_marca_de_sin_salto_final", () => {
  const texto = "@@ -1,2 +1,2 @@\n-a\n\\ No newline at end of file\n+b\n c\n";
  const lineas = parseUnifiedDiff(texto)[0].hunks[0].lines;
  assert.equal(lineas.length, 3);
  assert.deepEqual(lineas[0], { kind: "del", oldNo: 1, newNo: null, text: "a" });
  assert.deepEqual(lineas[1], { kind: "add", oldNo: null, newNo: 1, text: "b" });
  assert.deepEqual(lineas[2], { kind: "ctx", oldNo: 2, newNo: 2, text: "c" });
});

test("split_empareja_lineas", () => {
  const hunk = parseUnifiedDiff(EJEMPLO)[0].hunks[0];
  const filas = sideBySide(hunk);
  assert.equal(filas.length, 3);
  assert.equal(filas[0].left.text, "uno");
  assert.equal(filas[0].right.text, "uno");
  assert.equal(filas[1].left.text, "dos");
  assert.equal(filas[1].right.text, "DOS");
  assert.equal(filas[2].left.text, "tres");
  assert.equal(filas[2].right.text, "tres");
});

test("split_con_mas_borradas_que_anadidas", () => {
  const hunk = { header: "@@ -1,2 +1 @@", lines: [
    { kind: "del", oldNo: 1, newNo: null, text: "a" },
    { kind: "del", oldNo: 2, newNo: null, text: "b" },
    { kind: "add", oldNo: null, newNo: 1, text: "c" },
  ] };
  const filas = sideBySide(hunk);
  assert.equal(filas.length, 2);
  assert.equal(filas[0].left.text, "a");
  assert.equal(filas[0].right.text, "c");
  assert.equal(filas[1].left.text, "b");
  assert.equal(filas[1].right, null);
});

test("diff_vacio", () => {
  assert.deepEqual(parseUnifiedDiff(""), []);
});

test("diff_no_interpreta_html", () => {
  const lineas = parseUnifiedDiff("@@ -1 +1 @@\n+<b>x</b>\n")[0].hunks[0].lines;
  assert.equal(lineas[0].text, "<b>x</b>");
});
