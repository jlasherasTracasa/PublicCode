## Why

Para ser la herramienta por defecto no basta con funciones: hay que poder fiarse de ella. La sandbox
N1 aísla disco y red pero no tiene Landlock, seccomp ni red filtrada (F2.04, F2.05, F2.19, F2.20
pendientes); el IDE solo corre sobre X11 y no es accesible; el acceso remoto no tiene TLS ni
emparejamiento; y no hay canal de actualización firmado para el IDE ni paquetes nativos. Son las
cosas que se notan el día que fallan.

## What Changes

- **Sandbox endurecida**: Landlock, seccomp y límites de recursos dentro de N1; proxy de salida con
  lista de dominios y red `Filtered`; red teaming de skills y plugins.
- **IDE en todas partes**: Wayland nativo, modo software automático sin OpenGL, pantallas HiDPI y
  varias ventanas; Windows probado en la CI con el IDE.
- **Accesibilidad**: AccessKit (lector de pantalla), todo con teclado, contraste AA, tamaño de
  interfaz ajustable y movimiento reducido.
- **Idiomas**: inglés completo en IDE, CLI, TUI y Studio; catálogo único para más idiomas.
- **Remoto de primera**: `pcode remoto` con reconexión automática, reenvío de puertos detectado,
  contenedores de desarrollo (`devcontainer.json` de solo lectura) y WSL; TLS autofirmado y
  emparejamiento por QR para el APK.
- **Varios proyectos**: espacios de trabajo con varias carpetas y ventanas, recientes y restauración
  de sesión (pestañas, terminales, disposición).
- **Entrega**: `.deb`, `.rpm`, AppImage, `.msi` y winget; aarch64; actualización firmada con vuelta
  atrás; informe de fallos local (sin telemetría hacia fuera).
- **Studio web**: partir el `index.html` de 2 467 líneas en módulos con tests (F8.01), como cliente
  remoto y móvil.

Fuera: macOS; servicio en la nube; telemetría remota.

Éxito: el conjunto `seguridad` del banco pasa con Landlock y seccomp activos; el IDE arranca en
Wayland, en Windows y sin GPU; una actualización rota vuelve sola a la versión anterior.

## Capabilities

### New Capabilities
- `plataforma`: aislamiento reforzado, compatibilidad de sistemas, accesibilidad, remoto, espacios de trabajo y entrega.

### Modified Capabilities

Ninguna.

## Impact

- `pcode-sandbox` (Landlock, seccomp), nuevo `pcode-netproxy`, `pcode-policy`.
- `pcode-ide` (características `wayland`, `accesskit`), `pcode-cli/src/remote.rs`, `pcode-server` (TLS, espacios de trabajo, sesión).
- `.github/workflows/{ci,release}.yml`, `packaging/`, `install.sh`, `install.ps1`.
- Dependencias ya permitidas «cuando la tarea lo diga»: `landlock`, `seccompiler`. TLS: `rustls` ya llega con `reqwest`; generar certificados requiere decidir en ADR.
- Cierra F2.04, F2.05, F2.19, F2.20, F7.01, F8.01, F8.27–F8.31, F8.35, F8.36, F9.22, F9.25 y F9.49 (F9.18, F9.23, F9.24 y F9.26 ya están hechas).
