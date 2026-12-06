# Hoja de ruta: PublicCode por encima de VS Code

Plan en formato OpenSpec. Cada carpeta de `changes/` es un cambio con `proposal.md` (por qué y qué),
`design.md` (cómo, si hay decisiones), `tasks.md` (pasos) y `specs/<capacidad>/spec.md` (requisitos
con escenarios comprobables). Se valida con `openspec validate --all --strict`.

## 1. Punto de partida (analizado el 2026-12-06, versión 1.1.0)

| Área | Lo que hay | Lo que falta para competir |
|---|---|---|
| Núcleo | 17 crates, ~33 600 líneas de Rust, ~495 tests; demonio en reposo 7,6 MB | `pcode-store` es mínimo (201 líneas); no hay vigilancia de archivos |
| Agente | bucle con política, auditoría, puntos de control, memoria, preguntas, 3 proveedores, 4 agentes externos, flujos con DAG | casi toda la F4 (contexto, búsqueda híbrida, router) y toda la F6 sin hacer |
| IDE nativo (`pcode-ide`) | 2 632 líneas: explorador, pestañas, buscar, git básico, terminal por órdenes, agente | el editor es un `egui::TextEdit` sobre un `String`: resalta y maqueta **el archivo entero en cada fotograma**; sin multicursor, plegado, vista dividida ni archivos grandes |
| Lenguajes (`pcode-lsp`) | definición, referencias, hover y diagnósticos | completado, firma, renombrar, acciones, formato, tokens semánticos, pistas |
| Terminal | `terminal.run` (una orden, salida por eventos) | no es un terminal: sin PTY, sin programas interactivos |
| Depurar y tests | nada | DAP, explorador de tests, tareas |
| Git | estado, preparar, diff, commit | blame, ramas, conflictos, preparar por trozos, PR |
| Extensiones | nada | temas, gramáticas, fragmentos, plugins con permisos |
| Studio web | un único `index.html` de 2 467 líneas | módulos y tests (F8.01); `apps/ui` solo tiene los tipos generados |
| Seguridad | N1 (namespaces + overlay), política, auditoría encadenada | Landlock, seccomp y proxy de red (F2.04, F2.05, F2.19, F2.20) |
| Medición | `tools/bench/rendimiento.py`, eval de reglas e inyección | **la línea base de PublicBench nunca se midió** (F0.03 y F0.04 sin informe); el presupuesto de rendimiento no está en la CI |
| Plan | 199 tareas en `plan.toml`, 85 informes | ningún informe de F9 aunque su código está en `main`; `AGENTS.md §5` lista crates y apps que no existen (`pcode-memory`, `pcode-mcp`, `pcode-client`, `pcode-acp`, `apps/desktop`, `apps/vscode`); `docs/PLAN.md §2` dice que un IDE propio es no-objetivo y ADR-0011 dice lo contrario |

## 2. Qué significa «mejor que VS Code»

No se gana copiando: VS Code tiene más de diez años y decenas de miles de extensiones. Se gana donde
su arquitectura (Electron + anfitrión de extensiones en Node) no puede seguir, y se iguala lo
imprescindible para que nadie tenga que volver.

| Eje | VS Code (medido en docs/ligero.md o conocido) | Objetivo de PublicCode | Cambio |
|---|---|---|---|
| Memoria con un proyecto abierto | ~1,4 GB, 24 procesos | ≤ 150 MB sin contar el servidor de lenguaje, ≤ 3 procesos | p1, p2 |
| Arranque hasta poder escribir | segundos en el equipo de referencia | ≤ 500 ms | p1, p2 |
| Latencia tecla → pantalla | variable | p95 ≤ 16 ms, también en archivos de 100 MB | p2 |
| Agentes | un asistente por extensión, sin aislamiento | varios agentes en paralelo, cada uno en su sandbox, con política, auditoría y deshacer por turno | p6 |
| «Terminado» | lo dice el modelo | lo decide una orden (`acepta`) | ya hecho; p6 lo lleva al editor |
| Remoto | servidor de Node en el destino | un binario de pocos MB por SSH | p8 |
| Seguridad de extensiones | acceso total al sistema | permisos declarados y WASM aislado | p7 |
| Editor, LSP, depurador, terminal, git | completos | paridad en lo que se usa a diario | p2 a p5 |
| Catálogo de extensiones | enorme | **no se iguala**: se cubre con LSP, DAP, MCP, tree-sitter y lo declarativo de los `.vsix` | p7 |

Los umbrales son provisionales hasta que `p1-base-medible` mida a los dos en el mismo equipo.

## 3. Orden de los cambios

| Orden | Cambio | Entrega | Depende de |
|---|---|---|---|
| 1 | `p1-base-medible` | plan y repo coherentes, línea base y banco contra VS Code en la CI | — |
| 2 | `p2-editor-nucleo` | editor propio: buffer en cuerda, pintado por ventana, tree-sitter, multicursor | p1 |
| 3 | `p3-inteligencia-de-codigo` | LSP completo en el IDE y como tools del agente | p2 |
| 4 | `p4-terminal-depuracion-tests` | terminal real (PTY), depurador DAP, explorador de tests | p2 |
| 5 | `p5-git-y-revision` | blame, ramas, conflictos, trozos, PR | p2 |
| 6 | `p6-agente-nativo` | edición en línea, sugerencias, agentes en paralelo, contexto y memoria | p3, p5 |
| 7 | `p7-extensiones` | `.vsix` declarativo, plugins WASM con permisos, importar ajustes de VS Code | p2, p3 |
| 8 | `p8-plataforma-y-confianza` | endurecer la sandbox, remoto, accesibilidad, Wayland, recuperación, releases | p1 |

p3, p4 y p5 son independientes entre sí y pueden ir en paralelo. p8 puede empezar al acabar p1.
El hito «uso diario sin VS Code» llega con p2 a p5; el hito «mejor que VS Code» con p6 y los números de p1.

## 4. Cómo se ejecuta

1. Se revisa y aprueba un cambio (`openspec show <cambio>`).
2. El coordinador convierte cada línea de `tasks.md` en una `[[tarea]]` de `tareas/plan.toml`
   (fase F10 en adelante) con `toca` y `acepta`, y ejecuta `tools/tareas/generar.py`.
3. Los agentes hacen las tareas según `AGENTS.md`; cada una termina con su `acepta` en verde.
4. Al acabar el cambio: `openspec archive <cambio>`, que mueve sus requisitos a `openspec/specs/`.

## 5. Decisiones que necesita el propietario

| Decisión | Propuesta |
|---|---|
| Dependencias nuevas (hoy fuera de AGENTS.md §7) | `ropey` (buffer), `portable-pty` (terminal), `notify` (vigilar archivos), `wasmi` (plugins); un ADR por cada una |
| macOS | fuera por ahora: AGENTS.md §8 solo contempla Linux y Windows |
| Studio web | se mantiene como cliente remoto y móvil; la inversión de editor va al IDE nativo |
| App Tauri y `apps/ui` en React (F5.12–F5.21) | cancelarlas: el IDE nativo las sustituye (ADR-0011) |
