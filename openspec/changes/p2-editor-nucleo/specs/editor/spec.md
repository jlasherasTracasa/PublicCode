## ADDED Requirements

### Requirement: Coste por tecla independiente del tamaño
El editor SHALL procesar y pintar una pulsación en un tiempo que no dependa del tamaño del archivo: p95 ≤ 16 ms por fotograma en el equipo de referencia.

#### Scenario: Archivo pequeño
- **WHEN** IDEBench ejecuta `teclear-1000` en un archivo de 1 000 líneas
- **THEN** el p95 por fotograma es ≤ 16 ms

#### Scenario: Archivo de 100 MB
- **WHEN** IDEBench ejecuta `teclear-1000` en un archivo de 100 MB
- **THEN** el p95 por fotograma es ≤ 16 ms y la memoria del IDE no supera el tamaño del archivo más 150 MB

### Requirement: Ediciones como transacciones reversibles
Toda modificación del texto SHALL ser una transacción que se puede invertir, y deshacer SHALL restaurar el texto y las selecciones anteriores.

#### Scenario: Deshacer con varios cursores
- **WHEN** se escribe «x» con tres cursores y se pulsa deshacer una vez
- **THEN** desaparecen las tres «x» y los tres cursores vuelven a su posición

#### Scenario: Rama de deshacer conservada
- **WHEN** se deshace un cambio, se escribe otro y se pide el estado anterior del árbol
- **THEN** el cambio deshecho sigue siendo alcanzable

### Requirement: Selecciones múltiples
El editor SHALL admitir varios cursores y selecciones simultáneos, añadidos con Alt+clic, con «siguiente coincidencia» y con selección en columna, y fusionar los que se solapen.

#### Scenario: Siguiente coincidencia
- **WHEN** el cursor está sobre `foo` y se pulsa Ctrl+D dos veces
- **THEN** quedan seleccionadas las dos primeras apariciones de `foo`

### Requirement: Resaltado incremental que no bloquea
El resaltado SHALL calcularse con tree-sitter de forma incremental fuera del hilo de la interfaz, y el pintado SHALL usar el último resultado disponible sin esperar.

#### Scenario: Tecla durante el análisis
- **WHEN** se escribe mientras el análisis de un archivo de 50 000 líneas está en curso
- **THEN** el carácter aparece en el fotograma siguiente y el resaltado se actualiza después

#### Scenario: Lenguaje sin gramática
- **WHEN** se abre un archivo cuyo lenguaje no tiene gramática instalada
- **THEN** se muestra como texto plano sin error

### Requirement: Plegado y vistas
El editor SHALL permitir plegar bloques, dividir la vista sobre el mismo buffer y comparar dos archivos lado a lado.

#### Scenario: Dos vistas del mismo archivo
- **WHEN** se divide la vista y se escribe en una
- **THEN** la otra muestra el cambio en el mismo fotograma

### Requirement: No pisar cambios externos
El guardado SHALL fallar si el archivo cambió en disco desde que se leyó, y el IDE SHALL ofrecer comparar, recargar o sobrescribir.

#### Scenario: El agente cambió el archivo
- **WHEN** hay cambios locales sin guardar y el agente escribe el mismo archivo
- **THEN** el IDE avisa, no pierde ninguna de las dos versiones y muestra la comparación

#### Scenario: Sin cambios locales
- **WHEN** un archivo abierto sin cambios locales cambia en disco
- **THEN** el editor lo recarga conservando la posición del cursor

### Requirement: Recuperación tras un cierre inesperado
El IDE SHALL guardar los cambios sin guardar en una copia de recuperación y ofrecer restaurarlos al volver a abrir.

#### Scenario: Proceso terminado a la fuerza
- **WHEN** el IDE muere con cambios sin guardar de más de 2 s de antigüedad y se vuelve a abrir
- **THEN** ofrece restaurarlos y el texto restaurado coincide con el que había

### Requirement: Órdenes y atajos configurables
Toda acción del editor SHALL ser una orden con identificador, disponible en la paleta y reasignable en `keybindings.toml`, con los atajos de VS Code como valor de serie.

#### Scenario: Reasignar un atajo
- **WHEN** `keybindings.toml` asigna `editor.duplicarLinea` a Ctrl+Mayús+D
- **THEN** esa combinación duplica la línea y la paleta la muestra junto a la orden

#### Scenario: Conflicto
- **WHEN** dos órdenes del mismo contexto tienen la misma combinación
- **THEN** el IDE avisa al cargar y nombra las dos órdenes
