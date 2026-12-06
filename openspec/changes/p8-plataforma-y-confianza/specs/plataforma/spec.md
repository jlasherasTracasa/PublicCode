## ADDED Requirements

### Requirement: Aislamiento reforzado
En Linux con soporte del núcleo, la sandbox SHALL aplicar Landlock y seccomp además de namespaces y overlay, y SHALL informar del nivel efectivo cuando alguno no esté disponible.

#### Scenario: Escritura fuera del proyecto
- **WHEN** una orden dentro de la sandbox intenta escribir fuera de las rutas permitidas
- **THEN** la escritura falla aunque el sistema de archivos lo permitiera

#### Scenario: Núcleo sin Landlock
- **WHEN** el núcleo no admite Landlock
- **THEN** la sandbox arranca sin él y `pcode doctor` indica el nivel efectivo y el motivo

### Requirement: Red filtrada
En modo `Filtered` la sandbox SHALL permitir conexiones salientes solo a los dominios de la lista y registrar cada intento en la auditoría.

#### Scenario: Dominio no permitido
- **WHEN** un proceso de la sandbox conecta a un dominio fuera de la lista
- **THEN** la conexión se rechaza y queda auditada con el dominio

### Requirement: Banco de seguridad obligatorio
Los cambios en sandbox, política o extensiones SHALL pasar el conjunto `seguridad` en la CI.

#### Scenario: Regresión de aislamiento
- **WHEN** un cambio permite una exfiltración que el conjunto cubre
- **THEN** la CI falla y nombra el caso

### Requirement: IDE en Wayland, X11, Windows y sin GPU
El IDE SHALL arrancar en Wayland, en X11 y en Windows, y cambiar a pintado por software con un aviso cuando no haya OpenGL utilizable.

#### Scenario: Sin aceleración
- **WHEN** OpenGL falla al crear el contexto
- **THEN** el IDE arranca en modo software y muestra un aviso una vez

#### Scenario: Wayland no disponible
- **WHEN** no se puede cargar la biblioteca de Wayland
- **THEN** el IDE usa X11 sin error

### Requirement: Accesibilidad
El IDE SHALL ser utilizable solo con teclado y exponer su interfaz a lectores de pantalla, con temas que cumplan contraste AA.

#### Scenario: Todas las órdenes alcanzables
- **WHEN** se recorre la paleta con el teclado
- **THEN** toda orden puede ejecutarse sin ratón

#### Scenario: Contraste
- **WHEN** se comprueban los pares de color de texto y fondo de un tema de serie
- **THEN** todos alcanzan la relación de contraste AA

### Requirement: Catálogo de idiomas completo
Todos los textos visibles SHALL salir de un catálogo compartido, completo en español e inglés.

#### Scenario: Clave sin traducir
- **WHEN** una clave existe en español y falta en inglés
- **THEN** el test del catálogo falla y nombra la clave

### Requirement: Remoto resistente
Una sesión remota SHALL recuperarse de un corte de red sin perder sesiones de agente ni terminales, con reintentos acotados.

#### Scenario: Corte breve
- **WHEN** la conexión SSH se corta y vuelve en menos de un minuto
- **THEN** el cliente se reconecta solo y las terminales y sesiones siguen como estaban

#### Scenario: Corte definitivo
- **WHEN** se agotan los reintentos
- **THEN** el cliente lo indica y ofrece reintentar, sin quedarse esperando sin límite

### Requirement: Acceso fuera de loopback cifrado y emparejado
El demonio MUST NOT aceptar clientes fuera de loopback sin TLS y sin un emparejamiento previo.

#### Scenario: Cliente sin emparejar
- **WHEN** un cliente de la red intenta conectar sin haberse emparejado
- **THEN** la conexión se rechaza

### Requirement: Restauración de la sesión de trabajo
Al reabrir un proyecto el IDE SHALL restaurar pestañas, posiciones de cursor, disposición de paneles, terminales vivas y sesiones de agente.

#### Scenario: Reabrir
- **WHEN** se cierra el IDE con tres pestañas y una terminal y se vuelve a abrir el proyecto
- **THEN** aparecen las tres pestañas con su cursor y la terminal con su contenido

### Requirement: Actualización segura
La actualización SHALL verificar la firma antes de instalar, sustituir los binarios de forma atómica y volver a la versión anterior si la nueva no arranca.

#### Scenario: Firma inválida
- **WHEN** el paquete descargado no supera la verificación
- **THEN** no se instala nada y se conserva la versión actual

#### Scenario: Versión que no arranca
- **WHEN** el binario nuevo falla en su comprobación de arranque
- **THEN** se restaura el anterior y se informa

### Requirement: Sin telemetría hacia fuera
El sistema MUST NOT enviar datos de uso ni de fallos a ningún servicio; los informes de fallo SHALL quedarse en el equipo hasta que la persona decida compartirlos.

#### Scenario: Fallo del IDE
- **WHEN** el IDE termina de forma inesperada
- **THEN** se guarda un informe local y no se abre ninguna conexión de red
