## Context

El demonio ya ejecuta órdenes y emite su salida por SSE. El IDE puede estar en otra máquina
(`pcode remoto`), así que procesos, PTY y adaptadores de depuración deben vivir junto al código, en
el demonio; el cliente solo pinta.

## Goals / Non-Goals

**Goals:** terminal interactiva correcta en Linux y Windows; depurar Python, Rust, Go y JS/TS; tests con resultado por caso.
**Non-Goals:** multiplexor tipo tmux; emular Sixel o imágenes; grabar sesiones.

## Decisions

| Tema | Elegido | Por qué | Descartado |
|---|---|---|---|
| PTY | `portable-pty` en el demonio | una sola API para Unix y ConPTY | `nix::openpty` (solo Linux y `nix` está limitada a `pcode-sandbox`) |
| Estado de pantalla | el demonio guarda una rejilla VT por terminal y la sirve al reconectar | reabrir el IDE no pierde la sesión; el cliente remoto recupera la pantalla | estado solo en el cliente |
| Transporte de datos | SSE con trozos en base64 y agrupación de 8 ms; entrada por JSON-RPC | reutiliza lo que hay | WebSocket: transporte nuevo para ganar poco |
| Contrapresión | tope de bytes pendientes por terminal; si se supera se descarta salida intermedia y se avisa | `yes` no tumba al demonio | cola sin límite (prohibido por AGENTS.md §3.8) |
| Analizador VT | `vte` (tabla de estados) + rejilla propia | analizador probado, pequeño | escribirlo a mano; `alacritty_terminal` (pesado) |
| DAP | cliente en el demonio, un proceso de adaptador por sesión, configuración en `[depurar.<lenguaje>]` | mismo patrón que LSP | incrustar depuradores |
| Tests | adaptadores que traducen la salida de cada herramienta a eventos `test.result`; preferencia por formatos de máquina (`--format json`, `--junitxml`) | sin dependencia nueva por lenguaje | protocolo propio por plugin (llega con p7) |
| Configuración de VS Code | se leen `tasks.json` y `launch.json` como entrada, se convierten a nuestro formato, nunca se escriben | migración sin fricción | ignorarlos |

## Risks / Trade-offs

- ConPTY tiene rarezas (redimensionado, secuencias) → pruebas de humo en el trabajo de Windows de la CI.
- Los adaptadores DAP varían → fixtures con guiones grabados por adaptador y un adaptador falso para tests.
- La persona puede ejecutar en la terminal lo que la política prohíbe al agente → es intencionado; se documenta, y la auditoría distingue origen `persona` de `agente`.
- Dos dependencias nuevas (`portable-pty`, `vte`) → ADR-0013.

## Open Questions

- ¿Las terminales persisten al reiniciar el demonio? Propuesta: no; solo al cerrar el cliente.
