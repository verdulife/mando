# Migración de Mando a Rust (solo Linux)

Reescritura del servidor Bun → Rust manteniendo el protocolo del navegador, con
mando virtual Xbox 360 vía `/dev/uinput` y distribución en dos artefactos
autocontenidos (`install.sh` + AppImage). Rama `feat/rust-core`.

## Specs

**S1 — Reescritura en Rust, en una rama aparte.**
> "Vale, ahora me gustaría hacer una rama aparte donde empecemos prácticamente desde cero. La idea sería generar una aplicación en Rust. Si hace falta un framework o me recomiendas alguna librería en concreto, dímelo."

**S2 — Alcance: solo Linux, por ahora.**
> "Y por otro lado, quita por ahora la fase de Windows y la de macOS. Y nos vamos a centrar solo en Linux."

**S3 — Instalación sin configuración técnica.**
> "Esto tiene que ser un único instalador descargable con releases en GitHub sin ninguna configuración técnica. Es decir, el instalador tiene que autocontener sus dependencias y instalaciones en paralelo y hacerlo todo, con comprobaciones, con lo que haga falta."

**S4 — Descubrimiento sencillo y sin conflictos.**
> "Si vemos que lo del MDNS puede dar problemas, generamos un mando.localhost y el puerto. Tiene que ser algo sencillo, que no choque y no sea problemático."

Interpretación aceptada por el usuario tras la corrección técnica (ver L3):
`.localhost` es imposible para este caso porque RFC 6761 §6.3 lo resuelve a
`127.0.0.1` en el propio iPhone. Equivalente entregado: **IP + QR como vía
primaria**, `mando.local` vía Avahi por D-Bus como comodidad, y **nunca** se abre
el puerto 5353 para no chocar con `avahi-daemon`.

**S5 — Dos artefactos de empaquetado.**
> "Creo que si el empaquetado solo hacemos el.sh y el.appimage sería suficiente."
> "Quizá el punto RPM y el punto ZST los descartaría."

**S6 — Integridad de la descarga.**
> "Bueno, la integridad es así que me parece correcta"

Entregado: `SHA256SUMS` + attestation de procedencia de GitHub en cada release.

**S7 — El `install.sh` debe servir en cualquier distro.**
> "creo que el.sh puede utilizarse en cualquier distro [...] ya sea Ubuntu, Debian, Arch Linux, y el.appimage es la comodidad."

Entregado: binario estático `x86_64-unknown-linux-musl`, sin dependencias
compartidas, que es lo que hace válida esta afirmación.

## Tasks

| ID | Tarea | Specs | Ruta | Commit |
|---|---|---|---|---|
| T1 | Workspace de crates, `mando-core` con protocolo y mapeo de códigos, `mando-input` con el trait, servidor axum con `/health`, CLI con `doctor` | S1, S2 | inline | pendiente |
| T2 | ADRs 0001–0004 y este documento | S1–S7 | inline | pendiente |
| T3 | Verificación reproducible: `cargo xtask ci` (fmt + clippy `-D warnings` + tests) y `mando doctor` | S1 | inline | pendiente |
| T4 | WebSocket real: sesiones, `playerId` reciclados, `hello`/`settings`, paridad con la webapp actual | S1 | inline | ✔ L7 |
| T5 | Estáticos embebidos (`rust-embed`) + panel admin + QR, sin bundler | S1 | inline | pendiente |
| T6 | Descubrimiento: IP + QR primario, `mando.local` vía Avahi por D-Bus, sin abrir 5353 | S4 | inline | pendiente |
| T7 | Backend `uinput`: identidad Xbox 360, actor por dispositivo, gatillos analógicos | S2 | inline | pendiente |
| T8 | Vibración: force-feedback del kernel → mensaje al móvil | S2 | inline | pendiente |
| T9 | `mando doctor --fix-udev` completo (regla udev, módulo, prueba funcional con mando de prueba) | S3, S7 | inline | pendiente |
| T10 | Layouts y persistencia por dispositivo (arregla el bug de layout global) | S1 | inline | pendiente |
| T11 | Empaquetado: `install.sh`, AppImage, binario musl, `SHA256SUMS`, attestation, workflow de release | S3, S5, S6, S7 | inline | pendiente |
| T12 | Actualizar `AGENTS.md`/`ARCHITECTURE.md` para la variante Rust | S1 | inline | pendiente |

## Log

