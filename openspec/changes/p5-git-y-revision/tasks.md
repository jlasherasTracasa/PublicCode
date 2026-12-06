## 1. Demonio

- [ ] 1.1 Mover lo de git de `workspace.rs` a `git.rs`; salida de `git` siempre en formato porcelana y con tiempo máximo
- [ ] 1.2 `git.branches`, `git.checkout`, `git.createBranch`, `git.deleteBranch` (borrar con aprobación)
- [ ] 1.3 `git.fetch`, `git.pull` (solo avance rápido por defecto) y `git.push` con aprobación; nunca forzado
- [ ] 1.4 `git.stageHunk`, `git.unstageHunk`, `git.discardHunk` y variantes por líneas (aplican un parche con `git apply --cached`)
- [ ] 1.5 `git.log` (paginado, por archivo y por rango de líneas), `git.show` y `git.blame`
- [ ] 1.6 `git.stash` (guardar, listar, aplicar, borrar)
- [ ] 1.7 `git.conflicts` y `git.resolve`: las tres versiones de cada archivo en conflicto y marcar resuelto
- [ ] 1.8 `git.worktrees` (listar, crear, quitar) enlazado con las sandboxes N0
- [ ] 1.9 Evento `git.changed` a partir de la vigilancia de archivos de p2

## 2. IDE

- [ ] 2.1 Vista de diff unificada y lado a lado sobre el widget de editor, con resaltado y diff dentro de la línea
- [ ] 2.2 Preparar, quitar y descartar por trozo y por selección; descartar pide confirmación
- [ ] 2.3 Marcas en el margen con vista previa del cambio y revertir trozo
- [ ] 2.4 Blame en línea (apagable) y panel de historial de archivo y de selección
- [ ] 2.5 Selector de rama en la barra de estado; traer, enviar y sincronizar con contadores ↑↓
- [ ] 2.6 Grafo de commits sencillo y detalle de un commit
- [ ] 2.7 Editor de conflictos en tres paneles: aceptar uno, otro, ambos o editar el resultado
- [ ] 2.8 «✦ Resolver conflicto»: propuesta del agente mostrada como diff, nunca aplicada sola
- [ ] 2.9 Mensaje de commit generado (ya existe, F8.37) integrado en la caja de commit

## 3. Revisión de PR

- [ ] 3.1 `github.prs`, `github.pr`, `github.prDiff`, `github.comment`, `github.review` mediante `gh`; sin `gh`, se explica cómo instalarlo
- [ ] 3.2 IDE: lista de PR, diff con comentarios en línea y enviar revisión (con aprobación)
- [ ] 3.3 «✦ Revisar PR»: hallazgos del agente como comentarios en borrador que la persona filtra antes de publicar
- [ ] 3.4 Crear un PR desde la rama actual con título y descripción generados

## 4. Otros clientes

- [ ] 4.1 TUI: revisar el diff del turno y aceptar o revertir por archivo y por trozo (cierra F8.25)
- [ ] 4.2 Studio web: preparar por trozos y selector de rama
