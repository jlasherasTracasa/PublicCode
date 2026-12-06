## ADDED Requirements

### Requirement: Revisión por trozo de cada turno
El sistema SHALL mostrar los cambios de cada turno del agente como trozos frente al punto de control y permitir aceptar o rechazar cada uno por separado.

#### Scenario: Rechazar un trozo
- **WHEN** un turno cambia dos trozos de un archivo y se rechaza el segundo
- **THEN** el archivo conserva el primero, el segundo vuelve a su contenido anterior y la auditoría registra el rechazo

#### Scenario: Rechazo que rompe
- **WHEN** rechazar un trozo introduce un error que el servidor de lenguaje detecta
- **THEN** la tarjeta del turno lo muestra

### Requirement: Aceptación ejecutable por turno
Una petición SHALL poder llevar una orden de aceptación, y el turno MUST NOT darse por terminado mientras esa orden no devuelva 0 o se agote el presupuesto.

#### Scenario: La orden falla
- **WHEN** el agente declara que ha terminado y la orden de aceptación devuelve distinto de 0
- **THEN** el turno continúa con la salida comprimida del fallo como contexto

#### Scenario: Presupuesto agotado
- **WHEN** se agota el presupuesto sin que la orden pase
- **THEN** la tarjeta marca el turno como no aceptado y enseña la última salida

### Requirement: Edición en línea
El sistema SHALL transformar la selección según una instrucción y presentar el resultado como diff dentro del editor antes de aplicarlo.

#### Scenario: Aceptar
- **WHEN** se acepta la propuesta
- **THEN** se aplica como una sola transacción que un deshacer revierte

#### Scenario: Cancelar
- **WHEN** se pulsa Esc mientras el modelo responde
- **THEN** la petición al proveedor se cancela y el texto no cambia

### Requirement: Sugerencias que no estorban
Las sugerencias mientras se escribe SHALL ser cancelables, no bloquear nunca el pintado y estar apagadas por defecto en el perfil ligero.

#### Scenario: Seguir escribiendo
- **WHEN** se teclea mientras hay una sugerencia en curso
- **THEN** la petición anterior se cancela y el carácter aparece en el fotograma siguiente

#### Scenario: Latencia
- **WHEN** el proveedor falso responde al instante
- **THEN** el texto fantasma aparece en ≤ 300 ms p95 contando el antirrebote

#### Scenario: Perfil ligero
- **WHEN** el perfil de recursos es `ligero` y no se ha configurado nada
- **THEN** no se envía ninguna petición de sugerencia

### Requirement: Agentes en paralelo aislados
El sistema SHALL ejecutar varias sesiones a la vez, cada una en su sandbox o árbol de trabajo, sin que una vea los cambios sin integrar de otra.

#### Scenario: Dos sesiones tocan el mismo archivo
- **WHEN** dos sesiones modifican el mismo archivo
- **THEN** el tablero avisa del solape antes de integrar y la segunda integración se revalida con su `acepta`

#### Scenario: Cerrar el IDE
- **WHEN** se cierra el IDE con sesiones en marcha
- **THEN** siguen ejecutándose y al reabrir el tablero muestra su estado actual

### Requirement: Comparar backends
El sistema SHALL lanzar la misma petición en varios backends y presentar, por cada uno, su diff, el resultado de la aceptación, los tokens y el coste.

#### Scenario: Tres backends
- **WHEN** se elige «probar con varios» con tres backends y una orden de aceptación
- **THEN** se ven tres resultados comparables y solo se integra el que la persona elige

### Requirement: Búsqueda de código local
El agente SHALL disponer de una búsqueda híbrida por texto y símbolos sobre un índice local incremental, sin red.

#### Scenario: Archivo modificado
- **WHEN** cambia un archivo
- **THEN** solo ese archivo se reindexa y la siguiente búsqueda refleja el cambio

### Requirement: Memoria verificada
El sistema SHALL guardar experiencia de tareas anteriores solo cuando su aceptación pasó, e invalidar la memoria de un archivo cuando su contenido cambia.

#### Scenario: Tarea fallida
- **WHEN** una tarea termina sin pasar su `acepta`
- **THEN** no se guarda ningún episodio de ella

### Requirement: Mejoras demostradas
Un mecanismo de contexto, memoria o enrutado SHALL activarse por defecto solo si mejora PublicBench `smoke` frente a la base.

#### Scenario: Ablación sin mejora
- **WHEN** la ablación de un mecanismo no mejora la aceptación a la primera ni los tokens por tarea
- **THEN** queda disponible pero apagado, y el resultado se anota en `docs/evaluacion.md`

### Requirement: Coste visible y acotado
El sistema SHALL mostrar tokens y coste por turno, sesión y día, y detener una sesión que supere su presupuesto.

#### Scenario: Presupuesto de sesión
- **WHEN** una sesión alcanza su presupuesto en euros
- **THEN** se detiene con código de salida 3 y lo indica en la tarjeta
