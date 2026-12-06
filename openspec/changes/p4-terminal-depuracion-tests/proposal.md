## Why

Lo que el IDE llama terminal es `terminal.run`: lanza una orden y muestra su salida. No hay
pseudoterminal, así que no funcionan una shell interactiva, `vim`, `htop`, un REPL ni nada que pida
entrada. Tampoco hay depurador ni explorador de tests (F8.13, F8.14 y F9.21 pendientes). Son tres de
las cinco cosas que se usan a diario en VS Code.

## What Changes

- **Terminal real**: PTY gestionada por el demonio (`pty.open|write|resize|close`, evento `pty.data`),
  emulador VT en el cliente (colores, cursor, pantalla alternativa, ratón), varias terminales,
  historial acotado, enlaces `archivo:línea` clicables, y sesiones que sobreviven a cerrar el IDE.
- **Depurador**: cliente DAP en el demonio (`dap.*`) con adaptadores declarados en configuración
  (debugpy, CodeLLDB/lldb-dap, Delve, js-debug); puntos de ruptura (condicionales y de registro),
  pasos, pila, variables, expresiones vigiladas y consola.
- **Tests**: descubrimiento y ejecución por adaptadores (`cargo test`, `pytest`, `vitest`, `go test`)
  con resultado por test, marcas ✓ ✗ en el margen, reejecutar fallidos y depurar un test.
- **Tareas**: `.pcode/tareas.toml` (compilar, ejecutar, vigilar) con detección de errores en la salida
  que alimenta el panel de Problemas; se importa `.vscode/tasks.json` y `launch.json` cuando existen.
- El agente puede leer la terminal seleccionada, y «✦ Arreglar» actúa sobre un test fallido o una
  parada del depurador.

Fuera: depuración remota por adjuntar a contenedores; perfiles de rendimiento; cobertura.

Éxito: `vim` y `htop` funcionan dentro del IDE; una sesión de debugpy para en un punto de ruptura y
muestra variables; `cargo test` marca cada test en el margen.

## Capabilities

### New Capabilities
- `ejecucion`: terminal con PTY, depuración DAP, explorador de tests y tareas del proyecto.

### Modified Capabilities

Ninguna.

## Impact

- Nuevos módulos en `pcode-server` (`pty.rs`, `dap.rs`, `tests.rs`, `tasks.rs`) y tipos en `pcode-protocol`.
- `crates/pcode-ide`: `terminal.rs` se reescribe; paneles de depuración y tests.
- Dependencia `portable-pty` (ADR nuevo; cubre Linux y ConPTY en Windows). El emulador VT se escribe a mano o con `vte` (decidir en el ADR).
- La política de `pcode-policy` se aplica a las órdenes del agente, no a lo que teclea la persona.
