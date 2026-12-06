// Tests de la lectura de .editorconfig de Studio (editorconfig.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { parse, matches, settingsFor } from "../editorconfig.js";

const E = "root = true\n\n[*]\nindent_style = space\nindent_size = 2\ntrim_trailing_whitespace = true\n\n# rust\n[*.{rs,toml}]\nindent_size = 4\n\n[Makefile]\nindent_style = tab\n\n[docs/**.md]\ntrim_trailing_whitespace = false\n";

test("secciones_y_propiedades", () => {
  assert.deepEqual(parse(E), [
    { glob: "*", props: { indent_style: "space", indent_size: "2", trim_trailing_whitespace: "true" } },
    { glob: "*.{rs,toml}", props: { indent_size: "4" } },
    { glob: "Makefile", props: { indent_style: "tab" } },
    { glob: "docs/**.md", props: { trim_trailing_whitespace: "false" } },
  ]);
});

test("texto_vacio_no_tiene_secciones", () => {
  assert.deepEqual(parse(""), []);
});

test("glob_con_llaves_y_asterisco", () => {
  assert.equal(matches("*.{rs,toml}", "src/main.rs"), true);
  assert.equal(matches("*.{rs,toml}", "src/main.js"), false);
});

test("doble_asterisco_cruza_carpetas", () => {
  assert.equal(matches("docs/**.md", "docs/a/b.md"), true);
  assert.equal(matches("docs/*.md", "docs/a/b.md"), false);
});

test("interrogacion_y_literales", () => {
  assert.equal(matches("a?.txt", "ab.txt"), true);
  assert.equal(matches("a.txt", "abtxt"), false);
});

test("las_secciones_posteriores_ganan", () => {
  const secciones = parse(E);
  assert.deepEqual(settingsFor(secciones, "src/main.rs"), { insertSpaces: true, tabSize: 4, trimTrailingWhitespace: true });
  assert.deepEqual(settingsFor(secciones, "web/app.js"), { insertSpaces: true, tabSize: 2, trimTrailingWhitespace: true });
  assert.deepEqual(settingsFor(secciones, "Makefile"), { insertSpaces: false, tabSize: 2, trimTrailingWhitespace: true });
  assert.deepEqual(settingsFor(secciones, "docs/a/b.md"), { insertSpaces: true, tabSize: 2, trimTrailingWhitespace: false });
});

test("valores_raros_se_ignoran", () => {
  assert.deepEqual(settingsFor(parse("[*]\nindent_size = unset\nindent_style = raro"), "a.js"), {});
});

test("indent_size_tab_usa_tab_width", () => {
  assert.deepEqual(settingsFor(parse("[*]\nindent_size = tab\ntab_width = 8"), "a.go"), { tabSize: 8 });
});
