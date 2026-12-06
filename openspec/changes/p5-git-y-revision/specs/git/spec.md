## ADDED Requirements

### Requirement: Preparar por trozos
El sistema SHALL permitir preparar, quitar de preparado y descartar cambios por trozo y por líneas seleccionadas.

#### Scenario: Preparar un trozo de dos
- **WHEN** un archivo tiene dos trozos cambiados y se prepara el primero
- **THEN** `git diff --cached` contiene solo el primero y `git diff` solo el segundo

#### Scenario: Descartar pide confirmación
- **WHEN** se pide descartar un trozo
- **THEN** no se modifica el archivo hasta que la persona confirma

### Requirement: Operaciones que publican pasan por aprobación
Enviar, borrar una rama o publicar una revisión SHALL requerir aprobación explícita, y el sistema MUST NOT ejecutar nunca un envío forzado.

#### Scenario: Enviar
- **WHEN** se llama a `git.push`
- **THEN** la operación queda en la cola de aprobaciones y solo se ejecuta al aceptarla

#### Scenario: Envío forzado
- **WHEN** una petición incluye una opción de forzado
- **THEN** el demonio la rechaza con un error y no ejecuta `git`

### Requirement: Ramas y sincronización
El sistema SHALL listar, crear y cambiar de rama, traer cambios y mostrar cuántos commits hay por delante y por detrás del remoto.

#### Scenario: Cambiar de rama con cambios sin guardar
- **WHEN** hay cambios locales que chocan con la rama de destino
- **THEN** el cambio no se hace y se ofrece guardar temporalmente o cancelar

### Requirement: Blame e historial
El sistema SHALL mostrar el autor, la fecha y el commit de cada línea y el historial de un archivo o de un rango de líneas.

#### Scenario: Blame en línea
- **WHEN** el cursor está en una línea de un archivo versionado
- **THEN** al final de la línea se ve autor, antigüedad y asunto del commit

### Requirement: Resolución de conflictos
El sistema SHALL presentar cada conflicto con las dos versiones y el resultado, y permitir aceptar una, otra, ambas o editar.

#### Scenario: Aceptar ambas
- **WHEN** en un conflicto se elige «ambas»
- **THEN** el resultado contiene las dos versiones sin marcadores y el archivo puede marcarse resuelto

#### Scenario: Propuesta del agente
- **WHEN** se pide «✦ Resolver conflicto»
- **THEN** la propuesta se muestra como diff y el archivo no cambia hasta aceptarla

### Requirement: Revisión de pull requests
El sistema SHALL listar los PR del repositorio, mostrar su diff con los comentarios en su línea y permitir comentar y enviar una revisión.

#### Scenario: Sin `gh`
- **WHEN** `gh` no está instalado o no tiene sesión
- **THEN** el panel explica cómo instalarlo e iniciar sesión y no falla

#### Scenario: Hallazgos del agente
- **WHEN** se pide «✦ Revisar PR»
- **THEN** los hallazgos aparecen como borradores y ninguno se publica sin que la persona lo elija

### Requirement: Árboles de trabajo por agente
El sistema SHALL listar los árboles de trabajo del repositorio y a qué agente o sesión pertenece cada uno.

#### Scenario: Dos agentes en paralelo
- **WHEN** dos sesiones trabajan en árboles distintos
- **THEN** el IDE muestra ambos con su rama y sus cambios, y permite abrir cualquiera
