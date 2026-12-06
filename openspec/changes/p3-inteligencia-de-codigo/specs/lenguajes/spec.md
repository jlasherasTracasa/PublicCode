## ADDED Requirements

### Requirement: Completado
El sistema SHALL ofrecer completado del servidor de lenguaje mientras se escribe, filtrar en local al seguir tecleando y aplicar la edición elegida con sus ediciones adicionales en una sola transacción.

#### Scenario: Elegir una propuesta con importación
- **WHEN** se acepta una propuesta que trae una edición adicional de importación
- **THEN** se insertan el símbolo y la importación, y un solo deshacer quita ambos

#### Scenario: Respuesta antigua
- **WHEN** llega una respuesta de completado para una versión del documento que ya cambió
- **THEN** se descarta y no se muestra

#### Scenario: Latencia
- **WHEN** el servidor falso responde al instante
- **THEN** la lista aparece en ≤ 100 ms p95 en el equipo de referencia

### Requirement: Sincronización incremental
El cliente SHALL enviar al servidor solo los rangos cambiados, con posiciones en UTF-16.

#### Scenario: Carácter fuera del plano básico
- **WHEN** se edita después de un emoji en la misma línea
- **THEN** la columna enviada cuenta el emoji como dos unidades

### Requirement: Renombrar y acciones con deshacer
Renombrar un símbolo o aplicar una acción de código SHALL modificar todos los archivos afectados de forma atómica y crear un punto de control que lo deshaga entero.

#### Scenario: Renombrar en tres archivos
- **WHEN** se renombra un símbolo usado en tres archivos y después se deshace el punto de control
- **THEN** los tres archivos vuelven a su contenido anterior

#### Scenario: Fallo a medias
- **WHEN** uno de los archivos no se puede escribir
- **THEN** no se modifica ninguno y se informa del error

### Requirement: Formato
El sistema SHALL formatear el documento o la selección con el servidor de lenguaje y, si está activado, al guardar, sin mover el cursor de su posición lógica.

#### Scenario: Formato al guardar
- **WHEN** `formato_al_guardar` está activo y se guarda un archivo mal sangrado
- **THEN** el archivo guardado está formateado y el cursor sigue en el mismo símbolo

### Requirement: Degradación sin servidor
Cuando no hay servidor para un lenguaje, el sistema SHALL seguir ofreciendo esquema, símbolos y plegado con tree-sitter y proponer la orden de instalación del servidor.

#### Scenario: Servidor no instalado
- **WHEN** se abre un archivo Python sin ningún servidor de Python en el PATH
- **THEN** el esquema funciona y el panel de servidores muestra cómo instalar uno

### Requirement: Límites de recursos
El gestor SHALL respetar `lsp_max` y `lsp_inactivo_min`, y mostrar la memoria de cada servidor.

#### Scenario: Supera el máximo
- **WHEN** `lsp_max = 1` y se abre un archivo de un segundo lenguaje
- **THEN** se para el servidor menos usado antes de arrancar el nuevo

### Requirement: El agente consulta el servidor de lenguaje
El agente SHALL disponer de tools para diagnósticos, definición, referencias y símbolos, sujetas a la política, y recibir tras cada turno los diagnósticos nuevos que introdujo.

#### Scenario: El turno rompe la compilación
- **WHEN** un turno introduce un error que el servidor detecta
- **THEN** la tarjeta de cambios lo lista y el turno siguiente lo recibe como contexto

#### Scenario: Renombrar desde el agente
- **WHEN** el agente llama a `renombrar` y la política exige aprobación
- **THEN** la petición queda en la cola de aprobaciones y no se aplica hasta decidir
