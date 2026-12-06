## ADDED Requirements

### Requirement: Contribuciones declarativas de un .vsix
El sistema SHALL instalar desde un `.vsix` los temas, iconos, gramáticas, fragmentos, configuración de lenguaje y atajos, y MUST NOT ejecutar ningún código que contenga.

#### Scenario: Extensión de tema
- **WHEN** se instala un `.vsix` que solo aporta un tema de color
- **THEN** el tema aparece en el selector y aplicarlo cambia interfaz y sintaxis

#### Scenario: Extensión con código
- **WHEN** el `.vsix` declara `main`
- **THEN** se instalan sus contribuciones declarativas, no se ejecuta nada y se lista lo ignorado

### Requirement: Integridad de lo instalado
Cada extensión instalada SHALL quedar registrada con su versión y su SHA-256, y la auditoría SHALL detectar cualquier diferencia.

#### Scenario: Archivo alterado
- **WHEN** se modifica un archivo de una extensión instalada y se ejecuta `pcode extensiones auditar`
- **THEN** la orden sale con código distinto de 0 y nombra la extensión

### Requirement: Permisos declarados y aplicados
Un plugin ejecutable SHALL declarar sus capacidades en el manifiesto, la persona SHALL verlas antes de instalar y el motor MUST denegar cualquier acción no declarada.

#### Scenario: Lectura no declarada
- **WHEN** un plugin sin la capacidad `leer` intenta leer un archivo del proyecto
- **THEN** la operación falla y queda registrada en la auditoría

#### Scenario: Red no declarada
- **WHEN** un plugin intenta conectar a un dominio que no declaró
- **THEN** la conexión se deniega

#### Scenario: La política restringe más
- **WHEN** el manifiesto pide `escribir` y la política del proyecto lo prohíbe
- **THEN** el plugin se instala sin esa capacidad y la pantalla de permisos lo indica

### Requirement: Límites de recursos de un plugin
Un plugin WASM SHALL ejecutarse con un tope de cómputo y de memoria, y superarlo SHALL detenerlo sin afectar al IDE.

#### Scenario: Bucle sin fin
- **WHEN** un plugin entra en un bucle infinito
- **THEN** se detiene al agotar su tope y el IDE sigue respondiendo

### Requirement: Paquetes de lenguaje
Un paquete de lenguaje SHALL poder aportar resaltado, servidor de lenguaje, depurador y adaptador de tests mediante un manifiesto, sin código en el proceso del IDE.

#### Scenario: Lenguaje nuevo
- **WHEN** se instala un paquete para un lenguaje sin soporte de serie
- **THEN** sus archivos se resaltan y, si el servidor está instalado, hay completado y diagnósticos

### Requirement: Migración desde VS Code
El sistema SHALL importar ajustes, atajos y fragmentos de usuario de VS Code y generar un informe que diga, por cada extensión instalada, cómo queda cubierta o que no tiene equivalente.

#### Scenario: Informe de equivalencias
- **WHEN** se ejecuta `pcode migrar vscode` con extensiones instaladas en VS Code
- **THEN** el informe clasifica cada una como declarativa, LSP/DAP, función propia o sin equivalente

#### Scenario: VS Code no instalado
- **WHEN** no existe el directorio de configuración de VS Code
- **THEN** la orden lo dice y termina sin cambiar nada

### Requirement: Origen permitido
Las extensiones SHALL instalarse solo desde un archivo local o desde Open VSX, pasando por la política de red.

#### Scenario: Sin red permitida
- **WHEN** la política no permite el dominio de Open VSX
- **THEN** la instalación remota se deniega y la instalación desde archivo sigue funcionando
