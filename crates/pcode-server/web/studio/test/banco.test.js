// Tests del banco de agentes de Studio (banco.js): porcentajes, formato de tokens y barras.
import { test } from "node:test";
import assert from "node:assert/strict";
import { rate, formatTokens, bars } from "../banco.js";

test("porcentaje_redondeado", () => {
  assert.equal(rate(1, 3), 33);
  assert.equal(rate(2, 3), 67);
});

test("porcentaje_con_total_cero", () => {
  assert.equal(rate(0, 0), 0);
});

test("formato_de_tokens", () => {
  assert.equal(formatTokens(999), "999");
  assert.equal(formatTokens(12345), "12.3k");
  assert.equal(formatTokens(1234567), "1.2M");
});

test("barras_proporcionales", () => {
  const r = bars(
    [
      { backend: "glm", tasks: 4, okFirst: 3 },
      { backend: "claude-code", tasks: 4, okFirst: 4 },
    ],
    200,
    16,
    8,
  );
  assert.deepEqual(r, {
    bars: [
      { label: "glm", value: 75, x: 0, y: 0, width: 150, height: 16 },
      { label: "claude-code", value: 100, x: 0, y: 24, width: 200, height: 16 },
    ],
    height: 40,
  });
});

test("sin_resumenes_no_hay_barras", () => {
  assert.deepEqual(bars([], 200, 16, 8), { bars: [], height: 0 });
});
