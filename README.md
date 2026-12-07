# Mando

Convierte uno o varios iPhones (o cualquier móvil con navegador) en mandos Xbox 360
virtuales. El PC ejecuta un servidor, crea un mando virtual por cada dispositivo
conectado y cada dispositivo lo controla por WiFi desde una webapp táctil.

En este repositorio viven dos versiones y **solo una se puede descargar hoy**:

| Versión | Plataforma | Estado |
|---|---|---|
| `mando.exe` | Windows 10/11 x64 | Publicada en [Releases](https://github.com/verdulife/mando/releases) |
| Mando en Rust | Linux x86_64 | Funciona de punta a punta, **todavía sin publicar**: no hay etiqueta ni artefacto descargable |

## Capturas

<p align="center">
  <img src="assets/mando.png" alt="Mando táctil" width="320">
  <br>
  <strong>Webapp táctil</strong> — desde el navegador del iPhone
</p>

<br>

<p align="center">
  <img src="assets/admin.png" alt="Panel de administración" width="500">
  <br>
  <strong>Panel de administración</strong> — desde el navegador del PC
</p>

## Qué puedes descargar hoy

Descarga `mando.exe` desde la sección [Releases](https://github.com/verdulife/mando/releases)
y ejecútalo. No hay nada que instalar aparte:

- **Primera ejecución:** si ViGEmBus no está instalado, Mando lo instala solo
  (requiere permisos de administrador — el programa se re-lanzará solo si hace falta).
- **Ejecuciones posteriores:** Mando arranca directamente, ya sea a mano o con el
  inicio automático de Windows.

### Características de la versión de Windows

- Webapp táctil con joysticks, ABXY, shoulders, triggers, SELECT/START.
- Soporte multi-mando: cada dispositivo tiene su propio mando virtual y aparece en
  Windows como un controlador Xbox 360 real (compruébalo en `joy.cpl`).
- Panel de administración web en `/admin` con código QR para conectar rápido.
- Descubrimiento mDNS (`mando.local`) — si no hay Bonjour, se conecta por IP local.
- Feedback sonoro (Web Audio API) y visual (glow radial + neón interior) al pulsar.
- PWA: se puede añadir a la pantalla de inicio del iPhone.
- Tray icon en la bandeja de Windows con inicio automático opcional.
- Sonido y vibración configurables por dispositivo desde el panel admin.
- Layouts intercambiables (Xbox, GameBoy, Arcade, Fighter, Racing, Shooter) y editor
  visual de layouts con arrastrar y soltar.

## Cómo usar (Windows)

1. Ejecuta `mando.exe` (el icono aparece en la bandeja del sistema).
2. Conecta el PC y los dispositivos a la misma red WiFi.
3. El panel de admin se abre automáticamente (o haz clic en el icono de la bandeja →
   "Abrir panel").
4. Escanea el código QR o escribe la URL en el navegador del móvil.
5. Usa los controles táctiles.
6. Para verificar: abre `joy.cpl` (Win + R → `joy.cpl`) — aparecerá un controlador
   Xbox 360 por cada dispositivo conectado.

También puedes abrir la webapp desde el PC en `http://localhost:7355`.

## Linux: qué hay y qué falta

La versión de Linux está escrita en Rust y **todavía no se ha publicado**. No hay
etiqueta, ni release, ni artefacto que puedas descargar: si la quieres probar hoy,
tienes que compilarla (ver [Desarrollo](#desarrollo-linux-rust)). Nada de lo que sigue
ha pasado por una instalación en una máquina limpia, así que tómalo como lo que
hará cuando se publique, no como algo ya probado en la tuya.

### Qué hará

- Crear uno o varios mandos Xbox 360 reales en Linux mediante `/dev/uinput`, sin
  driver propio ni módulo de kernel que instalar. Steam, Proton y los juegos los
  reconocen como un mando Xbox 360 de verdad.
- Un mando por dispositivo conectado, igual que en Windows.
- Panel de administración con la IP del PC y un código QR como vía principal para
  conectar el móvil, y `mando.local` como comodidad adicional si el equipo tiene
  Avahi. Sin Avahi se sigue conectando por IP: nunca es un requisito.
- La vibración que pida un juego llega al móvil.
- Los mandos no se quedan con botones pulsados al desconectar: al cerrarse el
  dispositivo, el kernel suelta todo solo.
- Tu configuración se migra sola: `~/.config/mando/config.toml` lleva su propia
  versión, y un fichero de una versión anterior se reescribe **una vez**, al
  cargarlo, en la forma actual, sin perder nada —nombres de dispositivos, layouts
  recordados, idioma, sonido, vibración y el layout por defecto—, dejando la copia
  de lo anterior en `config.toml.v1.bak` al lado. Un fichero ilegible o corrupto no
  impide arrancar: se usan los valores por defecto y el registro lo dice.

### Qué hará el instalador

Un único archivo, `mando-installer.sh`, sin configuración técnica:

- **Qué instala:** el binario en `/usr/local/bin/mando`, la regla de udev que da
  acceso a `/dev/uinput` sin añadir a nadie a ningún grupo, el fichero que hace que
  el módulo `uinput` se cargue al arrancar, y una **sola** entrada de autostart
  (`/etc/xdg/autostart/mando.desktop`) para que el servidor arranque al entrar en el
  escritorio. No instala además una unidad `systemd --user`: serían dos mecanismos
  para lo mismo y el servidor podría arrancar dos veces.
- **Qué te pide:** tu contraseña **una sola vez**, con `pkexec` o `sudo`, y solo
  para los pasos que la necesitan. No se ejecuta como root: si lo lanzas con
  `sudo`, se para y te pide que lo ejecutes con tu usuario normal.
- **Qué comprueba antes de dar la instalación por buena:** ejecuta la prueba
  funcional (`mando doctor --probe-pad`), que crea un mando real, espera su
  identidad de Xbox 360, escribe un botón y un eje, lo destruye y falla si el
  dispositivo sobrevive o si el kernel rechaza un evento. Si esa prueba falla, la
  instalación falla con el diagnóstico delante y **no** deja el autostart
  registrado. Las siete comprobaciones del entorno (módulo `uinput`, `/dev/uinput`,
  permisos, Avahi, puerto libre, cortafuegos y autostart) las imprime
  `mando doctor` cuando lo ejecutes tú.
- **Qué conserva:** tu configuración de `~/.config/mando` no se toca nunca.
  Reejecutarlo es la forma de actualizar.
- **Cómo se deshace:** `mando uninstall` borra las cuatro rutas que escribe el
  instalador —el binario, la regla de udev, el fichero del módulo y la entrada de
  autostart— y **conserva** tu configuración. Si hay un Mando en marcha, le pide
  que se detenga (la misma salida que «Salir») antes de tocar nada; pide
  privilegios una sola vez y solo para las rutas que los necesitan; no toca ningún
  otro fichero; y si Mando no está instalado lo dice y termina bien. Para borrar
  también tu configuración: `mando uninstall --purge`, que antes de borrarla dice
  exactamente lo que se pierde (nombres, layouts recordados, idioma, sonido,
  vibración, layout por defecto y los layouts que hayas creado).
- **Requisitos:** Linux x86_64, `udevadm`, `curl` o `wget`, `sha256sum`, y `pkexec`
  (paquete `polkit`) o `sudo`.
- **Qué no hace:** no añade actualizaciones automáticas; reejecutarlo es la forma
  de actualizar, y `mando uninstall` la de deshacer.

Cuando se publique, se usará así:

```bash
bash mando-installer.sh            # instalar
bash mando-installer.sh --dry-run  # ver el plan sin tocar nada
```

También habrá un `mando.AppImage` para probarlo sin instalar. En cada arranque
comprueba si `/dev/uinput` es utilizable y, si no lo es, ofrece arreglarlo con
`mando doctor --fix-udev` (la misma ruta de permisos que el instalador).

## Requisitos

- Windows 10/11 x64 para `mando.exe`.
- Linux x86_64 para la versión en Rust.
- Opcional: resolvedor mDNS/Bonjour en Windows, o Avahi en Linux, para usar
  `mando.local`.

## Desarrollo (Linux, Rust)

```bash
cargo run -p xtask -- ci            # fmt + clippy -D warnings + todos los tests
cargo run -p mando-app -- serve     # servidor en el puerto 7355
cargo run -p mando-app -- doctor    # ¿puede este equipo crear mandos?
```

- El puerto se cambia con `--port` (o `MANDO_PORT`): `cargo run -p mando-app -- --port 7400`.
- `mando doctor --fix-udev` instala la regla de udev si falta; `--probe-pad` hace la
  prueba funcional del mando (crea uno real y lo destruye).
- `mando uninstall` deshace lo que instaló el instalador (con `--prefix DIR`, la
  instalación escalonada de ese directorio; con `--purge`, también tu
  configuración) y `--dry-run` enseña lo que borraría sin tocar nada.
- Los estilos se generan con `web/build-css.sh` (CLI de Tailwind fijada en
  `.css-engine/`). No se usa Bun para eso.
- Para empaquetar: `bash install.sh --version vX.Y.Z --dry-run` enseña el plan del
  instalador sin tocar el sistema, y `scripts/build-appimage.sh` monta el AppImage a
  partir de un binario estático.

## Desarrollo (Windows, Bun — congelado)

La versión publicada sigue en el árbol de Bun y **no recibe funciones nuevas**:

```powershell
git clone https://github.com/verdulife/mando.git
cd mando
bun install
bun run dev
```

Por defecto escucha en el puerto `7355`. Puedes cambiarlo con:

```powershell
$env:PORT=8080; bun run dev
```

### Compilar el ejecutable de Windows

```powershell
bun run build
```

Genera `dist/mando.exe` con todo embebido (webapp, ViGEmClient.dll e instalador de
ViGEmBus).

## Lanzar un release

```powershell
git tag v0.1.0
git push origin v0.1.0
```

La etiqueta dispara dos flujos de trabajo: uno compila y publica `mando.exe`, y el
otro prepara los artefactos de Linux. El segundo **nunca se ha ejecutado**, así que
todavía no hay ningún release de Linux.

## Notas

- **Firewall:** la primera vez que lo ejecutes, Windows puede pedir permisos de red.
  Acepta.
- **mDNS:** si `mando.local` no funciona, usa la IP local que muestra el panel de
  administración. En Linux, sin Avahi, pasa lo mismo y se conecta por IP.
- **Anti-virus:** el ejecutable de Windows puede dar falsos positivos por no estar
  firmado. Es normal.
- **Portabilidad:** `mando.exe` es autocontenido — puedes copiarlo a cualquier
  carpeta y ejecutarlo.
