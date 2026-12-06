## ADDED Requirements

### Requirement: Plan y repositorio coherentes
El plan SHALL describir el repositorio tal como es: toda tarea con informe tiene sus archivos, todo crate citado en `AGENTS.md` existe y toda tarea que no se va a hacer está marcada como cancelada con su motivo.

#### Scenario: Un crate citado no existe
- **WHEN** `AGENTS.md §5` nombra un crate que no está en `crates/`
- **THEN** el test `plan_y_repo_coherentes` falla y dice cuál

#### Scenario: Tarea cancelada
- **WHEN** una tarea de `plan.toml` tiene `estado = "cancelada"` sin `motivo`
- **THEN** `tools/tareas/generar.py --comprobar` sale con código distinto de 0

### Requirement: Línea base de PublicBench versionada
El repositorio SHALL contener el resultado del conjunto `smoke` con opencode y con `pcode` usando el mismo modelo, con aceptación a la primera, intentos, tokens y tiempo por tarea.

#### Scenario: Comparar un cambio del arnés
- **WHEN** se ejecuta `pcode bench smoke --comparar bench/base/publicbench.json`
- **THEN** la salida da la diferencia de aceptación a la primera y de tokens por tarea aceptada frente a la base

### Requirement: IDEBench reproducible
El sistema SHALL medir el IDE nativo con guiones de entrada deterministas y producir, por guion, la mediana de primera ventana, el p95 de milisegundos por fotograma y la memoria PSS del árbol de procesos.

#### Scenario: Medir sin pantalla
- **WHEN** se ejecuta `tools/bench/idebench.py medir` en un equipo sin `DISPLAY`
- **THEN** arranca Xvfb, mide y escribe un JSON con todos los guiones

#### Scenario: Comparar con VS Code
- **WHEN** `code` está en el PATH y se ejecuta `idebench.py comparar`
- **THEN** la tabla incluye arranque y memoria de VS Code junto a los de PublicCode en el mismo equipo

#### Scenario: VS Code no instalado
- **WHEN** `code` no está en el PATH
- **THEN** la comparación omite sus columnas, lo dice en la salida y termina con código 0

### Requirement: Presupuesto de rendimiento obligatorio
La CI SHALL rechazar un cambio que empeore más de un 20 % cualquier medida respecto a la base versionada o que supere un tope absoluto.

#### Scenario: Regresión de memoria
- **WHEN** un cambio sube la memoria en reposo del IDE por encima del tope
- **THEN** el trabajo `rendimiento` falla e indica la medida, el valor y el límite

### Requirement: Topes absolutos iniciales
En el equipo de referencia el sistema SHALL cumplir: demonio en reposo ≤ 15 MB, IDE con un proyecto abierto ≤ 150 MB sin servidores de lenguaje, primera ventana ≤ 500 ms.

#### Scenario: Comprobación antes de una release
- **WHEN** se ejecuta `idebench.py presupuesto` en el equipo de referencia
- **THEN** sale con 0 solo si los tres topes se cumplen
