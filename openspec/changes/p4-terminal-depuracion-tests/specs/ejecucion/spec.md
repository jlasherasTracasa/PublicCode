## ADDED Requirements

### Requirement: Terminal interactiva con PTY
El sistema SHALL ofrecer terminales conectadas a una pseudoterminal del equipo donde corre el demonio, capaces de ejecutar programas interactivos a pantalla completa.

#### Scenario: Programa a pantalla completa
- **WHEN** se ejecuta un programa que usa la pantalla alternativa y se sale de él
- **THEN** se pinta correctamente y al salir se restaura el contenido anterior de la terminal

#### Scenario: Redimensionar
- **WHEN** cambia el tamaño del panel
- **THEN** el proceso recibe el nuevo número de filas y columnas

#### Scenario: Windows
- **WHEN** se abre una terminal en Windows
- **THEN** arranca PowerShell sobre ConPTY y acepta entrada

### Requirement: Salida acotada
El demonio SHALL limitar la memoria por terminal y descartar salida intermedia cuando el cliente no la consume, sin bloquearse.

#### Scenario: Salida sin fin
- **WHEN** una orden emite salida continua durante 10 s
- **THEN** la memoria del demonio no crece más allá del tope por terminal y la terminal sigue respondiendo a Ctrl+C

### Requirement: Sesiones que sobreviven al cliente
Una terminal SHALL seguir viva al cerrar el cliente y recuperarse con su pantalla al reconectar.

#### Scenario: Reabrir el IDE
- **WHEN** se cierra el IDE con una orden larga en marcha y se vuelve a abrir
- **THEN** la terminal aparece con la pantalla actual y la orden sigue ejecutándose

### Requirement: Enlaces a archivos
La terminal SHALL detectar rutas con línea y columna en la salida y abrirlas en el editor al pulsarlas.

#### Scenario: Error del compilador
- **WHEN** la salida contiene `src/main.rs:12:5` y se pulsa
- **THEN** el editor abre ese archivo con el cursor en la línea 12, columna 5

### Requirement: Depuración por DAP
El sistema SHALL depurar programas mediante adaptadores DAP configurables: puntos de ruptura, pasos, pila de llamadas, variables y evaluación de expresiones.

#### Scenario: Parar en un punto de ruptura
- **WHEN** se lanza una sesión con un punto de ruptura en una línea alcanzable
- **THEN** la ejecución se detiene ahí, el editor marca la línea y el panel muestra pila y variables

#### Scenario: Punto de ruptura condicional
- **WHEN** el punto de ruptura tiene la condición `i == 3`
- **THEN** la ejecución solo se detiene cuando se cumple

#### Scenario: Adaptador no instalado
- **WHEN** se intenta depurar y el adaptador no está en el PATH
- **THEN** no se lanza nada y se muestra la orden para instalarlo

### Requirement: Explorador de tests
El sistema SHALL descubrir los tests del proyecto, ejecutarlos por test, archivo o conjunto, y mostrar el resultado de cada uno en un árbol y en el margen del editor.

#### Scenario: Un test falla
- **WHEN** se ejecutan los tests de un archivo y uno falla
- **THEN** ese test aparece con ✗, su mensaje se ve en su línea y los demás con ✓

#### Scenario: Reejecutar fallidos
- **WHEN** se elige «ejecutar fallidos»
- **THEN** solo se lanzan los tests que fallaron la última vez

### Requirement: Tareas con detección de problemas
El sistema SHALL ejecutar tareas declaradas por el proyecto y convertir los errores de su salida en entradas del panel de Problemas.

#### Scenario: Compilación con errores
- **WHEN** la tarea de compilar termina con dos errores de `rustc`
- **THEN** el panel de Problemas lista los dos con archivo y línea

#### Scenario: Proyecto con configuración de VS Code
- **WHEN** existe `.vscode/tasks.json` y no hay `.pcode/tareas.toml`
- **THEN** sus tareas aparecen disponibles sin modificar ese archivo

### Requirement: Origen de las órdenes en la auditoría
Toda orden ejecutada SHALL quedar en la auditoría con su origen, persona o agente, y la política SHALL aplicarse a las del agente.

#### Scenario: El agente lee la terminal
- **WHEN** el agente pide leer una terminal y la política exige aprobación
- **THEN** la petición espera en la cola de aprobaciones
