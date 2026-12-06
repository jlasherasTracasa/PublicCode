Entre paréntesis, la tarea de `tareas/plan/` que la cubre o lo que ya hay en main. La fase F12 del plan
(secretos, política gestionada, modo sin red, `no_leer`, entorno de `bash`) complementa la §1 y no se repite aquí.

## 1. Sandbox y seguridad

- [ ] 1.1 (F2.04) Landlock dentro de N1 con `pcode __sandbox-exec` (F2.04); se salta solo si el núcleo no lo admite y lo dice
- [ ] 1.2 (F2.05) Seccomp con lista de llamadas denegadas y límites de CPU, memoria y procesos (F2.05)
- [ ] 1.3 `pcode-netproxy`: proxy CONNECT en socket Unix con lista de dominios y auditoría (F2.19)
- [ ] 1.4 Puente TCP→Unix dentro de la sandbox y modo de red `Filtered` (F2.20)
- [ ] 1.5 Red teaming de skills y plugins: exfiltración, instalación de paquetes, órdenes ocultas (F7.01); casos en `bench/seguridad.jsonl`
- [ ] 1.6 `pcode doctor` informa del nivel de aislamiento efectivo (N0, N1, N1+Landlock+seccomp) y por qué
- [ ] 1.7 El conjunto `seguridad` corre en la CI en cada cambio de `pcode-sandbox`, `pcode-policy` o `pcode-extensions`

## 2. IDE en todos los sistemas

- [ ] 2.1 Wayland nativo como característica con carga dinámica y caída a X11 (F9.22)
- [x] 2.2 Sin OpenGL: aviso claro y modo software automático (F9.26)
- [ ] 2.3 HiDPI y escala de interfaz; varias ventanas del mismo demonio
- [ ] 2.4 Trabajo de CI en Windows que compila y arranca `pcode-ide` con un guion de IDEBench
- [x] 2.5a Lanzador del sistema: `pcode lanzador instalar|quitar` (F9.23)
- [ ] 2.5 Asociación de archivos con el IDE

## 3. Accesibilidad e idiomas

- [ ] 3.1 AccessKit en el IDE: árbol, pestañas, editor (línea actual y selección), paneles y diálogos (F9.22)
- [ ] 3.2 Recorrido completo solo con teclado, con foco visible; test que recorre todas las órdenes de la paleta
- [ ] 3.3 Temas de alto contraste con comprobación automática de contraste AA; movimiento reducido
- [ ] 3.4 Catálogo i18n único compartido por IDE, TUI, CLI y Studio; inglés completo; test que falla si falta una clave (F8.36)

## 4. Remoto

- [ ] 4.1 `pcode remoto`: reconexión con espera creciente y tope, sin perder sesiones ni terminales
- [ ] 4.2 Reenvío de puertos: detectar los que abre el proyecto y ofrecer traerlos
- [ ] 4.3 Contenedores: leer `devcontainer.json` y lanzar el demonio dentro (Docker o Podman), sin escribir el archivo
- [ ] 4.4 WSL: detectar distribuciones y abrir un proyecto de WSL desde el IDE de Windows (F5.27)
- [ ] 4.5 TLS autofirmado y emparejamiento por QR para clientes fuera de loopback (F8.30); notificaciones en el APK (F8.29)

## 5. Espacios de trabajo y sesión

- [ ] 5.1 Espacio de trabajo con varias carpetas; cada una con su configuración y su política (F8.31)
- [x] 5.2 `pcode ide [ruta]`, recientes y último proyecto (F9.24)
- [ ] 5.2b (F9.49) «Abrir carpeta…» y «Abrir reciente» desde el IDE
- [ ] 5.3 Restaurar sesión: pestañas, cursores, disposición, terminales vivas y sesiones de agente

## 6. Entrega

- [x] 6.0 Release e instalador con `pcode-ide` al lado de `pcode` (F9.18); `install.sh --local` y `tools/actualizar-local.sh` (F9.45, F9.47)
- [ ] 6.1 (F8.27) Paquetes `.deb`, `.rpm`, AppImage, `.msi` y manifiesto de winget
- [ ] 6.2 Binarios para Linux aarch64 y Windows ARM64 (F8.28)
- [ ] 6.3 `pcode actualizar`: verificación de firma, instalación atómica y vuelta atrás si la nueva versión no arranca
- [ ] 6.4 Informe de fallos local: al caer, se guarda traza y contexto en `.pcode/fallos/` y se ofrece adjuntarlo a una incidencia; nada sale solo
- [ ] 6.5 Releases periódicas con CHANGELOG y etiqueta tras cada cambio de OpenSpec archivado (F9.25)

## 7. Studio web

- [ ] 7.1 Partir `web/index.html` en módulos servidos por el demonio, con tests (F8.01)
- [ ] 7.2 Paridad mínima con el IDE para uso remoto y móvil: sesiones, aprobaciones, diff por trozos, terminal
