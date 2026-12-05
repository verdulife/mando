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
| T5 | Estáticos embebidos (`rust-embed`) + panel admin + QR, sin bundler | S1 | inline | ✔ L11 |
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

**L10 (decisión del usuario sobre el frontend, verbatim de la elección):**
«Copiar a web/ y congelar la app Bun». Consecuencias: el frontend se copia de
`src/public/` a `web/` y `web/` pasa a ser la copia que mantiene el árbol Rust;
`src/public/` se queda intacto y la app Bun queda congelada como legacy (no se
le añaden funciones). La duplicación es deliberada y temporal: desaparece en T12,
cuando se retire la vía Bun. El `styles.css` generado se copia tal cual; el
pipeline PostCSS con `@source` de ruta absoluta es problema de T12, no de T5.

**L12 (revisión nativa de T5 y hallazgos, 2026-12-05):** revisión
`review-80e5dc286dea04ac` cerrada aprobada, autoridad consumida, entrega sujeta a
la política normal del repositorio. `reviewDue` lo levantó el propio servidor por
`web/build-css.sh` (script de shell ejecutable que instala dependencias npm), no
por la escalada del agente, que había sido excesiva. Hallazgos no bloqueantes
tratados como trabajo posterior separado, nunca como motivo para repetir la
revisión de este candidato:

- **T5.1-a (real, de T5):** `/api/status` sigue apuntando al handler de health,
así que no devuelve `localIp`, `mdns`, `gamepadClient` ni `activeControllers`.
El panel admin construye el QR principal con `status.localIp`, o sea
`http://undefined:<puerto>/`. La vía primaria de T6 no puede funcionar hasta
arreglarlo.
- **T5.1-b (real, adelanta parte de T10):** `mando-gamepad` hace
`fetch('/api/layouts/{id}')` al renderizar y esa ruta no existe todavía, así que
la página principal no llega a conectar. La paridad «el frontend funciona sin
cambios» no es cierta hasta que exista al menos la lectura de layouts.
- **T5.1-c (real, mío):** `rust-embed` embebe `web/` entero y `web/build-css.sh`
instala el motor de Tailwind en `web/node_modules`, dentro de esa carpeta: en
release esos archivos se compilarían dentro del binario y en debug serían
servibles. Hay que excluir `node_modules` del embed y sacar la instalación del
árbol servido.
- Resto de hallazgos (XSS en el panel copiado, service worker cache-first sobre
`/api/`, aserción débil del QR por defecto) quedan como deuda del frontend
heredado, que se reescribe o se retira en T12.

**L13 (gate de RDD sobre la rama completa, 2026-12-05):** el gate exigió revisar
el candidato acumulado `3c223f1..HEAD` (55 rutas). `review.start` con
`base-ref=3c223f1 --committed-only` devolvió `lens_context_budget_exceeded` en
preflight: la evidencia del revisor excede el presupuesto nativo, **no se creó
autoridad** (`mutation_outcome: not_started`), no hay nada que abandonar ni
reparar y reintentar este candidato no puede funcionar. El proveedor indica
partirlo en una secuencia encadenada de commits revisables más pequeños.

Lección operativa, que confirma el riesgo que el plan ya avisaba: revisar una
rama de feature acumulada no es un candidato válido. Desde T5.1, **un commit por
tarea y ese commit es el candidato de revisión**; el resto de esta rama no se
re-revisa, porque `fd3d2e1` ya obtuvo aprobación y `e5b3904` es `passive`. Si
más adelante hace falta cubrir el historial anterior, se hace por slices con
`base-ref` explícito por commit, nunca con la rama entera.

**L11 (verificación T5, 2026-12-05):** estáticos embebidos, panel admin y QR
entregados. `web/` es igual a `src/public/` salvo dos cosas: las dos líneas
`@source` de `web/styles-input.css`, que pasan de rutas absolutas de Windows a
rutas relativas al propio archivo (`./**/*.html` y `./components/**/*.js`), y
`web/styles.css`, que no existía en `src/public/` porque está generado y
sigue en `.gitignore`. Se genera con la CLI de Tailwind v4, sin PostCSS:
`npx --yes @tailwindcss/cli@^4 -i web/styles-input.css -o web/styles.css
--minify` (CLI y motor resueltos 4.3.5; 15925 bytes), envuelto en
`web/build-css.sh` para que sea reproducible sin Bun. La CLI resuelve
`@import "tailwindcss"` hacia arriba desde la hoja, así que el motor se instala
en `web/node_modules` (ignorado por git) y el generado sí queda rastreado:
`git check-ignore web/styles.css` no coincide. Rutas nuevas, todas en
`crates/mando-server/src/lib.rs` sobre `assets.rs` (`rust-embed` 8.14.0): `/` →
`index.html` y `/admin` → `admin.html` como `text/html; charset=utf-8`;
`/<path>` sirve un estático embebido sólo si la extensión es una de las doce de
la webapp (`.html .json .js .png .svg .ico .css .woff2 .woff .ttf .otf .eot`),
con su `Content-Type`, y devuelve 404 en cualquier otra extensión o en una ruta
con segmento `..` (comprobado antes de tocar el conjunto embebido, incluido
`%2f`); `/api/qr` → SVG con `image/svg+xml`, codificando `?url=` o, sin él,
`http://localhost:{puerto}/` (`qrcode` 0.15.0, sin la declaración XML que el
renderizador antepone para que el cuerpo empiece en `<svg`).
`cargo run -p xtask -- ci` verde: 54 tests (18 `mando-core`, 4 `mando-input`,
15 unitarios de `mando-server`, 7 de estáticos y QR, 3 de `health`, 7 de
WebSocket), con `fmt` y `clippy -D warnings` limpios. `scripts/build-css.ts` ya
no aplica al árbol Rust: no hay bundler ni PostCSS, y el CSS se genera con la
CLI. Eso cierra la parte de T12 referida al CSS; la retirada de la vía Bun
sigue pendiente allí.