**L1 (petición original, verbatim):**
> "Vale, ahora me gustaría hacer una rama aparte donde empecemos prácticamente desde cero. La idea sería generar una aplicación en Rust. Si hace falta un framework o me recomiendas alguna librería en concreto, dímelo. Pero tenemos que generar un plan para migrar esta aplicación a Rust y que en primera instancia funcione para Linux. Luego ampliaríamos a Windows y a macOS. Lo que tenemos que centrarnos también mucho es en el tema de la instalación. Esto tiene que ser un único instalador descargable con releases en GitHub sin ninguna configuración técnica. Es decir, el instalador tiene que autocontener sus dependencias y instalaciones en paralelo y hacerlo todo, con comprobaciones, con lo que haga falta. Si quieres. Hazme un resumen o un plan de cómo me propones hacerlo de la manera más óptima y moderna, elegante, ordenada y esquemática."

**L2 (correcciones del usuario, verbatim):**
> "Vale, antes de que empecemos, te voy a hacer algunas correcciones. Si vemos que lo del MDNS puede dar problemas, generamos un mando.localhost y el puerto. Tiene que ser algo sencillo, que no choque y no sea problemático. Y el resto lo veo todo correcto. Creo que si el empaquetado solo hacemos el.sh y el.appimage sería suficiente. Bueno, la integridad es así que me parece correcta, pero lo digo porque creo que el.sh puede utilizarse en cualquier distro de Windows, ya sea Ubuntu, Debian, Arch Linux, y el.appimage es la comodidad. Entonces. Quizá el punto RPM y el punto ZST los descartaría. Dime si aquí me confundo con algo, pero creo que lo es correcto. Y por otro lado, quita por ahora la fase de Windows y la de macOS. Y nos vamos a centrar solo en Linux. Si tienes cualquier duda, me dices."

**L3 (corrección técnica del agente sobre `.localhost`):** RFC 6761 §6.3
resuelve todo `*.localhost` a `127.0.0.1`, incluido en iOS; `mando.localhost`
apuntaría al propio teléfono. Sustituido por IP + QR (primario) y `mando.local`
vía Avahi (secundario). Verificado en la máquina de desarrollo: `avahi-daemon`
ya ocupa el puerto 5353, por lo que una librería mDNS con socket propio chocaría.

**L4 (verificación T1, 2026-12-05):** `cargo build --workspace` limpio;
`cargo run -p xtask -- ci` (fmt + clippy `-D warnings` + tests) verde con 24
tests; `mando doctor` en la máquina de desarrollo con las cinco comprobaciones en
verde (módulo `uinput` cargado, `/dev/uinput` escribible, Avahi activo, puerto
7355 libre); `serve --port 7399` responde `{"status":"ok","version":"0.1.0",
"port":7399,"protocol":1}` y devuelve 404 en rutas desconocidas.

**L5 (decisión):** el frontend no se reescribe (ADR 0001). La paridad con la
webapp actual es el criterio de salida de T4 y T5.

**L6 (frontera de slices, 2026-12-05):** T1–T3 se entregaron en dos commits,
por encima de la rebanada de ~400 líneas: `f504813` (workspace, 4 crates y
xtask) y `dce435f` (plan y ADRs). 1434 líneas autoradas en total, con tests y
documentación incluidas en el mismo slice que el comportamiento que describen.
Las tareas siguientes vuelven a rebanadas de ~400 líneas, y T11 (empaquetado)
será su propio slice por tocar entrega y CI.

**L7 (verificación T4, 2026-12-05):** WebSocket, sesiones y paridad entregados.
`cargo run -p xtask -- ci` verde con **47 tests** (18 core, 4 input, 15 sesiones,
3 health, 7 WebSocket sobre socket real). Paridad comprobada contra el código
del frontend, no contra una suposición: `mando-gamepad.js` envía
`{type:'button_down'|'button_up', button}`, `{type:'axis', axis, value}` y
`{type:'device_info', userAgent, platform, maxTouchPoints, isIOS, layout}`, y
lee `hello`/`settings` con `soundEnabled` y `vibrationEnabled`; las cuatro formas
tienen test. Cubierto además: reciclado del `playerId` al desconectar, liberación
de botones y ejes del cliente que se va, `POST /api/clients/:id/settings` con
404 para cliente desconocido y 400 con body inválido, y un socket que sobrevive
a mensajes desconocidos o no-JSON.

**L8 (deuda registrada):** el backend de sesión sigue siendo `NullPad`; el
`uinput` real llega en T7 y se conecta en `Session::with_pad` sin tocar el
servidor. El manejador de `/ws` exige `ConnectInfo<SocketAddr>`, que `serve`
siempre aporta; un router montado a mano sin él responde 500 en lugar de fingir
un par desconocido.

**L9 (frontera de slices, T4):** T4 se entregó en un commit propio, `1ebbf8d`,
con 2600 líneas autoradas acumuladas en la rama. Rebasado el criterio: T5 en
adelante van de una tarea por commit, y la entrega se publicará como PR por
slices, no como una rama entera de golpe.
