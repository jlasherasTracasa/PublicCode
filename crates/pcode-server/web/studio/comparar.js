// Comparación de textos para Studio (Comparar): diff por líneas y filas para dos columnas. Sin dependencias.

/** Parte un texto en líneas; si acaba en salto de línea, descarta el último elemento vacío. */
function partir(texto) {
  if (texto === "") return [];
  const partes = texto.split("\n");
  if (texto.endsWith("\n")) partes.pop();
  return partes;
}

/** Diff por líneas: [{ kind: "same" | "del" | "add", left: number | null, right: number | null, text }]. */
export function diffLines(a, b) {
  const A = partir(a);
  const B = partir(b);
  const n = A.length;
  const m = B.length;
  const filas = [];

  // Prefijo y sufijo comunes.
  let pre = 0;
  while (pre < n && pre < m && A[pre] === B[pre]) pre++;
  let suf = 0;
  while (suf < n - pre && suf < m - pre && A[n - 1 - suf] === B[m - 1 - suf]) suf++;

  for (let k = 0; k < pre; k++) {
    filas.push({ kind: "same", left: k + 1, right: k + 1, text: A[k] });
  }

  // Tramo central: [pre, n - suf) frente a [pre, m - suf).
  const N = n - pre - suf;
  const M = m - pre - suf;
  let dels = [];
  let adds = [];
  const vaciar = () => {
    for (const f of dels) filas.push(f);
    for (const f of adds) filas.push(f);
    dels = [];
    adds = [];
  };

  if (N * M > 4000000) {
    // Demasiado grande para la tabla: todo el tramo central cuenta como cambio.
    for (let x = 0; x < N; x++) {
      const i = pre + x;
      dels.push({ kind: "del", left: i + 1, right: null, text: A[i] });
    }
    for (let y = 0; y < M; y++) {
      const j = pre + y;
      adds.push({ kind: "add", left: null, right: j + 1, text: B[j] });
    }
    vaciar();
  } else {
    // Tabla LCS de sufijos: L[x][y] = longitud de la subsecuencia común de A[x..] y B[y..].
    const ancho = M + 1;
    const L = new Uint32Array((N + 1) * ancho);
    for (let x = N - 1; x >= 0; x--) {
      for (let y = M - 1; y >= 0; y--) {
        L[x * ancho + y] =
          A[pre + x] === B[pre + y]
            ? L[(x + 1) * ancho + y + 1] + 1
            : Math.max(L[(x + 1) * ancho + y], L[x * ancho + y + 1]);
      }
    }
    let x = 0;
    let y = 0;
    while (x < N || y < M) {
      if (x < N && y < M && A[pre + x] === B[pre + y]) {
        vaciar();
        filas.push({ kind: "same", left: pre + x + 1, right: pre + y + 1, text: A[pre + x] });
        x++;
        y++;
      } else if (x < N && (y >= M || L[(x + 1) * ancho + y] >= L[x * ancho + y + 1])) {
        dels.push({ kind: "del", left: pre + x + 1, right: null, text: A[pre + x] });
        x++;
      } else {
        adds.push({ kind: "add", left: null, right: pre + y + 1, text: B[pre + y] });
        y++;
      }
    }
    vaciar();
  }

  for (let k = n - suf; k < n; k++) {
    filas.push({ kind: "same", left: k + 1, right: k - n + m + 1, text: A[k] });
  }
  return filas;
}

/** Filas emparejadas para dos columnas: [{ left: { n, text, kind } | null, right: { n, text, kind } | null }]. */
export function sideBySide(rows) {
  const pares = [];
  let dels = [];
  let adds = [];
  const vaciar = () => {
    const total = Math.max(dels.length, adds.length);
    for (let k = 0; k < total; k++) {
      const d = dels[k];
      const a = adds[k];
      pares.push({
        left: d ? { n: d.left, text: d.text, kind: d.kind } : null,
        right: a ? { n: a.right, text: a.text, kind: a.kind } : null,
      });
    }
    dels = [];
    adds = [];
  };
  for (const f of rows) {
    if (f.kind === "same") {
      vaciar();
      pares.push({
        left: { n: f.left, text: f.text, kind: "same" },
        right: { n: f.right, text: f.text, kind: "same" },
      });
    } else if (f.kind === "del") {
      dels.push(f);
    } else {
      adds.push(f);
    }
  }
  vaciar();
  return pares;
}

/** Líneas añadidas y quitadas: { added, removed }. */
export function stats(rows) {
  let added = 0;
  let removed = 0;
  for (const f of rows) {
    if (f.kind === "add") added++;
    else if (f.kind === "del") removed++;
  }
  return { added, removed };
}
