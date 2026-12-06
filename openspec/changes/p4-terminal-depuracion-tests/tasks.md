Entre paréntesis, la tarea de `tareas/plan/` que la cubre o lo que ya hay en main. La terminal del IDE
(F9.12) ejecuta órdenes sueltas con `terminal.run`; la de §1 la sustituye por una PTY.

## 1. Terminal

- [ ] 1.1 ADR-0014: `portable-pty` y `vte`; añadirlas a AGENTS.md §7 (coordinador)
- [ ] 1.2 `pcode-protocol`: `pty.open`, `pty.write`, `pty.resize`, `pty.close`, `pty.list`, `pty.snapshot` y evento `pty.data`
- [ ] 1.3 `pcode-server/src/pty.rs`: procesos con PTY, agrupación de salida, tope de pendientes, cierre al terminar
- [ ] 1.4 Rejilla VT en el demonio (`vte`): colores, atributos, cursor, pantalla alternativa, regiones de desplazamiento, título
- [ ] 1.5 IDE: widget de terminal (pinta la rejilla, teclado completo, ratón, selección, copiar y pegar con pegado entre corchetes)
- [ ] 1.6 (F8.63) Varias terminales, dividir, renombrar; historial con desplazamiento y búsqueda
- [ ] 1.7 Enlaces `archivo:línea:columna` y URL detectados y clicables
- [ ] 1.8 Reconexión: al reabrir el IDE se recupera cada terminal con `pty.snapshot`
- [ ] 1.9 Integración de shell (marcas de inicio y fin de orden) para saltar entre órdenes y saber el código de salida
- [ ] 1.10 Windows: ConPTY con PowerShell y `cmd`; prueba de humo en la CI
- [ ] 1.11 Studio web y `pcode remoto` usan los mismos métodos

## 2. Tareas

- [ ] 2.1 `.pcode/tareas.toml`: orden, directorio, entorno, grupo (compilar, probar, ejecutar), detector de problemas
- [ ] 2.2 Detectores de problemas para `cargo`, `rustc`, `gcc`, `tsc`, `eslint`, `pytest` → panel de Problemas
- [ ] 2.3 Importar `.vscode/tasks.json` (lectura) y Ctrl+Mayús+B para la tarea de compilar

## 3. Depurador (DAP)

- [x] 3.0 Crate `pcode-dap` (transporte y sesión) y métodos `debug.start|continue|next|stepIn|stepOut|variables|stop` con debugpy; panel en `pcode-ide/src/debug.rs` (F9.21)
- [ ] 3.1 Adaptador DAP falso con guion para tests en `pcode-dap`
- [ ] 3.2 (F8.13) `[depurar.<lenguaje>]` en la configuración y valores de serie para lldb-dap, Delve y js-debug además de debugpy
- [ ] 3.3 (F8.13) Completar los métodos `debug.*`: `attach`, `setBreakpoints` con condición, `pause`, `stackTrace`, `scopes`, `evaluate`
- [ ] 3.4 IDE: puntos de ruptura en el margen (condición, contador, registro), línea actual, barra de control
- [ ] 3.5 IDE: paneles de pila, variables (árbol perezoso), expresiones vigiladas y consola de depuración
- [ ] 3.6 Valores en línea y al pasar el ratón durante una parada
- [ ] 3.7 Importar `.vscode/launch.json` (lectura); configuraciones en `.pcode/depurar.toml`
- [ ] 3.8 `doctor` y el panel dicen qué adaptador falta y cómo instalarlo

## 4. Tests

- [ ] 4.1 (F8.14) `pcode-server/src/tests.rs`: adaptadores `cargo test`, `pytest`, `vitest` y `go test` → `test.discovered` y `test.result`
- [ ] 4.2 (F9.41) IDE: árbol de tests, ejecutar uno, un archivo, los fallidos o todos; duración y salida por test
- [ ] 4.3 Marcas ✓ ✗ ⏳ en el margen y mensaje del fallo en línea
- [ ] 4.4 «Depurar test» lanza la sesión DAP correspondiente
- [ ] 4.5 Ejecución al guardar opcional (apagada en el perfil ligero)

## 5. Agente

- [ ] 5.1 Tool `terminal_leer` (últimas N líneas de una terminal, con aprobación) y «✦ Arreglar» desde un test fallido o una excepción del depurador
- [ ] 5.2 Auditoría: origen `persona` o `agente` en cada orden ejecutada
