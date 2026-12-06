# Hoja de ruta: PublicCode por encima de VS Code

Plan en formato OpenSpec. Cada carpeta de `changes/` es un cambio con `proposal.md` (por qué y qué),
`design.md` (cómo, si hay decisiones), `tasks.md` (pasos) y `specs/<capacidad>/spec.md` (requisitos
con escenarios comprobables). Se valida con `openspec validate --all --strict`.

## 1. Punto de partida (`main` el 2026-12-06, versión 1.1.0)

| Área | Lo que hay | Lo que falta para competir |
|---|---|---|
| Núcleo | 20 crates, ~43 000 líneas de Rust; demonio en reposo 7,6 MB | `pcode-store` es mínimo; no hay vigilancia de archivos |
| Agente | bucle con política, auditoría, puntos de control, memoria, preguntas, 3 proveedores, 4 agentes externos, flujos con DAG; tool `contexto` (F4.01), BM25 (F4.05a), catálogo de tools (F4.10), tools de LSP (F8.09a-b) | compactación, memoria por facetas, búsqueda híbrida, router (resto de F4); edición en línea y sugerencias |
| IDE nativo (`pcode-ide`) | ~6 900 líneas: explorador, pestañas, buscar, ir a línea, números, problemas, LSP, git básico, terminal por órdenes, depurador, temas y fragmentos de extensiones, remoto, abrir carpeta | el editor es un `egui::TextEdit` sobre un `String`: resalta y maqueta **el archivo entero en cada fotograma**; sin multicursor, plegado, vista dividida ni archivos grandes |
| Lenguajes (`pcode-lsp`) | definición, referencias, hover y diagnósticos | completado, firma, renombrar, acciones, formato, tokens semánticos, pistas (F8.06–F8.08, F9.32–F9.34) |
| Terminal | `terminal.run` (una orden, salida por eventos) | no es un terminal: sin PTY, sin programas interactivos |
| Depurar y tests | `pcode-dap` con debugpy: pasos y variables (F9.21) | más adaptadores, pila, evaluación, explorador de tests (F8.13, F8.14, F9.41) |
| Git | estado, preparar, diff, commit, marcas de cambios en el margen, mensaje generado (F8.37) | blame, ramas, conflictos, preparar por trozos, PR |
| Extensiones | `pcode-extensions`: temas, fragmentos y lenguajes de `.vsix` y de Open VSX (F9.19, F9.20, F9.40; ADR-0012) | sintaxis con los temas, plugins con permisos (MCP, WASM), migración |
| Studio web | un único `index.html` de 2 467 líneas | módulos y tests (F8.01); `apps/ui` solo tiene los tipos generados |
| Seguridad | N1 (namespaces + overlay), política, auditoría encadenada | Landlock, seccomp y proxy de red (F2.04, F2.05, F2.19, F2.20); secretos y política gestionada (F12) |
| Medición | presupuesto de rendimiento en la CI (F8.34, F9.17), memoria del IDE (F9.27) | **la línea base de PublicBench nunca se midió** (F0.03, F0.04); sin latencia por tecla ni comparación con VS Code |
| Plan | 626 tareas en `tareas/plan/F<n>.toml`, 144 hechas, con estados `sustituida`, `descartada` y `esbozo` | fases F10 (TUI y CLI del agente), F11 (flujos), F12 (seguridad) y F13 (este plan, p2) pendientes |

### Cómo encaja con el plan de `tareas/`

OpenSpec dice **qué** y **por qué**; `tareas/plan/` dice **cómo**, en tareas de un agente pequeño. Cada línea de
`tasks.md` cita entre paréntesis la tarea del plan que la cubre; las que no citan ninguna se convierten en
tareas nuevas de la fase F13 en adelante. Lo que ya está hecho en `main` aparece marcado `[x]`.

| Cambio | Tareas del plan que ya lo cubren en parte |
|---|---|
| p1 | F0.03, F0.04, F3.13 |
| p2 | F13.01–F13.04, F8.02–F8.04, F8.51, F8.55, F8.56, F9.30, F9.37, F9.39, F9.42, F9.43 |
| p3 | F8.06–F8.09, F9.32–F9.34 |
| p4 | F8.13, F8.14, F8.63, F9.41 |
| p5 | F5.14, F8.10–F8.12, F8.25, F8.33, F8.61, F8.62 |
| p6 | F3.12, F4.02–F4.09, F8.16–F8.18, F8.20–F8.22, F8.64, F9.35 |
| p7 | F8.32, F9.44 |
| p8 | F2.04, F2.05, F2.19, F2.20, F7.01, F8.01, F8.27–F8.31, F8.35, F8.36, F9.22, F9.25, F9.49 |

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
   (fase F13 en adelante) con `toca` y `acepta`, y ejecuta `tools/tareas/generar.py`.
3. Los agentes hacen las tareas según `AGENTS.md`; cada una termina con su `acepta` en verde.
4. Al acabar el cambio: `openspec archive <cambio>`, que mueve sus requisitos a `openspec/specs/`.

## 5. Decisiones

| Decisión | Estado |
|---|---|
| `ropey` y `notify` | aceptadas en ADR-0013 |
| `portable-pty` y `vte` (terminal, p4) | ADR-0014, pendiente |
| `wasmi` y motor TextMate (p7) | ADR-0015, pendiente |
| macOS | fuera por ahora: AGENTS.md §8 solo contempla Linux y Windows |
| Studio web | se mantiene como cliente remoto y móvil; la inversión de editor va al IDE nativo |
| App Tauri y `apps/ui` en React (F5.12–F5.21) | sustituidas en main por Studio y el IDE nativo (ADR-0011) |
| Extensiones de VS Code | solo lo declarativo (ADR-0012); lo demás por LSP, DAP, MCP y plugins propios |
