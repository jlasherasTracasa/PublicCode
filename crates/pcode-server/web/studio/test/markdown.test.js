// Tests del Markdown de la vista previa de Studio (markdown.js): datos, nunca HTML.
import { test } from "node:test";
import assert from "node:assert/strict";
import { safeUrl, inline, parse } from "../markdown.js";

test("url_segura_y_peligrosa", () => {
  assert.equal(safeUrl(" https://a.b/c "), "https://a.b/c");
  assert.equal(safeUrl("docs/x.md"), "docs/x.md");
  assert.equal(safeUrl("#uso"), "#uso");
  assert.equal(safeUrl("JaVaScRiPt:alert(1)"), null);
  assert.equal(safeUrl("data:text/html,x"), null);
  assert.equal(safeUrl("//evil.com"), null);
  assert.equal(safeUrl(""), null);
});

test("tramos_en_linea", () => {
  assert.deepEqual(inline("Un **texto** con `code` y [enlace](https://x.y)."), [
    { type: "text", text: "Un " }, { type: "strong", text: "texto" }, { type: "text", text: " con " },
    { type: "code", text: "code" }, { type: "text", text: " y " },
    { type: "link", text: "enlace", href: "https://x.y" }, { type: "text", text: "." },
  ]);
});

test("markdown_no_ejecuta_html", () => {
  assert.deepEqual(inline("<script>alert(1)</script>"), [{ type: "text", text: "<script>alert(1)</script>" }]);
});

test("enlace_javascript_se_queda_en_texto", () => {
  assert.deepEqual(inline("<b>x</b> [m](javascript:alert(1))"), [
    { type: "text", text: "<b>x</b> [m](javascript:alert(1))" },
  ]);
});

test("imagen_relativa", () => {
  assert.deepEqual(inline("![logo](docs/img/logo.png)"), [{ type: "image", alt: "logo", src: "docs/img/logo.png" }]);
});

test("bloques_basicos", () => {
  assert.deepEqual(parse("# Hola\n\nuno\ndos\n\n- a\n- b\n\n```rust\nfn x() {}\n```\n"), [
    { type: "heading", level: 1, spans: [{ type: "text", text: "Hola" }] },
    { type: "paragraph", spans: [{ type: "text", text: "uno dos" }] },
    { type: "list", ordered: false, items: [[{ type: "text", text: "a" }], [{ type: "text", text: "b" }]] },
    { type: "code", lang: "rust", text: "fn x() {}" },
  ]);
});

test("lista_numerada_y_cita", () => {
  assert.deepEqual(parse("1. a\n2. b"), [
    { type: "list", ordered: true, items: [[{ type: "text", text: "a" }], [{ type: "text", text: "b" }]] },
  ]);
  assert.deepEqual(parse("> x\n> y"), [{ type: "quote", spans: [{ type: "text", text: "x y" }] }]);
});

test("tabla_sencilla", () => {
  assert.deepEqual(parse("| a | b |\n|---|---|\n| 1 | 2 |"), [
    {
      type: "table",
      header: [[{ type: "text", text: "a" }], [{ type: "text", text: "b" }]],
      rows: [[[{ type: "text", text: "1" }], [{ type: "text", text: "2" }]]],
    },
  ]);
});

test("codigo_no_se_interpreta", () => {
  assert.deepEqual(parse("```\n**x**\n# y\n```"), [{ type: "code", lang: "", text: "**x**\n# y" }]);
});

test("regla_horizontal", () => {
  assert.deepEqual(parse("---"), [{ type: "rule" }]);
});
