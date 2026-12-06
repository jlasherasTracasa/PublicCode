## Why

El panel de git del IDE prepara archivos enteros, enseña un diff y hace commit. Faltan las
operaciones con las que se trabaja de verdad (ramas, traer y enviar, preparar por trozos, blame,
historial, conflictos) y la revisión, que es justo donde un editor con agentes debe destacar: cada
turno del agente es un cambio que hay que leer, aceptar o rechazar con precisión.

## What Changes

- Métodos `git.*` nuevos en el demonio: ramas, cambiar, crear, traer, enviar (con aprobación),
  guardar temporalmente, historial, blame, preparar y descartar **por trozo y por línea**.
- IDE: vista de diff propia (unificada y lado a lado) sobre el widget de p2, con trozos preparables;
  blame en línea; historial de archivo y de línea; grafo de commits sencillo.
- Resolución de conflictos en tres paneles (lo suyo, lo nuestro, resultado) con «✦ resolver» que
  propone y nunca aplica sin confirmación.
- Revisión de pull requests de GitHub por `gh`: lista, diff, comentarios en línea y aprobación.
- Árboles de trabajo (`git worktree`): un agente por árbol, visibles y conmutables desde el IDE.

Fuera: otros sistemas de control de versiones; alojar repositorios; `rebase` interactivo.

Éxito: un día de trabajo completo (rama, cambios, preparar por trozos, commit, enviar, resolver un
conflicto, revisar un PR) sin salir del IDE ni tocar la línea de órdenes.

## Capabilities

### New Capabilities
- `git`: control de versiones y revisión de cambios desde los clientes, con la lógica en el demonio.

### Modified Capabilities

Ninguna.

## Impact

- `crates/pcode-server` (módulo `git.rs` separado de `workspace.rs`), `pcode-protocol`.
- `crates/pcode-ide/src/git.rs` y vistas nuevas; Studio y TUI reutilizan los métodos.
- Se sigue invocando al binario `git` (y `gh`): sin dependencias nuevas. Toda operación que publica pasa por la cola de aprobaciones.
- Cierra F8.10, F8.11, F8.12, F8.25, F8.33, F8.61 y F8.62.
