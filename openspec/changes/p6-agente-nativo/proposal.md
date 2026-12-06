## Why

Igualar el editor de VS Code solo evita que la gente se vaya; lo que hace que venga es lo que VS Code
no puede hacer por diseño. Allí el agente es una extensión dentro de un anfitrión sin aislamiento.
Aquí el núcleo ya tiene política, sandboxes, auditoría, puntos de control, flujos con `acepta` y
varios backends, pero el IDE solo lo enseña como un panel de chat. Además el agente propio sigue sin
la mayor parte de la F4 (contexto, búsqueda, memoria por facetas, router), que es lo que decide
cuántas tareas acierta a la primera y cuántos tokens gasta.

## What Changes

- **Edición en línea** (Ctrl+K): instrucción sobre la selección, resultado como diff dentro del
  editor, aceptar o rechazar por trozo.
- **Sugerencias mientras se escribe**: texto fantasma y «siguiente edición» con un modelo rápido o
  local, cancelables, con antirrebote y apagadas por defecto en el perfil ligero.
- **Revisión por trozo de cada turno**: los cambios del agente aparecen en el editor como diff
  pendiente; se aceptan o revierten trozo a trozo sobre el punto de control.
- **Agentes en paralelo**: tablero de sesiones, cada una en su sandbox o árbol de trabajo, con
  estado, coste, aprobaciones pendientes y comparación de resultados entre backends; continúan con el
  IDE cerrado.
- **`acepta` en el editor**: toda petición puede llevar una orden de aceptación; el turno no se da
  por terminado hasta que pasa, y el resultado se ve en la tarjeta.
- **Contexto y memoria** (F4): tool `contexto`, compactación con prefijo estable, índice del repo con
  tree-sitter, búsqueda híbrida (BM25 + símbolos), memoria por facetas invalidada por hash, memoria
  episódica verificada, búsqueda de tools, router por histórico del banco.
- **Contexto explícito**: `@archivo`, `@símbolo`, `@problemas`, `@terminal`, `@diff`, `@web` e imágenes.
- **Coste visible**: tokens y euros por turno, sesión y día, con presupuesto.
- Órdenes y agentes propios del proyecto (`.pcode/ordenes`, `.pcode/agentes`).

Fuera: entrenar modelos; servicio en la nube; aprendizaje de skills (F6), que queda después.

Éxito (medido con p1): +12 puntos de aceptación a la primera y −30 % de tokens por tarea aceptada
frente a la línea base, y sugerencia visible en ≤ 300 ms p95 con un modelo local.

## Capabilities

### New Capabilities
- `agente`: interacción del agente dentro del editor, agentes en paralelo, contexto, memoria y coste.

### Modified Capabilities

Ninguna.

## Impact

- `pcode-core` (contexto, compactación, router), nuevo `pcode-memory` (índice, búsqueda, facetas, episodios), `pcode-models` (cancelación y modelo de sugerencias).
- `pcode-server` y `pcode-protocol`: `edit.inline`, `suggest.*`, `turn.hunks`, `sessions.board`, `cost.*`.
- `pcode-ide`: diff pendiente en el widget, texto fantasma, tablero. TUI y Studio reutilizan los métodos.
- Cada mecanismo entra tras una ablación en PublicBench; si no mejora, no se activa (principio 7 del plan).
- Cierra F4.02–F4.09 (F4.01 y F4.10 ya están hechas), F8.16–F8.18, F8.20–F8.22, F8.64 y F3.12.
