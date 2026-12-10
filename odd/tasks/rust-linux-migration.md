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
| T6 | Descubrimiento: IP + QR primario, `mando.local` vía Avahi por D-Bus, sin abrir 5353 | S4 | inline | ✔ L18 |
| T7 | Backend `uinput`: identidad Xbox 360, actor por dispositivo, gatillos analógicos | S2 | inline | ✔ L20 |
| T8 | Vibración: force-feedback del kernel → mensaje al móvil | S2 | inline | ✔ L26 |
| T9 | `mando doctor --fix-udev` completo (regla udev, módulo, prueba funcional con mando de prueba) | S3, S7 | inline | pendiente |
| T10 | Layouts y persistencia por dispositivo (arregla el bug de layout global) | S1 | inline | pendiente |
| T11 | Empaquetado: `install.sh`, AppImage, binario musl, `SHA256SUMS`, attestation, workflow de release | S3, S5, S6, S7 | inline | pendiente |
| T12 | Actualizar `AGENTS.md`/`ARCHITECTURE.md` para la variante Rust | S1 | inline | pendiente |
| T13 | Vista previa en vivo en el panel admin: canal de solo lectura `/ws/admin` (snapshot, actualizaciones por cambio, `gone`, coalescencia de ejes a 30 Hz) y las cuatro direcciones del D-pad que el mando virtual no declaraba | S1 | inline | pendiente |
| T14 | Panel de administración con los dispositivos como protagonistas: el estado en línea en la cabecera, la conexión tras un botón `+` con modal y el creador de layouts dentro de cada tarjeta | S1 | inline | pendiente |
| T15 | Panel de administración afinado: el D-pad y los cuatro botones del dibujo se leen como botones, los sticks dejan de estar huecos, la cabecera se queda con el nombre, el estado vacío ofrece su propio botón y el pie trae la versión viva y el enlace al proyecto | S1 | inline | ✔ L40 |
| T16 | Cabecera del panel: la versión junto al título, el enlace al repositorio como píldora con el Octocat antes del indicador de estado, y el pie fuera | S1 | inline | ✔ L41 |
| T17 | Rejilla de dispositivos sin tope de ancho: la forma (columnas y filas) sale del número de mandos, llena la ventana y solo se desplaza la propia rejilla a partir del noveno mando | S1 | inline | ✔ L42 |
| T18 | Cabecera del panel, remate: el panel de datos de la píldora de estado (dirección, mDNS, versión y número de mandos) en hover y en foco, y el control de añadir con la palabra visible `Añadir` | S1 | inline | ✔ L43 |
| T19 | Palabra del producto en Orbitron y acento de acero: la rampa del casco como tokens, el degradado del marcador en el logo y en los rellenos de acento, con la etiqueta blanca por encima de AA | S1 | inline | ✔ L44 |
| T20 | Nombre por dispositivo: lápiz en cada tarjeta, campo en el sitio, validación en el servidor y persistencia junto al layout | S1 | inline | ✔ L45, L46 |
| T21 | Tarjeta de dispositivo rediseñada y selector de layouts como modal con miniaturas: el número en un squircle, el nombre como línea secundaria, el panel de información del dispositivo, sonido y vibración como iconos con el estado dibujado, y cada layout dibujado por el motor de rejilla real | S1 | inline | ✔ L47 |
| T22 | Mandos numerados por posición: el número que se lee es 1..N (campo derivado `number`), `playerId` sigue siendo la identidad, el panel repinta tras un desconectado y el saludo conserva el número del momento | S1 | inline | ✔ L48 |
| T23 | Vista previa del panel: un botón de cara emitido con el código del catálogo (`BA`, `BB`, `BX`, `BY`) vuelve a encender su elemento del dibujo, con un código por elemento y las referencias del pad plegadas al código canónico antes de pintar | S1 | inline | ✔ L49 |
| T24 | Editor de layouts en cinco bandas y tres zonas: los layouts guardados a la izquierda, la rejilla en el centro, la paleta a la derecha con la vista del control encima, y un pie que da el layout al mando; el selector de miniaturas desaparece y el botón de la tarjeta abre el editor | S1 | inline | ✔ L51, L52, L53, L54 |
| T25 | Ajustes globales y del panel: un diccionario de dos idiomas (es-ES por defecto y en) que traduce entero el panel, sonido, vibración y layout como valores por defecto globales en `config.toml` servidos por una sola ruta `/api/settings`, y el modal de ajustes con la marca y la versión en su pie —la cabecera deja de llevarla— | S1 | inline | ✔ L55 |
| T26 | Guardar un layout abierto del catálogo reescribe su entrada en vez de crear otra con un nombre derivado: la identidad viaja en la ruta (`PUT /api/layouts/{id}`), el nombre es dato y renombrar no mueve la identidad | S1 | inline | ✔ L56 |
| T27 | El cortafuegos deja de ser la razón silenciosa por la que un móvil no conecta: el instalador abre el puerto que sirve Mando cuando hay uno activo (ufw o firewalld, de forma idempotente), `mando doctor` lo comprueba y `--fix-firewall` lo abre, y el modal de ajustes enseña el puerto y el estado —solo lectura, sin escalar privilegios— con el comando para copiar | S1 | inline | ✔ L57 |
| T28 | El camino de release deja de ser un archivo que nadie ha ejecutado: se audita contra los ficheros reales (nombres de los cuatro activos en los cuatro pasos, destino musl estático, versión de la etiqueta frente a la del binario, alcance de la attestation), se arregla el horneado de la versión que publicaba un instalador que se negaba a instalar, se añade `workflow_dispatch` que construye sin publicar, y se prueba en local todo lo que no necesita musl: AppImage real desde un binario debug, reenvío de `serve`/`doctor` en su `AppRun`, instalador horneado, instalación escalonada sin red y rechazo de una suma incorrecta | S1, S3, S6, S7 | inline | ✔ L58 |
| T29 | Presencia en el escritorio: icono de bandeja (`ksni` sobre `zbus`, sin GTK ni Qt) con `Abrir el panel`, `Estado` y `Salir`, cuya ausencia solo deja una línea de registro; un único mecanismo de arranque —la entrada XDG, sin unidad de `systemd --user`— con `mando doctor` informando de instalar una, ninguna o dos; y una segunda instancia que reconoce a Mando por `/health` y su versión de protocolo, dice en una frase dónde está el servidor que ya corre y sale con 0 | S1 | inline | ✔ L59 |
| T30 | La bandeja pasa a ser la de verdad: el casco de `web/logo.svg` como icono —nombre `-symbolic` publicado en el tema de iconos para que la barra lo tiña con su color, más mapas de bits blancos y negros embebidos para las barras que ignoran los nombres— y un menú que lista cada mando con su número y su color, su sonido, su vibración y su layout, con cabecera de marca, versión y estado del servidor y un pie con abrir el panel, añadir un mando y salir | S1 | inline | ✔ L60 |
| T31 | Las dos deudas del ADR 0004: `mando uninstall` —las cuatro rutas exactas que escribe el instalador, el servidor en marcha detenido antes con SIGTERM, la configuración conservada salvo `--purge` (que dice lo que pierde), idempotente, nada fuera de la lista y una sola elevación solo para lo que la necesita— y `config.toml` con versión: migración al cargar con la copia `config.toml.v<versión>.bak`, escritura atómica, y un fichero de un Mando más nuevo que se lee y no se reescribe | S1 | inline | ✔ L62 |
| T32 | Prueba de humo del panel en un navegador real dentro de `cargo xtask ci`: arranca el binario `serve` y un Chromium headless por el protocolo DevTools —tarjeta, pulsación que enciende el dibujo en menos de un segundo, forma de la rejilla con uno y dos mandos, marco 16:9 del editor, componentes reales, marcas de la barra lateral, borrado exacto y `?connect=1`—, descubre el navegador por `MANDO_CHROMIUM`, `PATH` o la caché de Playwright, y añade un workflow que instala Chrome y no permite omitirla en CI | S1 | inline | ✔ L63 |
| T33 | Diagnóstico y restablecimiento dentro de los ajustes sin dos versiones de la verdad: las siete comprobaciones pasan de `mando doctor` a `mando-server::diagnostics` —`observe`/`report`/`render_text`, una sola función de veredicto y dos renderizadores, con el puerto como único hecho que cada llamador pregunta a su manera—, el panel las pide bajo demanda por `GET /api/diagnostics` (arranca la ejecución y contesta `running`, sin dejar ninguna petición esperando) y copia el texto del terminal tal cual; dos reinicios separados —`POST /api/devices/forget` olvida nombre y layout recordado, `POST /api/settings/reset` restaura además idioma, sonido, vibración y layout por defecto—, ambos con confirmación nativa que nombra la pérdida, ninguno toca un fichero de layout del usuario ni el mando conectado, y los dos quedan escritos de forma atómica o no quedan | S1 | inline | ✔ L64 |
| T34 | Idioma del servidor y del móvil, y la versión fuera de la hoja de estado: las frases que produce el servidor —el `error` de una ruta, el `notice` de una tarjeta, el saludo que recibe un mando— pasan a `mando-server::messages`, una tabla con una columna por idioma y un `Message` por frase, y se escriben en el idioma guardado en `config.toml` —el mismo que escribe el panel y lee el móvil—, sin que ninguna petición declare uno propio y con `Locale::from_setting` como único sitio donde un valor ausente o desconocido cae en `es-ES`; la app táctil entra en el mismo diccionario (`web/i18n.js`) con las cuatro frases de su estado —lee el idioma guardado antes de definir sus componentes—, y la hoja de datos de la píldora de estado deja de llevar la versión, que solo vive en el pie de los ajustes | S1 | inline | ✔ L65 |
| T35 | `mando doctor` cumple la última frase del ADR 0004 con una octava comprobación que compara la versión del binario con la última publicada: `https://api.github.com/repos/verdulife/mando/releases/latest`, leída con `curl`/`wget` desde `mando-server::update` (con un solo `Command::new` y argumentos de solo lectura), con dos segundos de plazo que matan al cliente y caché de seis horas en `$XDG_CACHE_HOME/mando/latest-release` que solo guarda el acierto; contesta «al día», «hay una versión más nueva (X)» o «no se pudo comprobar (motivo)», ninguna bloqueante, con el veredicto en `diagnostics::check_update` para que el terminal y el panel digan lo mismo | S1 | inline | ✔ L67 |
| T36 | La prueba del panel deja de depender del protocolo DevTools para correr en un runner: las aserciones que un DOM serializado puede sostener —la cabecera, el estado vacío y los dos `<dialog>` de un `/admin` ya arrancado, el idioma guardado en `<html lang>` y en las frases, la tarjeta con su número y la forma de la rejilla para uno y dos mandos conectados por `/ws` mientras carga, `?connect=1` abriendo el diálogo con la dirección y el QR que pidió, y `/demo` dimensionando su lienzo con el módulo del juego— se leen de `chrome --headless=new --dump-dom --virtual-time-budget` (sin socket al navegador, con el grupo de procesos matado a plazo y el registro propio del navegador en cada fallo y en el barrido de `ci.yml`), y las que necesitan pulsar, arrastrar o medir —el repintado en menos de un segundo, el marco 16:9, las marcas de la barra lateral, el borrado exacto y el parámetro consumido— se quedan en el cliente `DevTools`, que en CI se omite con una línea impresa que dice por qué y qué lo restaura (`MANDO_CDP_BROWSER_TESTS=1`) | S1 | inline | ✔ L69 |
| T37 | Un cortafuegos que no contesta deja de ser un cortafuegos ausente: el bloque con privilegios del instalador distingue las tres respuestas —activa (la regla ya estaba, se añade, o se rechaza), `Status: inactive`/`not running` (sin cortafuegos activo) y sin respuesta (no se pudo comprobar, con el comando)—, pregunta una sola vez por herramienta y lee la respuesta guardada, en vez de deducir «sin cortafuegos activo» de una pregunta que falló; el test del rechazo afirma el informe antes que el recuento y fija el intercambio completo, un test nuevo fija el tercer estado (rojo en el árbol anterior), y `tools()` exige herramientas ejecutables, no solo ficheros | S1 | inline | ✔ L70 |
| T38 | El casco en la barra de Omarchy, y detrás del clic izquierdo un panel nativo con los mandos y sus controles: un plugin de Quickshell (`packaging/omarchy-plugin/mando-panel/`, id `mando.panel`) que dibuja el casco con `QtQuick.Shapes` en el `foreground` de la barra —lo que un `StatusNotifierItem` no puede— y abre un `KeyboardPanel` con un bloque por mando (número en su color, nombre, layout, sonido, vibración y selector de layout) y las filas del panel web y la demo, atenuado cuando no hay nada que controlar; los datos llegan por un ayudante de Python (`mando_status.py`, un proceso por instantánea, 1,5 s de plazo y 64 KiB de tope por lectura) en vez de por HTTP desde QML porque el puerto no está guardado en ninguna parte legible y así cada respuesta se prueba sin compositor; con el panel cerrado no se pregunta nada, un cambio se dibuja al momento y se sostiene hasta una respuesta posterior a la escritura, un mando que se va cierra su página, y cada forma de faltar el servidor —ausente, sin mandos, más antiguo, respuesta ilegible, sin `python3`— es una frase en el panel; su contrato y su lógica se prueban con `tests/status_contract.py` y un banco QML sin cabeza (`tests/qml_logic.py`), fuera de `cargo xtask ci`, y el instalador todavía no lo enlaza | S1 | inline | ✔ L71 |
| T39 | El casco de la bandeja en la barra, dibujado desde su fichero, y el menú del clic derecho con `Salir`: el plugin copia `crates/mando-app/assets/mando-symbolic.svg` y `Helmet.qml` lo dibuja con un `Image` —tinta negra tal cual con `foreground` oscuro, y la pintura a través de una máscara cuando es claro, como hace `Tray.qml`— en vez de repetir sus tres `path`; el clic derecho abre el `PopupCard` de la shell con las cuatro filas que tenía la bandeja (versión y estado del servidor, `Salir`, panel web y demo), con los mandos fuera a propósito porque el panel los dibuja mejor; y `Salir` llega a `POST /api/shutdown`, la única ruta que para el proceso, que solo contesta a un cliente de la propia máquina (par loopback, `POST`, `application/json`, sin `Origin`), contesta JSON y resuelve el mismo apagado ordenado que `SIGTERM`, con `serve_listener_until` aceptando un listener que la prueba ata | S1 | inline | ✔ L72 |
| T40 | El árbol de compilación deja de crecer, y el test del panel deja de perder la carrera: los ejecutables de test viven en `target/debug/build/<crate>/<hash>/out/` (layout por unidad de cargo, sin `target/debug/deps`) y con `debug = 2` cada uno pesaba 116 MB, 109 directorios para un solo crate; `Cargo.toml` fija `[profile.dev] debug = "line-tables-only"` y `[profile.dev.package."*"] debug = false`, un árbol limpio con todos los targets baja de 3,2 GB a 1,1 GB y el binario `mando` de 137 MB a 38 MB; se mide además qué eras abren copia entera (una compilación, un `cargo clippy`, y un segundo `rustc` porque cargo hashea su `-vV` y el de Arch lleva sufijo de distribución) y se deja dicho en `AGENTS.md` que se compila con uno solo; y las dos afirmaciones del panel que dependen del canal `/ws/admin` se toman con `tests/panel_browser/gate.rs`, un proxy inverso que inyecta un `<script>` en `/admin` para que una petición pendiente congele el reloj virtual de Chrome hasta que la primera trama del canal haya cruzado, en vez de repetir el dump cinco veces y esperar suerte | S1 | inline | ✔ L73 |
| T41 | El panel de la barra deja de instalarse a mano, y la barra deja de poder llevar dos iconos: `install.sh` enlaza `packaging/omarchy-plugin/mando-panel` en `~/.config/omarchy/plugins/mando-panel` y lo activa con `omarchy plugin enable mando.panel --before omarchy.clock` solo cuando Omarchy está de verdad (su directorio de plugins **y** su comando), dice una línea y no instala nada de esto cuando no, y un `omarchy plugin enable` rechazado no tumba la instalación: lo dice y deja el icono de la bandeja, porque un panel que la shell no cargó no puede ser el único icono; `mando uninstall` pide a la shell que deje de dibujarlo (`omarchy plugin disable mando.panel`, solo por `PATH` y solo cuando el enlace existe) y borra el enlace, sin fallar si la shell no está o rechaza, e idempotente; la decisión de un solo icono vive en el instalador y se escribe en el `Exec` del autostart (`serve --no-tray` solo si la shell aceptó el plugin), porque es el único actor que sabe las dos cosas que la deciden —un servidor que mirase el enlace apagaría la bandeja donde la shell rechazó el plugin y dejaría la barra sin ningún icono, y el panel es un cliente de un servidor que ya eligió—; el payload viaja junto al script (`MANDO_PANEL_SOURCE` para otra copia) y una instalación escalonada escribe el enlace bajo el prefijo, nunca en el home; cuatro tests del instalador y tres de `mando uninstall` más uno de rutas fijan el enlace, la activación, el `--no-tray`, el rechazo y la ausencia de Omarchy | S1 | inline | ✔ L74 |
| T42 | El panel de la barra viaja en el release, y el instalador publicado lo instala en vez de decir que no lo lleva: `scripts/build-panel-package.sh` empaqueta `packaging/omarchy-plugin/mando-panel` como `mando-panel.tar.gz` —una sola carpeta de primer nivel, metadatos fijos (dos builds del mismo commit salen idénticos) y sin `__pycache__`/`*.pyc`— y el workflow lo construye, lo suma en `SHA256SUMS`, lo attesta, lo publica y lo deja también en el artefacto de un `workflow_dispatch`, con el nombre en una sola cadena que un test compara entre el workflow, el script, `SHA256SUMS` e `install.sh`; `install.sh` lo descarga del release que está instalando solo cuando Omarchy está de verdad —en un equipo sin la shell no se descarga nada—, lo verifica contra el mismo `SHA256SUMS` antes de descomprimir un byte y lo descomprime en una copia que sobrevive al instalador (`~/.local/share/mando/mando-panel`, o `DIR/share/mando/mando-panel` escalonado), nunca en el directorio temporal que su `trap` borra al salir y que dejaría al enlace apuntando a nada; un activo que falta, que no trae el plugin o que no cuadra con su suma es una frase en español con el panel sin instalar y la bandeja como único icono, nunca un fallo de la instalación y nunca algo sin verificar; siete tests del instalador (descarga y verificación contra un release de pega, nada descargado sin Omarchy, suma incorrecta, activo ausente, el plan de `--dry-run` y las dos formas de `MANDO_PANEL_SOURCE`) y tres del release (el nombre en las tres plazas, el contenido real del activo y los cinco ficheros publicados/attestados) lo fijan | S1 | inline | ✔ L75 |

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

**L14 (verificación T5.1 y cierre de los tres defectos de T5, 2026-12-05):**
T5.1-a, T5.1-b y T5.1-c quedan cerrados en `crates/mando-server` y en
`web/build-css.sh`, sin tocar el frontend copiado ni la app Bun legacy.

- **T5.1-c (motor del CSS fuera del árbol servido):** el `RustEmbed` lleva ahora
  `#[exclude = "node_modules/**"]` (feature `include-exclude`) y
  `web/build-css.sh` instala el motor en la raíz del repositorio en vez de en
  `web/`. La instalación es a propósito la mínima: `npm pack` del único paquete
  `tailwindcss@4.3.5` y extracción en `node_modules/tailwindcss`, porque un
  `npm install` en la raíz arrastraría también las dependencias de la app Bun.
  Comprobado en un proyecto de usar y tirar dentro de `/tmp`: con el motor en la
  raíz la CLI compila la hoja; sin él falla con `Can't resolve 'tailwindcss' in
  '…/web'`, así que la resolución ascendente desde la hoja funciona. `web/styles.css`
  se regeneró byte a byte igual (`sha256
  e57c93d8d877ab1b30c73752259580664b1430afb86c21b4194b6495d87c32c5`), sin diff.
  Aviso para el futuro: la detección de fuentes de Tailwind recorre el
  repositorio entero, no sólo `web/`, así que una palabra suelta en un
  comentario del árbol Rust puede añadir una utilidad y romper esa igualdad; pasó
  con la palabra inglesa de `text-transform` y se corrigió reescribiendo el
  comentario. Sigue en disco el `web/node_modules` que dejó el build anterior
  (ignorado por git y ya excluido del embed): el nuevo script no lo crea, pero
  conviene borrarlo a mano, porque tapa la copia de la raíz al regenerar.
- **T5.1-c (prueba):** `crates/mando-server/tests/assets.rs` crea
  `web/node_modules/pkg/sentinel.txt` **y** `…/sentinel.js` (anidados, y con una
  extensión servible el segundo, para que el 404 no se explique por el filtro de
  extensiones), afirma 404 con cuerpo vacío en los dos y que
  `assets::get("node_modules/pkg/sentinel.js")` no existe; un `Drop` borra el
  directorio creado aunque falle una aserción, y sólo borra el padre si lo creó
  el test. Comprueba además que `/admin` sigue sirviéndose, para que la exclusión
  no sea demasiado ancha.
- **T5.1-a (`/api/status`):** deja de ser un alias de `/health`. Forma exacta
  (`/health` queda intacto):

  ```json
  {"status":"ok","time":"2026-12-05T11:58:47.320Z","localIp":"192.168.1.123","port":7399,"mdns":null,"gamepadClient":false,"activeControllers":0,"version":"0.1.0","protocol":1}
  ```

  `time` sale de `clock::iso8601_utc` (`SystemTime` → días civiles con la
  fórmula de Hinnant, sin crate de fechas), con test contra valores epoch
  conocidos (época, 2000-02-29, 2024-02-29, 2025-01-01, milisegundos) y contra
  la forma fija de 24 caracteres. `localIp` se elige **una vez al arrancar** en
  `router_with_state` con `network::local_ip()` (`if-addrs` 0.15.0): enumera IPv4
  no internas y `network::pick_best_ip` decide sobre `&[NetworkEntry]`, función
  pura con 13 tests de interfaces sintéticas (vacío → `127.0.0.1`, nombres
  cableados e inalámbricos, virtuales/VPN/contenedor descartados con vuelta atrás
  si no queda nada, privada antes que pública, primera candidata como último
  recurso). Dos matices respecto del legacy: se añadió `virbr` a los marcadores
  virtuales (puentes de libvirt, que el Bun se dejaba pasar) y se quitaron las
  anclas de frontera de palabra de los prefijos cableados, porque ningún nombre
  Linux real las cumple (`eth0`, `enp3s0`, `wlan0` siguen con un dígito); `wl`
  entra como prefijo inalámbrico moderno. `mdns` es `null` hasta T6.
  `gamepadClient`/`activeControllers` no están escritos a mano en el handler:
  salen de `SharedState::pad_backend_available`, que T7 pondrá a `true`, y
  entonces `activeControllers` es el número de sesiones conectadas (test con dos
  sesiones y test tras liberar una).
- **T5.1-b (`/api/layouts`):** lectura sola. `GET /api/layouts` →
  `[{"id":"arcade-dpad","name":"…"},…,{"id":"default","name":"Xbox"},…]`, sacado
  de los `layouts/*.json` embebidos más `$XDG_DATA_HOME/mando/layouts` (o
  `~/.local/share/mando/layouts`), deduplicado por `id` con el de fábrica
  ganando y ordenado por `id`. `GET /api/layouts/{id}` devuelve el JSON crudo,
  primero del directorio de usuario y luego del conjunto embebido; un `id`
  desconocido responde 404 `{"error":"Layout no encontrado"}`. El `{id}` se
  valida contra `^[a-z0-9-]+$` antes de construir ninguna ruta. Tests: catálogo
  con 9 layouts ordenados, JSON byte a byte igual al del árbol, 404 con el error
  en español, y `/api/layouts/..%2f..%2fCargo.toml`, `/api/layouts/../Cargo.toml`
  y sus variantes codificadas dan 404 sin leer el manifiesto; la fusión con el
  directorio de usuario y el rechazo de rutas se prueban sobre el directorio
  como parámetro, nunca mutando el entorno del proceso (en edición 2024
  `set_var` es `unsafe` y está prohibido). Escribir, borrar y persistir por
  dispositivo siguen siendo T10, con test de que `POST`/`DELETE`/`PUT` sobre
  `/api/layouts` responden 405.
- **Verificación:** `cargo run -p xtask -- ci` verde con **98 tests** (18
  `mando-core`, 4 `mando-input`, 46 unitarios de `mando-server` —15 de sesión,
  5 de reloj, 13 de red, 13 de layouts—, 8 de estáticos y QR, 3 de `health`,
  6 de layouts por HTTP, 6 de status, 7 de WebSocket), con `fmt` y
  `clippy --workspace --all-targets -D warnings` limpios. `if-addrs` declarado
  como `if-addrs = "0.15"` en `[workspace.dependencies]` y usado con
  `.workspace = true`.

**L15 (revisión nativa de T5.1, 2026-12-05):** `review-60b7080f4d43f183`
cerrada aprobada, autoridad consumida. Siete hallazgos no bloqueantes; **seis son
defectos reales** y tres nacen de instrucciones mías, no del escritor. Van a T5.2
como slice nuevo (no se re-revisa este candidato, según la propia declaración del
revisor):

- **R3-002 (el más grave, mío):** el test centinela de `node_modules` **no
  prueba la exclusión en un checkout limpio**, porque crea el centinela en tiempo
  de ejecución y `rust-embed` fija su conjunto en tiempo de compilación: en CI el
  test pasa aunque se quite el `#[exclude]`. Criterio de aceptación inválido.
  T5.2 debe probarlo con un fixture presente antes de compilar o con una
  aserción a nivel de build.
- **R3-001:** la lista de interfaces virtuales no incluye `wg0`, `tun0`, `tap0`,
  `veth*` ni `br-*` de Docker, así que en equipos con VPN el `localIp` publicado
  puede ser inalcanzable para el móvil, y con él el QR primario.
- **R3-005:** `find` devuelve un layout de usuario sin validar; un override
  corrupto del layout por defecto hace que `/api/layouts/default` responda 200
  con JSON inválido y la página no renderice, en lugar de caer al embebido.
- **R3-004:** el catálogo de layouts confía en el campo `id` del archivo mientras
  la recuperación usa el nombre de archivo: un archivo con `id` distinto del
  nombre se anuncia con un id que luego da 404.
- **R1-002 / R3-003 (mías):** `web/build-css.sh` borra y recrea el paquete
  `tailwindcss` del `node_modules` de la raíz, que es el árbol de dependencias
  compartido con la app Bun congelada, y un motor viejo en `web/node_modules`
  puede ensombrecer al nuevo. Hay que instalar en un directorio propio, fuera de
  la raíz compartida y fuera de `web/`.
- **R1-001:** el `Drop` del test centinela borra el directorio entero que
  hardcodea, no solo lo que creó.

Lección transversal para los próximos slices: **un test que no puede fallar en
CI no es un test**. Los criterios de aceptación deben declarar qué entorno los
haría rojos, y si ese entorno no existe en CI, el criterio no vale.

**L16 (verificación T5.2 y cierre de los seis defectos de L15, 2026-12-05):**
los seis hallazgos reales de L15 quedan cerrados. Cada test nuevo declara en su
propio comentario qué entorno lo pone rojo, y ese entorno está al alcance de un
checkout limpio.

- **R3-002 (la exclusión ahora se demuestra con algo que puede fallar):** se
  borró el test centinela, que creaba el fixture en tiempo de ejecución —después
  de que `rust-embed` fijara su conjunto— y por eso pasaba con el `#[exclude]`
  quitado (y de paso hacía `remove_dir_all` de un directorio que no había
  creado, R1-001). En su lugar hay dos piezas: `crates/mando-server/build.rs`,
  sin dependencias, resuelve `web/node_modules` desde `CARGO_MANIFEST_DIR` y
  hace fallar la compilación con un mensaje en español si existe, con
  `cargo:rerun-if-changed=../../web` para que lo note también cuando el
  directorio aparece después de un build correcto; y el test
  `the_web_tree_contains_no_dependency_directory` afirma que
  `web/node_modules` no existe en disco y que
  `assets::get("node_modules/tailwindcss/package.json")` es `None`. Entorno
  rojo declarado y comprobado en una copia del workspace en `/tmp`:
  `mkdir -p web/node_modules/pkg` antes de compilar; `cargo build -p
  mando-server` sale con 101 y el mensaje en español, y `cargo test -p
  mando-server --test assets` en ese estado tampoco compila. El `#[exclude]`
  sigue como defensa en profundidad.
- **R3-001 (túneles y puentes de Linux):** los marcadores de
  `is_likely_virtual` pasan de once a veinte: `wg`, `tun`, `tap`, `veth`,
  `br-`, `podman`, `cni`, `flannel` y `cali`. Tests nuevos
  `linux_tunnels_bridges_and_container_networks_are_dropped` (un caso por
  marcador) y `a_vpn_tunnel_never_becomes_the_published_address` (LAN en `br0`
  con `wg0` y `tun0` delante: sin el cambio se publicaba `10.8.0.2`, la
  dirección del túnel). Rojo sin el cambio: el primero falla en `wg0`, el
  segundo devolvía la dirección de la VPN. El test que fijaba la conducta
  equivocada (`plain_bridges_and_tunnels_are_not_guessed_as_virtual`) se
  sustituye por `a_plain_bridge_is_not_guessed_as_virtual`, que conserva el
  único caso defendible: `br0` puede ser el puente LAN de un host con VMs y el
  nombre no basta para descartarlo.
- **R3-005 (`find` valida el override):** el cuerpo de un layout se valida con
  `LayoutBody` (`name` opcional y `areas` como lista de cadenas, que es lo que
  `grid-engine.js` recorre al renderizar). `validated_user_layout` sólo sirve el
  archivo de usuario si pasa esa validación; si no, cae al layout embebido, y
  sólo hay 404 cuando no existe ninguno de los dos. Tests:
  `a_corrupt_user_override_falls_back_to_the_embedded_layout`,
  `a_user_file_that_is_not_a_layout_object_falls_back_to_the_embedded_one`
  (JSON válido con `areas` de tipo equivocado),
  `a_corrupt_user_file_without_an_embedded_twin_is_not_found` y, por HTTP,
  `a_corrupt_user_override_serves_the_builtin_layout`, que compara los bytes con
  el cuerpo exacto que sirve `/api/layouts/default` sin override. Rojo sin el
  cambio: los tres primeros devolvían los bytes corruptos y el de HTTP también.
  En el test de archivos ajenos, `nameless.json` (`{"areas":[]}`) se sustituye
  por `not-a-layout.json` (`{"hello":"world"}`): el campo `id` ya no es el
  criterio del catálogo y el caso que importa es un JSON válido sin `areas`.
- **R3-004 (el catálogo se indexa por nombre de archivo):** `summary_of` toma el
  nombre del archivo, lo valida con `is_valid_id` y descarta los nombres que no
  sirven como id; `find` sigue buscando por nombre, así que todo id anunciado se
  puede pedir. Tests `the_catalogue_keys_on_the_file_name_not_the_content_id`
  (un archivo `custom.json` con `id: "other"` se anuncia como `custom`, se sirve
  por `custom` y `other` da 404) y
  `user_files_whose_names_are_not_valid_ids_are_skipped` (`Mayusculas.json` y
  `con espacio.json` quedan fuera, `bien.json` entra). Rojos sin el cambio: el
  catálogo anunciaba `other`, y los dos nombres inválidos entraban. El test puro
  de fusión se ajustó en la misma dirección: el archivo antes llamado
  `shadow.json` (contenido con `id: default`) pasa a `mismatch.json` y ahora se
  anuncia como `mismatch`, mientras el layout de fábrica conserva su nombre.
- **R1-002 / R3-003 (el motor del CSS ya no toca el árbol compartido):**
  `web/build-css.sh` instala `tailwindcss@4.3.5` y `@tailwindcss/cli@4.3.5` con
  `npm install --prefix .css-engine` (sin `package.json`, sin lockfile,
  `--ignore-scripts`) y ejecuta la CLI con `NODE_PATH=.css-engine/node_modules`.
  `NODE_PATH` **funciona, pero no gana**: `enhanced-resolve` prueba
  `<dir>/node_modules` en cada ancestro de la hoja antes de la lista de
  `NODE_PATH`, así que una copia del motor en la raíz o en `web/` taparía al
  fijado. Por eso el script pregunta antes a node
  (`require.resolve("tailwindcss/package.json")` desde `web/`, mismo orden de
  búsqueda) qué copia gana, y aborta con mensaje en español si no es la de
  `.css-engine/`, en vez de regenerar la hoja con una versión desconocida.
  `.css-engine/` está en `.gitignore`. Verificado en una copia limpia del
  repositorio en `/tmp` (sin `node_modules` de raíz ni `web/node_modules`): el
  script deja la raíz sin `node_modules`, `web/` sin `node_modules`, el motor
  instalado en 4.3.5 y `web/styles.css` byte a byte igual
  (`sha256 e57c93d8d877ab1b30c73752259580664b1430afb86c21b4194b6495d87c32c5`).
  Con una copia 4.3.2 en el `node_modules` de la raíz, el script sale con 1 y
  nombra las dos rutas. Aviso: en este checkout sigue el `node_modules/tailwindcss`
  que dejó el script anterior (sólo ese paquete); el script nuevo no lo crea y se
  niega a ejecutarse mientras esté ahí, así que hay que borrarlo a mano.
- **R1-001 (limpieza destructiva):** ningún test borra un directorio que no creó.
  El único `remove_dir_all` de los tests es el de `Scratch`, sobre el directorio
  temporal que crea él mismo.
- **Trampa confirmada de la detección de fuentes:** Tailwind recorre el
  repositorio entero, no sólo `web/`, así que dos palabras inglesas nuevas en
  textos de este slice añadieron utilidades y rompieron la igualdad de bytes; se
  reescribieron y la hoja volvió a coincidir. Cualquier texto nuevo del
  repositorio puede cambiar `styles.css`.
- **Verificación:** `cargo run -p xtask -- ci` verde con **106 tests** (18
  `mando-core`, 4 `mando-input`, 53 unitarios de `mando-server`, 8 de estáticos
  y QR, 3 de `health`, 7 de layouts por HTTP, 6 de status, 7 de WebSocket), con
  `fmt` y `clippy --workspace --all-targets -D warnings` limpios.

**L17 (T5.3: el defecto `br-`, 2026-12-05):** el stop terminal de T5.2 era un
hallazgo real, no un falso positivo. `R3-001` (lente `reliability`,
`network.rs:117`, CRITICAL, `inferential`) decía, verbatim:

> The new `br-` marker is a bare substring, so it also classifies legitimate LAN
> bridges such as `br-lan` as virtual. On a host whose LAN address lives on
> `br-lan` and which also has WireGuard/TUN interfaces, every candidate becomes
> virtual and `pick_best_ip` can fall back to the first private address, which
> may be the VPN; the primary QR then points to an address the phone cannot
> reach. This is a regression from the baseline, where `br-lan` was not virtual.

Comprobado: `"br-lan".contains("br-") == true`, y `"br0".contains("br-") == false`,
que es exactamente por qué el test que ordené escribir pasaba. El fallo fue mío
al pedir `br-` como marcador desnudo.

Arreglo: `br-` sale de `MARKERS` y un puente Docker se reconoce por su forma
(`br-` + 12 dígitos hexadecimales) mediante `is_docker_bridge`. `br-lan`, `br0` y
`bridge0` siguen siendo candidatos; `br-1a2b3c4d5e6f` y `br-02f4b9a7c1de` se
descartan. Tests nuevos: `a_legitimate_lan_bridge_is_never_dropped` y
`an_openwrt_lan_bridge_beats_a_vpn_tunnel`. RED observado reescribiendo la
condición al `br-` desnudo: los dos fallan (`52 passed; 2 failed`). GREEN con
`cargo run -p xtask -- ci`: **107 tests**, 0 fallos, `web/styles.css` con el
mismo `sha256 e57c93d8…`.

El lineage `review-eae32f3c666c079a` sigue terminal en `escalated`: este arreglo
es un candidato nuevo, no una corrección de aquel. La causa del stop fue
`downgraded_causal_findings: [{finding_id: R3-001, reason: unverified_location}]`,
es decir el proveedor no pudo verificar la ubicación citada y, con causalidad
desconocida, escaló en lugar de exigir una corrección. La lección se queda: un
marcador de subcadena necesita un caso que sea prefijo legítimo, no basta con un
caso parecido.

**L18 (verificación T6, 2026-12-05):** descubrimiento entregado: `mando.local`
publicado por Avahi sobre el bus de sistema, sin abrir nunca el puerto mDNS.

- **Llamadas Avahi** (`org.freedesktop.Avahi`, bus de sistema; `zbus` 5.13.2 con
  `default-features = false, features = ["tokio"]`, declarado en
  `[workspace.dependencies]` y usado con `.workspace = true`; es Rust puro y
  respeta `rust-version = 1.85`, que es lo que descarta 6.6.0):
  `Server.GetState` (sólo vale `2`, `AVAHI_SERVER_RUNNING`),
  `Server.EntryGroupNew`, y sobre el grupo `AddAddress(-1, 0, 16, "mando.local",
  <IP de LAN>)`, `AddService(-1, 0, 0, "mando", "_http._tcp", "", "mando.local",
  <puerto>, aay vacío)` y `Commit`; al parar, `Free`. El grupo se crea una vez y
  vive mientras el proceso sirve; `SIGINT`/`SIGTERM` paran el servidor con
  `with_graceful_shutdown` y liberan el grupo explícitamente, y aun sin eso el
  cierre de la conexión D-Bus lo libera.
- **Hallazgo del run real (defecto encontrado y corregido):** con `flags = 0` en
  `AddAddress`, Avahi responde `org.freedesktop.Avahi.CollisionError: Local name
  collision`, porque también intenta reclamar el registro inverso (PTR) de la IP
  y ese PTR ya apunta al nombre real del equipo. Se publica el registro de
  dirección con `AVAHI_PUBLISH_NO_REVERSE` (16); el servicio sigue con flags 0.
  Sin eso la publicación falla siempre que la IP de LAN sea del propio equipo,
  que es el único caso real. El aviso de fallo incluye ahora el paso que falló
  (`AddAddress`, `AddService`, `Commit`, `GetState`, `EntryGroupNew`, `Server`),
  que es lo que permitió localizarlo.
- **Verificación en vivo** (`./target/debug/mando serve --port 7399`):
  - `/api/status`:
    `{"status":"ok","time":"2026-12-05T15:28:50.670Z","localIp":"192.168.1.123","port":7399,"mdns":"mando.local:7399","gamepadClient":false,"activeControllers":0,"version":"0.1.0","protocol":1}`.
  - `avahi-browse -rt _http._tcp` (está instalado): `mando` en `eno1`,
    `tailscale0` y `lo`, con `hostname = [mando.local]`,
    `address = [192.168.1.123]`, `port = [7399]`, `txt = []`. La dirección es la
    IP de LAN, no 127.0.0.1.
  - `getent hosts mando.local` → `192.168.1.123   mando.local` (nss-mdns está en
    esta máquina); `avahi-resolve -n mando.local` → `mando.local	192.168.1.123`;
    `getent ahostsv4 mando.local` → STREAM/DGRAM/RAW con la misma dirección.
  - `ss -lunp | grep 5353` antes, durante y después: sólo `0.0.0.0:5353` y
    `[::]:5353`, sin ninguna entrada de mando. `-p` no puede nombrar sockets de
    otro usuario sin root, así que la propiedad se apoya en que son exactamente
    las mismas dos entradas antes y después, y en que `org.freedesktop.Avahi` lo
    sirve `avahi-daemon` (pid 716, `busctl --system list`), que sigue activo.
  - Tras `SIGTERM` (código de salida 0, log «parando el servidor»):
    `avahi-browse -rt _http._tcp | grep -c mando` → 0, `getent hosts mando.local`
    → rc 2, `avahi-resolve` agota el tiempo. El registro desaparece.
  - `mando doctor` con Avahi: `[OK  ] descubrimiento: Avahi activo: mando.local
    disponible además de la IP`; con
    `DBUS_SYSTEM_BUS_ADDRESS=unix:path=/nonexistent/does-not-exist`:
    `[WARN] descubrimiento: sin Avahi (no hay bus de sistema: I/O error: No such
    file or directory (os error 2)): conecta con la IP o el código QR (mando.local
    no resolverá)`, y sigue saliendo con 0. El `serve` con esa misma variable
    responde `"mdns":null` y sigue sirviendo.
- **Caminos de fallo, todos no fatales** (aviso en español, `mdns: null`, el
  servidor sigue sirviendo): sin bus de sistema (`Error::SystemBus`), Avahi
  ausente o no listo (`Error::Avahi`/`Error::NotRunning`), permiso denegado o
  nombre rechazado (`Error::Avahi` con el paso), IP de LAN de loopback
  (`Error::Loopback`: no se publica nada, porque `mando.local` apuntaría al
  propio móvil) y `local_ip` no parseable. La IP y el QR no dependen de nada de
  esto.
- **Tests nuevos (8; cada uno declara en su comentario el entorno que lo pone
  rojo)**: 6 en `crates/mando-server/tests/discovery.rs` y 2 en
  `crates/mando-app/src/doctor.rs`.
  - `an_announcement_formats_the_hostname_and_the_endpoint_for_any_port`: rojo si
    el endpoint pierde el puerto (mutación comprobada: `endpoint()` sin puerto →
    fallan éste y el de éxito del router, `4 passed; 2 failed`) o si el nombre
    deriva a `mando.localhost`.
  - `a_published_announcement_reaches_api_status`: rojo si el router ignora al
    publisher o el endpoint no lleva el puerto del estado.
  - `a_failed_publication_leaves_mdns_null_and_the_server_answering`: rojo si un
    fallo de descubrimiento deja de ser no fatal o si `mdns` se rellena igual
    (mutación comprobada rellenando `mdns` sin publicar: `5 passed; 1 failed`).
  - `loopback_is_never_published`: rojo si desaparece el guard de loopback.
  - `an_unreachable_bus_fails_fast_instead_of_hanging`: publisher real contra
    `unix:path=/nonexistent/does-not-exist` envuelto en un `timeout` de 5 s; rojo
    en una máquina donde el cliente D-Bus reintente, bloquee o entre en pánico en
    vez de devolver el error de conexión (tarda 0,02 s y devuelve `SystemBus`).
    Usa `Avahi::at(...)` en vez de la variable de entorno porque en edición 2024
    `set_var` es `unsafe` y el workspace lo prohíbe; es el mismo camino
    (`Builder::address`) y el de la variable se comprobó en vivo.
  - `discovery_never_opens_a_listening_socket`: comprobación a nivel de fuente y
    lo dice; rojo si alguien reintroduce un responder propio. `discovery.rs` no
    contiene `UdpSocket`, `TcpListener`, `TcpStream`, `SocketAddr`, `.bind(`,
    `join_multicast` ni el número del puerto mDNS, y el manifiesto no depende de
    ninguna librería mDNS, `socket2` ni `async-io`. Incluye que la llamada
    `AddAddress` lleve `FLAGS_NO_REVERSE` (mutación comprobada: quitarlo pone el
    test rojo con «AddAddress must publish without a reverse record»).
  - `a_reachable_discovery_daemon_is_reported_as_ok` y
    `a_missing_discovery_daemon_is_only_a_warning` (mando-app): rojos si el
    resultado de la sonda deja de ser `OK`/`WARN`, o si el detalle deja de
    apuntar a la IP y al QR. La sonda se inyecta, así que corren con o sin Avahi.
- **`/api/status`**: `mdns` es `Some("mando.local:<puerto>")` sólo si la
  publicación tuvo éxito; `router()`/`router_with_state()` no publican (tests y
  quien monta el router a mano) y siguen dando `null`, que es lo que fija el test
  de PRESERVE de `tests/status.rs` (comentario actualizado). `/health` no cambia.
- **Detalle de implementación:** `AddService` tiene nueve argumentos y una
  función generada de ese tamaño choca con `clippy::too_many_arguments`, así que
  las llamadas al grupo se escriben a mano con `Connection::call_method`, sin
  `#[allow]` ni lint relajado. Se publica en todas las interfaces (`IF_UNSPEC`),
  así que `avahi-browse` lo ve también en `tailscale0` y `lo`, con la IP de LAN en
  los tres.
- **Verificación:** `cargo run -p xtask -- ci` verde con **115 tests** (2
  `mando-app`, 18 `mando-core`, 4 `mando-input`, 54 unitarios de `mando-server`,
  8 de estáticos y QR, 6 de descubrimiento, 3 de `health`, 7 de layouts, 6 de
  status, 7 de WebSocket), con `cargo fmt` y
  `cargo clippy --workspace --all-targets -- -D warnings` limpios.

**L19 (verificación T6.1, 2026-12-05):** la publicación queda clavada a la
interfaz que lleva la IP de LAN, en vez de anunciarse en todas. Extiende L18.

- **`crates/mando-server/src/network.rs`:** `pick_best_entry(&[NetworkEntry]) ->
  Option<&NetworkEntry>` contiene ahora toda la precedencia (descartes de
  virtuales/VPN/contenedor, cableada/inalámbrica, privada, primera candidata) y
  `pick_best_ip` pasa a ser un envoltorio de una línea sobre ella, así que los 13
  tests de precedencia anteriores siguen sin tocarse. Tres tests nuevos:
  `the_entry_pick_returns_nothing_without_interfaces` (lista vacía → `None`, la
  dirección de loopback no es una interfaz), `the_entry_pick_agrees_with_the_address_pick`
  (mismo ganador que `pick_best_ip` con `tailscale0`/`wg0`/`docker0`/`eno1`, y el
  ganador es `eno1`) y `the_winning_entry_keeps_its_interface_name`
  (`wlp2s0`, no solo el cuadro de la IP).
- **`crates/mando-server/src/lib.rs`:** el nombre viaja junto a la IP.
  `AppState` gana `local_interface: Option<&'static str>` con
  `with_local_interface(...)` (para tests y supervisores que fijen la topología),
  `SharedState` gana `local_interface: Option<String>` —fuera de `/api/status`,
  cuya forma no cambia— y `build_shared` resuelve el par en una sola enumeración:
  `(entry.address, entry.name)` cuando detecta, o lo fijado a mano. `announce()`
  construye `Announcement::new(ip, puerto).with_interface(...)`.
- **`crates/mando-server/src/discovery.rs`:** `Announcement` gana
  `interface: Option<String>` y `with_interface(...)` (deja de ser `Copy`, sigue
  siendo `Clone`); `resolve_interface` pregunta
  `Server.GetNetworkInterfaceIndexByName(s nombre) -> i` y su resultado pasa por
  la función pura `choose_interface`, que descarta índices negativos; ese
  `interface_index` es el primer argumento de **`AddAddress` y `AddService`**,
  ambos con `PROTO_INET`. Si el nombre es desconocido (Avahi responde
  `No such device`) o el índice no sirve, `unwrap_or(IF_UNSPEC)` y **un** aviso en
  español que nombra la interfaz: la publicación se degrada, no falla.
- **Tests nuevos (6) y qué entorno los pone rojos:**
  - `the_entry_pick_returns_nothing_without_interfaces`,
    `the_entry_pick_agrees_with_the_address_pick`,
    `the_winning_entry_keeps_its_interface_name` (network): rojos si la escalera
    del `entry` se separa de la de la IP o si pierde el nombre; comprobado
    quitando la preferencia cableada/inalámbrica de `pick_best_entry`
    (MUTACIÓN G: `wired_and_wireless_names_win_over_the_rest` en rojo, `58
    passed; 1 failed`).
  - `the_announcement_carries_the_interface_that_holds_the_ip` (router): rojo si
    el cableado pierde el nombre y el `Announcement` llega con `interface: None`;
    MUTACIÓN D comprobada quitando `.with_interface(...)` (`7 passed; 1 failed`).
    Además fija el conjunto exacto de claves de `/api/status`, para que el nombre
    de la interfaz no se cuele en el payload.
  - `the_resolved_interface_index_reaches_both_dbus_records` (nivel de fuente,
    como el test de sockets de L18): afirma que el cuerpo de `AddAddress` y el de
    `AddService` usan `interface_index` y no `IF_UNSPEC`, y que el respaldo sigue
    siendo `unwrap_or(IF_UNSPEC)`. Caza dos regresiones: que cualquiera de los dos
    registros vuelva a anunciarse en todas (lo que puso el servicio en `lo` y
    `tailscale0` en el run de L18) y que el respaldo deje de degradar, porque
    entonces un nombre desconocido haría que Avahi rechazara el grupo entero.
    MUTACIÓN E comprobada devolviendo `IF_UNSPEC` solo en `AddService`
    (`7 passed; 1 failed`).
  - `a_known_interface_index_is_used_as_answered` y
    `an_unusable_lookup_degrades_to_every_interface` (unitarios de `discovery`):
    rojos si el índice resuelto se descarta o si un `-1`/`None` se propaga a
    D-Bus; MUTACIÓN F comprobada quitando el filtro de índices negativos (`58
    passed; 1 failed`).
- **Verificación en vivo** (`./target/debug/mando serve --port 7399`, PID exacto
  `1810320` para el `SIGTERM`):
  - `avahi-browse -rt _http._tcp` con el servidor en marcha:
    ```
    +   eno1 IPv4 mando                                         Web Site             local
    =   eno1 IPv4 mando                                         Web Site             local
       hostname = [mando.local]
       address = [192.168.1.123]
       port = [7399]
       txt = []
    ```
    Ninguna línea de `mando` en `lo` ni en `tailscale0` (antes salían las tres;
    sólo queda el otro servicio de la LAN, `shelly1-...`, en `eno1`).
  - `/api/status`:
    `{"status":"ok","time":"2026-12-05T15:55:19.595Z","localIp":"192.168.1.123","port":7399,"mdns":"mando.local:7399","gamepadClient":false,"activeControllers":0,"version":"0.1.0","protocol":1}`
    — misma forma y mismas nueve claves que en L18.
  - `getent hosts mando.local` → `192.168.1.123   mando.local`.
  - `ss -lunp | grep 5353` antes, durante y después: sólo `0.0.0.0:5353` y
    `[::]:5353`, sin ninguna entrada de mando.
  - `SIGTERM` al PID `1810320`: salida 0 y «parando el servidor». Después:
    `avahi-browse -rt _http._tcp | grep -c mando` → 0, `getent hosts mando.local`
    → rc 2, `avahi-resolve` agota el tiempo, y `ss -ltn | grep 7399` no muestra
    ningún listener: el puerto queda libre.
- **Respaldo verificado en vivo** (build temporal con el nombre forzado a
  `interfaz-inexistente`, luego revertido): aviso
  `WARN mando_server::discovery: Avahi no conoce la interfaz; se publica
  mando.local en todas interface="interfaz-inexistente"`, la publicación **sí**
  tiene éxito (`"mdns":"mando.local:7399"`, `getent hosts mando.local` →
  192.168.1.123) y el registro vuelve a verse en `eno1`, `lo` y `tailscale0`, que
  es exactamente `IF_UNSPEC`. Al parar, el registro desaparece igual.
- **Verificación:** `cargo run -p xtask -- ci` verde con **122 tests** (2
  `mando-app`, 18 `mando-core`, 4 `mando-input`, 59 unitarios de `mando-server`
  —19 de red, 2 de `discovery`, el resto de sesión, reloj, layouts y estáticos sin
  cambios—, 8 de estáticos y QR, 8 de descubrimiento, 3 de `health`, 7 de
  layouts, 6 de status, 7 de WebSocket), con `cargo fmt` y
  `cargo clippy --workspace --all-targets -- -D warnings` limpios. Los 115 tests
  de L18 siguen pasando sin cambios: ningún test existente se debilitó ni se
  borró, y sólo se añadieron los 7 nuevos que describen la conducta nueva.

**L20 (verificación T7, 2026-12-05):** mando virtual real por `/dev/uinput`
entregado. Es la spec S2 sobre Linux: el dispositivo es un Xbox 360 auténtico y
cada cliente tiene el suyo, con liberación por diseño al desconectar.

- **Librería:** `evdev` **0.13.2**, resuelta con
  `cargo add --dry-run -p mando-input evdev`, declarada en
  `[workspace.dependencies]` y usada con `.workspace = true` como dependencia
  **sólo de Linux** (`[target.'cfg(target_os = "linux")'.dependencies]`). Sí
  expresa la identidad: `InputId::new(BusType::BUS_USB, 0x045e, 0x028e, 0x0114)`
  más `VirtualDeviceBuilder::name`, `with_keys(&AttributeSet<KeyCode>)` para las
  doce teclas y `UinputAbsSetup::new(AbsoluteAxisCode, AbsInfo::new(0, min, max,
  0, 0, 0))` por eje, que es lo que fija `-32768..=32767` y `0..=255`.
  `VirtualDevice::emit` añade el `SYN_REPORT` de cada lote, así que el actor sólo
  manda el evento y el kernel recibe el lote cerrado.
- **Límite real encontrado (no degradación silenciosa):** `evdev` 0.13.2 **no**
  expone `UI_DEV_DESTROY`; su módulo `sys` es privado y el ioctl directo sería
  `unsafe`, que el workspace prohíbe. El `Drop` del actor cierra el descriptor y
  con eso consigue exactamente el mismo efecto: `uinput_release` del kernel llama
  a `uinput_destroy_device`, de modo que el dispositivo —y con él todos sus
  botones y ejes— desaparece. Está documentado en el propio `Drop` y probado
  contra sysfs; no depende de ningún "release all" del llamador.
- **Identidad declarada:** nombre `Microsoft X-Box 360 pad`, `BUS_USB` (`0003`),
  `045e:028e`, versión `0114`; `EV_KEY` con las doce teclas en el orden de ADR
  0002 (`BTN_SOUTH/EAST/NORTH/WEST`, `BTN_TL/TR`, `BTN_TL2/TR2`, `BTN_SELECT`,
  `BTN_START`, `BTN_THUMBL/THUMBR`; las dos de gatillo se declaran aunque el
  layout no las use porque SDL espera el juego completo) y `EV_ABS` con
  `ABS_X/Y` y `ABS_RX/RY` en `-32768..=32767` y `ABS_Z/RZ` en `0..=255`.
- **Escala en un solo sitio** (`crates/mando-input/src/uinput.rs`):
  `stick_value` mapea `-1.0..=1.0` con cada mitad en su rango propio
  (`*32767.0` de 0 a 1, `*32768.0` de -1 a 0), así que `-1.0 → -32768`,
  `0.0 → 0` y `1.0 → 32767` son exactos; `trigger_value` redondea `0.0 → 0`,
  `0.5 → 128`, `1.0 → 255`. Un valor no finito deja el eje en el centro en vez de
  clavarlo en un tope. Es la única conversión `f32 → i32` del árbol y lleva un
  `#[expect(clippy::cast_possible_truncation, reason = "…")]` sobre la función —
  no un `#[allow]` ni un lint relajado: el `expect` falla si alguien quita el
  cast, y el resto del workspace sigue con pedantic y `-D warnings`. *Decisión
  para el revisor:* es la forma autocontrolada de decir lo mismo que ya dice
  `session.rs` con un `allow` para el mismo estrechamiento.
- **Actor por dispositivo** (`UinputPad`): un hilo propio con un canal `mpsc`
  que posee el `VirtualDevice`; `open()` no vuelve hasta que el kernel ha creado
  el dispositivo, así que un handle que existe siempre se puede escribir. `Drop`
  cierra el canal, el hilo sale del bucle y suelta el dispositivo, y el `Drop` une
  el hilo, de modo que cuando el handle desaparece el aparato ya está destruido.
  Un fallo de escritura se registra con `warn!` en español («no se pudo escribir
  en el mando virtual: el cliente sigue conectado») y no envenena ni al hilo ni a
  la sesión.
- **Servidor:** `mando_input::PadFactory` (una fábrica por proceso, un mando por
  cliente) y `platform_factory()` como respuesta de la plataforma.
  `AppState` gana `pad_factory: Option<Arc<dyn PadFactory>>` con
  `with_pad_factory(...)` y **deja de ser `Copy`**; `AppState::new` no instala
  backend (así los tests no dependen de `/dev/uinput`) y `mando serve` instala el
  real. `build_shared` lo **sonda una vez**: crea un mando de prueba y lo suelta,
  y sólo si esa creación funciona pone `pad_backend_available` a `true`. Si falla,
  un único aviso al arrancar y se sigue sirviendo con `NullFactory`; crear sesión
  pide el mando a la fábrica (`SessionManager::with_factory` + `assign`) y si esa
  creación falla en caliente el cliente se conecta con `NullPad` y un aviso por
  cliente. `/api/status` y `/health` no cambian de forma.
- **El test de status existente no se debilitó:** usaba
  `with_pad_backend_available(true)`, que desaparece al dejar de haber dos
  fuentes de verdad. Ahora usa una fábrica de prueba que sí crea mando y las
  aserciones (`gamepadClient: true`, `activeControllers: 2`, y `0` tras
  liberar) son las mismas.
- **Verificación en vivo** (`./target/debug/mando serve --port 7399`, PID
  `1836109` para el `kill`; cliente WebSocket en Python sobre socket real):
  - `/api/status` antes de conectar:
    `{"status":"ok","time":"2026-12-05T16:25:00.661Z","localIp":"192.168.1.123","port":7399,"mdns":"mando.local:7399","gamepadClient":true,"activeControllers":0,"version":"0.1.0","protocol":1}`.
    El arranque registra `mando.local publicado` y `servidor escuchando` y **no**
    emite el aviso de backend ausente: la sonda creó y destruyó su mando.
  - `hello` del socket: `{"type":"hello","playerId":1,...,"layout":"default",
    "message":"Conectado como Mando 1"}`, o sea que la sesión creó el mando.
  - `sysfs` (`/sys/class/input/event258/device/`, enlace a `.../input/input…`):
    `name = Microsoft X-Box 360 pad`, `id/bustype = 0003`, `id/vendor = 045e`,
    `id/product = 028e`, `id/version = 0114`. El kernel publica además el nodo
    `js` del mismo dispositivo.
  - Eventos leídos de `/dev/input/event258` tras
    `{"type":"button_down","button":"BA"}` y
    `{"type":"axis","axis":"leftX","value":1.0}`:
    ```
    type=EV_KEY(1)    code=BTN_SOUTH(0x130) value=1
    type=EV_SYN(0)    code=SYN_REPORT(0x0)  value=0
    type=EV_ABS(3)    code=ABS_X(0x0)       value=32767
    type=EV_SYN(0)    code=SYN_REPORT(0x0)  value=0
    ```
    `EVIOCGKEY` con el botón pulsado: `0x130`. `/api/status` con el cliente
    dentro: `"gamepadClient":true,"activeControllers":1`.
  - Al cerrar el socket: `sysfs` para el mando queda vacío (`[]`), `EVIOCGKEY`
    sobre el descriptor que había visto la pulsación responde
    `[Errno 19] No such device`, y `/api/status` vuelve a `activeControllers: 0`.
    Ningún botón pegado: no queda dispositivo donde quedarse pulsado.
  - `ss -lunp | grep 5353` antes, durante y después: sólo `0.0.0.0:5353` y
    `[::]:5353` de `avahi-daemon`, ninguna entrada nueva.
  - `kill 1836109` (PID exacto): puerto 7399 libre, proceso ausente, y ningún
    `Microsoft X-Box 360 pad` en `/sys/class/input/*/device/name`.
- **Respaldo verificado en vivo, sin tocar el sistema:** dentro de
  `unshare -rm` con un `tmpfs` sobre `/dev` (sin `/dev/uinput`), `mando serve
  --port 7398` arranca igual y deja **un** aviso en español:
  `WARN mando_server: sin mando virtual en este equipo: los clientes se conectan
  sin mando error=el backend de entrada no está disponible: no se pudo crear el
  mando virtual en /dev/uinput: No such file or directory (os error 2)`, seguido
  de `servidor escuchando`; `/api/status` responde
  `"gamepadClient":false,"activeControllers":0` y el proceso sale con 0 al
  recibir la señal. El registro del log vive en el `tmpfs` privado del namespace,
  así que no deja nada en `/tmp`.
- **Tests nuevos (16; cada uno declara en su comentario el entorno que lo pone
  rojo)**: 7 unitarios en `crates/mando-input/src/uinput.rs`, 5 de integración
  en `crates/mando-input/tests/uinput.rs`, 2 unitarios en
  `crates/mando-server/src/session.rs` y 2 en
  `crates/mando-server/tests/pads.rs`.
  - `the_device_identity_is_the_one_sdl_maps_to_an_xbox_360_pad`: rojo si el
    nombre o `045e:028e/0114` derivan; RED observado declarando `BUS_VIRTUAL`
    (`left: BUS_VIRTUAL, right: BUS_USB`).
  - `the_declared_key_capabilities_are_the_twelve_xbox_360_buttons`,
    `every_pad_button_maps_to_its_kernel_key_code`,
    `every_pad_axis_maps_to_its_kernel_axis_and_range`,
    `each_axis_reading_uses_the_scale_of_its_own_range`: rojos si falta una
    capacidad, dos botones comparten código, un eje cambia de código o de rango,
    o un gatillo se escala como stick. RED observado con los mapeos en `todo!()`
    (`not yet implemented`) antes de escribirlos.
  - `stick_endpoints_are_exact`: rojo si un extremo queda a un paso; RED
    observado con la escala ingenua `*32767.0` para las dos mitades
    (`left: -32767, right: -32768`). Cubre además clamp, monotonía y `NaN`.
  - `trigger_endpoints_are_exact`: rojo si se trunca en vez de redondear; RED
    observado con `as i32` sobre `*255.0` (`left: 127, right: 128`).
  - `the_created_device_reports_the_xbox_360_identity`: rojo en una máquina sin
    `/dev/uinput` escribible (falla con la instrucción de `modprobe uinput` y la
    regla udev del ADR 0004, no se salta) o si la identidad no llega al kernel.
  - `dropping_the_pad_destroys_the_device`: rojo si el handle deja de ser el
    dueño del descriptor y el aparato sobrevive. MUTACIÓN comprobada filtrando el
    `VirtualDevice` con `mem::forget`: `0 passed; 5 failed`.
  - `dropping_a_pad_while_a_button_is_held_leaves_no_pressed_button`: rojo si la
    pulsación no llega al kernel o si el dispositivo no se destruye con el botón
    dentro; misma MUTACIÓN, mismo rojo (5 de 5 en rojo).
  - `the_kernel_sees_the_declared_ranges_and_full_scale_values`: rojo si los
    rangos declarados no son `-32768..=32767` / `0..=255`, o si un eje a tope no
    llega al kernel como `32767` / `255`; misma MUTACIÓN.
  - `each_pad_is_its_own_device`: rojo si dos clientes comparten dispositivo o si
    soltar uno se lleva el del otro; misma MUTACIÓN.
  - `a_session_gets_the_pad_its_factory_creates`: rojo si `assign` construye un
    `NullPad` en vez de pedir el mando. MUTACIÓN comprobada (`1 passed; 1
    failed`), el que falla es éste.
  - `a_factory_failure_keeps_the_session_alive`: rojo si un backend ausente
    rechaza al cliente o entra en pánico.
  - `a_factory_that_creates_pads_turns_the_backend_on`: rojo si
    `pad_backend_available` deja de seguir a la fábrica, si la sonda de arranque
    deja un mando vivo o si las sesiones no escriben en el mando de la fábrica.
    MUTACIÓN comprobada sustituyendo la sonda por `is_some()`: `0 passed; 2
    failed`.
  - `a_factory_that_cannot_create_pads_leaves_the_backend_off`: rojo si un
    equipo sin backend rechaza clientes, reintenta la fábrica muerta por cliente
    (un aviso, no uno por conexión) o anuncia mandos que no tiene. Misma
    MUTACIÓN: el mensaje es «the backend is probed exactly once at startup».
  - Nota de entorno: los cinco tests de integración se serializan con un `Mutex`
    del propio binario de test porque todos buscan *el* mando Xbox 360 en sysfs,
    y el nodo `/dev/input/eventN` no es legible hasta que udev aplica permisos;
    `open_event_node` reintenta y, si nunca llega, falla pidiendo la regla udev
    del ADR 0004 en vez de saltarse la prueba.
- **Verificación:** `cargo run -p xtask -- ci` verde con **138 tests** (2
  `mando-app`, 18 `mando-core`, 11 de `mando-input` —4 previos + 7 nuevos—, 5 de
  integración de `mando-input`, 61 unitarios de `mando-server`, 8 de estáticos y
  QR, 8 de descubrimiento, 3 de `health`, 7 de layouts, 2 de mando, 6 de status,
  7 de WebSocket), con `cargo fmt --all --check` y
  `cargo clippy --workspace --all-targets -- -D warnings` limpios. Los 122 tests
  de L19 siguen pasando; ninguno se debilitó ni se borró.

**L21 (T7 verificado; revisión bloqueada por el proveedor, 2026-12-05):** el
mando virtual funciona y lo comprobé contra el kernel, no contra el informe del
escritor:

| Comprobación | Resultado |
|---|---|
| sysfs | `name: Microsoft X-Box 360 pad`, `bustype 0003`, `vendor 045e`, `product 028e`, `version 0114` |
| botón A desde un cliente WebSocket | el kernel recibió `KEY 0x130 = 1` (BTN_SOUTH) |
| `leftX = 1.0` | el kernel recibió `ABS 0x0 = 32767` |
| `/api/status` con cliente | `gamepadClient: true`, `activeControllers: 1` |
| al desconectar | dispositivo fuera de sysfs, `activeControllers: 0` |
| puerto 5353 | intacto, solo `avahi-daemon` |
| `cargo run -p xtask -- ci` | 138 tests, 0 fallos |

**La revisión nativa de este candidato no existe.** Dos `review start` (forwards
`gentle_review_run`, 3 lentes) devolvieron `native-operation-failed` /
`provider-unavailable` en ~180 ms, con `lineage_created: false`,
`mutation_performed: false` y **sin diagnósticos**, mientras el propio bloqueo
pedía inspeccionar unos «diagnósticos sanitizados devueltos» que no venían.

Descartado como causa: se eliminó un `REVIEW-MAINTENANCE.lock` huérfano de 0
bytes entre el primer intento y el segundo (ningún proceso lo tenía abierto) y el
resultado fue idéntico. Diferencias observadas respecto a los tres `start` que sí
funcionaron: 3 lentes en vez de 2, y un lineage compacto en estado `escalated` en
el store. No se afirma causa raíz.

Autoridad comprobada sana tras los fallos: `inspect-authority` válido y completo,
1 entrada, 0 aristas, 0 diagnósticos, 0 salidas sancionadas; `repair --preflight`
`unsupported` con 0 candidatos elegibles.

**Disposición del usuario:** se redactó el informe del defecto con evidencia
saneada y **se decidió no reportarlo** (`continue_without_reporting`): ninguna
operación en GitHub, ninguna búsqueda, ningún comentario. Como el fallo ocurrió
antes de cualquier envelope de consentimiento, la invocación de declive exigida
por el skill no existe, así que se cierra en fallo cerrado sin sustituirla. La
revisión de T7 queda sin acta, junto a la de T5.2.

Consecuencia práctica para los próximos slices: mientras el `start` siga
fallando, ningún candidato obtendrá veredicto. Antes de escribir más código hay
que probar un `start` con 2 lentes en un candidato nuevo; si también falla, la
vía es desactivar RDD para el clon, no seguir acumulando actas sin firma.

**L22 (verificación T9, 2026-12-05):** regla udev y `mando doctor --fix-udev`
entregados. Es la spec S3 (el instalador lo hace todo, sin configuración
técnica) sobre S7 (el mismo `install.sh` sirve en cualquier distro): sin esta
regla, en una instalación limpia `/dev/uinput` es `root:root 0600`, no se crea
ningún mando virtual y la app no funciona. En esta máquina el nodo es
`crw-rw----+ root:input` y el usuario está en `input`, así que todo funcionaba
por casualidad; eso es exactamente lo que esta tarea deja de necesitar.

- **Archivos nuevos, y única fuente de verdad.** `packaging/` (raíz del repo) es
  lo que empaquetará también T11, y el binario embebe los mismos bytes con
  `include_str!("../../../packaging/…")`: no hay una segunda copia del contenido
  en el árbol Rust. `60-mando-uinput.rules` (sha256
  `ef64a634c3f04e8dbc32efd3113d23d53b4ed064ad9cb02faa46a96a4c6fd84b`) es un
  comentario y las tres directivas exactas, sin `GROUP=` y sin `MODE=`:

  ```
  # TAG+="uaccess" is deliberate: logind grants the ACL to the user of the
  # active session, so nobody has to be added anywhere and daily use needs no
  # root at all. OPTIONS+="static_node=uinput" creates the node even before the
  # module has been autoloaded.
  KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"
  ```

  `mando-uinput.conf` (sha256
  `a771c9695d7283f7771adc00b680bd27391e6ac00e9fd026f4796067ee9a87eb`) contiene
  una sola línea, `uinput`.
- **Forma del plan** (`crates/mando-app/src/udev.rs`), función pura sobre un
  `State { device_writable, files{rules,module}, wrappers{pkexec,sudo} }`.
  Escribible → `Plan::NothingToDo`. Si no, tres pasos como máximo: `tee` de la
  regla a `/etc/udev/rules.d/60-mando-uinput.rules`, `tee` del módulo a
  `/etc/modules-load.d/mando-uinput.conf`, y un tercer paso con las dos
  invocaciones `udevadm control --reload-rules` y `udevadm trigger
  --name-match=uinput`. Un archivo cuyo contenido ya coincide no genera paso, y
  el paso de recarga **siempre** se emite (los archivos pueden estar bien y la
  ACL sin aplicar todavía). El envoltorio de privilegios se elige ahí mismo:
  `pkexec` si existe, `sudo` si no, y `FixError::NoEscalation` si no hay
  ninguno, en vez de fingir una escritura sin privilegios. El contenido viaja
  por la entrada estándar de `tee`, así que no hay archivo temporal ni `sh -c`
  con rutas entrecomilladas a mano.
- **Ejecución separada de la decisión.** `apply(&plan, dry_run, &executor)` es
  genérico sobre el trait `Executor`; el único ejecutor real es
  `SystemExecutor`, que es el único sitio del árbol que hace `spawn`. Con
  `dry_run` la función vuelve antes de tocar el ejecutor.
- **Salida real de `--dry-run` con `/dev/uinput` no escribible**, capturada
  dentro de `unshare -rm` con un `tmpfs` sobre `/dev` (el `/dev/uinput` real
  nunca se tocó, y `--fix-udev` no se ejecutó nunca sin `--dry-run`):

  ```
  Plan para arreglar /dev/uinput (no escribible), con «pkexec»:
    1. instalar /etc/udev/rules.d/60-mando-uinput.rules
       $ pkexec tee /etc/udev/rules.d/60-mando-uinput.rules
         (el contenido va por la entrada estándar)
    2. instalar /etc/modules-load.d/mando-uinput.conf
       $ pkexec tee /etc/modules-load.d/mando-uinput.conf
         (el contenido va por la entrada estándar)
    3. recargar las reglas de udev y volver a activar uinput
       $ pkexec udevadm control --reload-rules
       $ pkexec udevadm trigger --name-match=uinput

  Simulación: no se ha escrito nada ni se ha pedido ninguna contraseña.
  ```

  Mismo escenario con `PATH` sin `pkexec` ni `sudo`: error
  `no hay «pkexec» ni «sudo»: …` y salida 1. En esta máquina, sin namespace,
  `--fix-udev --dry-run` imprime `Nada que hacer: /dev/uinput ya es escribible
  por el usuario actual.` y sale con 0; `mando doctor` sin banderas sigue
  imprimiendo las cinco comprobaciones de siempre, con los mismos textos.
- **`--dry-run` sin `--fix-udev`** se rechaza con
  `«--dry-run» solo tiene sentido junto a «--fix-udev»` y salida 1. Antes de esa
  guarda el flag se ignoraba en silencio y se imprimía el informe normal: es el
  RED observado de su test.
- **Cómo se prueba que ningún test puede escalar.** Todo test que llega a
  ejecutar usa el `Recorder` inyectado, que sólo apunta la línea de órdenes y
  devuelve el fallo simulado que se le pida; el único test que usa
  `SystemExecutor` ejecuta `tee` sobre un archivo de un directorio temporal
  propio, nunca `sudo`, `pkexec` ni `udevadm`, y nunca escribe bajo `/etc`. Los
  directorios temporales se crean con `std::env::temp_dir()` y un `Drop` los
  borra aunque falle una aserción.
- **Tests nuevos (16; cada uno declara en su comentario qué lo pone rojo)**:
  - `the_rules_file_grants_access_through_uaccess_and_never_a_group` y
    `the_module_file_is_exactly_uinput`: fijan el contenido embebido. RED
    comprobado por mutación, no supuesto: sustituyendo la regla por
    `GROUP="input", MODE="0660"` y el módulo por `uinput\ndrm`, los dos fallan;
    restaurados los archivos, los sha256 vuelven a ser los de arriba.
  - `a_locked_device_gets_the_three_steps_in_order`,
    `a_writable_device_needs_no_step`,
    `a_rules_file_that_already_matches_is_not_written_again`,
    `matching_files_still_need_the_udev_reload`, `pkexec_is_preferred_over_sudo`,
    `sudo_is_used_when_pkexec_is_absent`, `no_escalation_tool_at_all_is_an_error`:
    RED observado con `plan` en `todo!()` (`not yet implemented: RED: no plan is
    built yet`).
  - `a_dry_run_prints_the_plan_and_runs_nothing`,
    `a_dry_run_of_a_writable_device_says_so`,
    `applying_the_plan_runs_every_command_in_order`,
    `a_failing_command_stops_the_plan`: RED observado con `render` y `apply` en
    `todo!()`.
  - `a_file_only_matches_the_content_the_plan_would_write`: RED observado con
    `file_matches` en `todo!()`. `the_real_executor_feeds_the_file_content_through_stdin`:
    RED observado con `SystemExecutor::run` en `todo!()`.
  - `a_dry_run_without_the_fix_flag_is_rejected` (en `doctor.rs`): RED observado
    en la CLI real, que ignoraba el flag.
  - Total de la ejecución en rojo: `4 passed; 13 failed` con los cuerpos en
    `todo!()`; después, verde.
- **Decisión para el revisor:** el estado de entrada se agrupó en
  `State{device_writable, files: Files{rules,module}, wrappers: Wrappers{pkexec,sudo}}`
  porque `clippy::struct_excessive_bools` (pedantic, `-D warnings`) rechaza más
  de tres `bool` en una estructura. No hay ningún `#[allow]` ni lint relajado
  en el slice; también se ajustó `check_device_writable` para sondear el nodo
  con `udev::probe_device()`, de modo que el informe y el arreglo no puedan
  discrepar sobre qué significa «escribible».
- **Verificación:** `cargo run -p xtask -- ci` verde con **154 tests** (18
  `mando-app` —16 nuevos—, 18 `mando-core`, 11 `mando-input`, 5 de integración
  de `mando-input`, 61 unitarios de `mando-server`, 8 de estáticos y QR, 8 de
  descubrimiento, 3 de `health`, 7 de layouts, 2 de mando, 6 de status, 7 de
  WebSocket), con `cargo fmt --all --check` y
  `cargo clippy --workspace --all-targets -- -D warnings` limpios. Los 138 tests
  de L20 siguen pasando; ninguno se debilitó ni se borró.
- **Pendiente de T9:** la «prueba funcional con mando de prueba» de la fila de
  la tabla no vive en `doctor`. La sonda de arranque que crea y destruye un
  mando ya existe desde T7 (`build_shared`), y ADR 0004 la sitúa en el
  instalador, que es T11: ahí debe ejecutarse después de aplicar la regla para
  que el gate del instalador compruebe la creación real del dispositivo. Tampoco
  se tocó `web/`, los layouts, `build.rs`, `discovery.rs` ni `uinput.rs`.

**L23 (verificación independiente de T9, 2026-12-05):** veredicto favorable, sin
bloqueantes. Comprobado de forma independiente: `mando doctor` sigue diciendo lo
mismo (mismos cinco textos, mismo código de salida, `probe_device` es el mismo
`OpenOptions`), ningún test puede escalar privilegios ni escribir en `/etc`, y
`--dry-run` no puede alcanzar el ejecutor **por la ruta del código**, no por el
nombre del test. 154 tests verdes con `CARGO_NET_OFFLINE=true`.

Avisos que quedan como T9.1, decididos ahora y no arreglados a medias:

- **A1 (real, afecta al instalador):** tras `udevadm trigger` se sondea
  inmediatamente, y `trigger` solo encola eventos: una instalación correcta puede
  reportarse como `falló…/sigue sin ser escribible` con código 1. T11 no puede
  colgar su puerta de esto. Arreglo: `udevadm settle` acotado o reintento del
  sondeo con espera, con el sondeo y el reloj inyectables para poder probarlo.
- **A2 (mensaje):** `uaccess` solo da ACL al usuario de la sesión logind activa,
  así que en un equipo sin sesión gráfica el arreglo nunca funciona y el consejo
  («cierra la sesión o reinicia») es falso. Hay que nombrar el caso.
- **A3 (alcance):** `device_writable` implica «nada que hacer», así que en una
  máquina como esta —donde ya es escribible por otra vía— nunca se instala el
  fichero de `modules-load.d` y la persistencia tras reiniciar queda al azar. La
  detección de envoltorios también es solo por `PATH`. El instalador de T11 debe
  instalar siempre ambos ficheros, sin depender del estado actual.
- **Alcance aceptado:** la «prueba funcional con mando de prueba» de la fila T9
  no se implementa en `doctor`; se queda en el instalador (T11), que es donde
  ADR 0004 la sitúa. La parte `--fix-udev` de T9 sí está hecha.

**L24 (T9.1: los tres avisos de L23, 2026-12-05):** cerrados A1, A2 y A3 sin
tocar el plan de comandos: los tres eran defectos del sondeo, del mensaje y del
alcance, no de lo que se ejecuta. Ningún test nuevo duerme, escala ni escribe
fuera de `TMPDIR`.

- **A1 — una instalación correcta ya no se reporta como fallo.**
  `udevadm trigger` sólo encola el evento, así que sondear una vez justo después
  convertía un arreglo bueno en `falló…` con código 1 y habría hecho que la
  puerta de T11 rechazara una máquina que funciona. No se añadió `udevadm
  settle`: el plan sigue teniendo los mismos tres pasos y las mismas dos
  invocaciones. Lo que cambió es el sondeo: `wait_until_writable(&probe,
  &waiter)` lo repite hasta `PROBE_ATTEMPTS` (10) veces con `PROBE_INTERVAL`
  (200 ms) entre intentos —nueve esperas, ~1,8 s— y para en el primer éxito,
  devolviendo `ProbeReport { attempts, last_error }`. El sondeo es un `Fn() ->
  io::Result<()>` inyectado y la espera un trait `Waiter`; `SystemWaiter` es el
  único sitio que llama a `thread::sleep`, y sólo lo usa `fix()`. `fix()` imprime
  `describe(&report)` y sólo falla si el informe no tuvo éxito.
- **A2 — el consejo nombra el caso sin sesión gráfica.** El mensaje exacto
  cuando el sondeo nunca funciona:

  ```
  se aplicó el arreglo pero /dev/uinput sigue sin ser escribible tras 10 sondeos (permission denied). Si esta máquina no tiene sesión gráfica (SSH, un servidor, o sólo la controlas desde el móvil), la ACL de logind no llega nunca: añade tu usuario al grupo «input» con «sudo usermod -aG input $USER» y vuelve a entrar. Si sí tienes sesión gráfica, cierra la sesión y vuelve a entrar, o reinicia, para que logind la aplique.
  ```

  y, cuando funciona, `… ya es escribible por el usuario actual (sondeo N de
  10).` La regla udev **no** cambia (sigue siendo `TAG+="uaccess"`, sin grupo) y
  el grupo no se añade nunca solo: sólo se ofrece como alternativa manual para
  quien no tiene sesión logind que reciba la ACL.
- **A3 — la persistencia ya no depende de la escribibilidad de hoy.**
  `device_writable` dejó de cortocircuitar: se emiten los pasos de instalación de
  cualquier archivo ausente o distinto aunque el nodo sea escribible, y
  `NothingToDo` sólo aparece cuando el dispositivo es escribible **y** los dos
  archivos ya coinciden. El par de udev (reload + trigger) se emite siempre que
  no se devuelva `NothingToDo`, que es exactamente «se instaló algo o el
  dispositivo no funciona». Como el plan puede instalar con el dispositivo ya
  escribible, `Plan::Apply` lleva ahora `device_writable` y la cabecera impresa
  lo dice: `(/dev/uinput es escribible ahora, pero falta la configuración
  instalada)` frente a `(/dev/uinput no es escribible)`. La detección de
  envoltorios también se arregló: `find_wrapper(program, path, directories)`
  mira `PATH` **y** `/usr/bin`, `/bin`, `/usr/sbin`, `/sbin`
  (`WRAPPER_DIRECTORIES`), así que una unidad de systemd o un AppImage con un
  `PATH` mínimo ya no concluyen «no hay pkexec ni sudo» en una máquina que los
  tiene. `in_path` desapareció: era la única fuente de esa conclusión falsa.
- **Tests nuevos (5).** Cada uno lleva en su comentario qué lo pone rojo, y el
  RED se observó por mutación, no se supuso:
  - `a_probe_that_fails_twice_then_succeeds_is_reported_as_working` — RED
    limitando el bucle a un intento (`for attempt in 1..=1`): `test result:
    FAILED. 0 passed; 2 failed`, el de este test en `assert_eq!(report.attempts,
    3)`. Comprueba además que no hay sondeo después del éxito, que hay una espera
    por fallo y que todas son `PROBE_INTERVAL`, y que la salida dice «sondeo 3 de
    10» y no menciona el grupo.
  - `a_probe_that_never_succeeds_stops_after_the_bounded_attempts` — misma
    mutación, rojo en `left: 1, right: 10`, con el mensaje «exactly the bounded
    number of probes, no more». Comprueba que son 10 sondeos, 9 esperas y que el
    último error se conserva: no se rinde en silencio ni loopea.
  - `the_failure_advice_names_the_headless_case_and_its_alternative` — RED
    restaurando el mensaje antiguo («cierra la sesión y vuelve a entrar para que
    logind aplique la ACL, o reinicia»): `FAILED`, rojo en la primera aserción
    que exige `no tiene sesión gráfica`. Exige también `grupo «input»`,
    `usermod -aG input` y el camino de escritorio, así que volver al consejo que
    sólo habla de cerrar sesión o reiniciar lo pone rojo.
  - `a_writable_device_still_installs_whatever_is_missing` — RED reintroduciendo
    el cortocircuito `if state.device_writable { return Ok(Plan::NothingToDo) }`
    al principio de `plan`: `FAILED`, el plan sale `NothingToDo` y el ayudante
    del test revienta con «expected a plan to apply, got nothing to do».
    Comprueba que con `/dev/uinput` escribible y el módulo ausente el plan
    instala el módulo y recarga udev, y que el texto impreso no dice que el
    dispositivo esté roto.
  - `wrappers_are_found_outside_path` — RED sustituyendo el cuerpo de
    `find_wrapper` por sólo `PATH`: `FAILED` en «an absolute directory must be
    enough». Usa un directorio temporal con un `pkexec` ejecutable (creado, nunca
    ejecutado) y `PATH` vacío, y comprueba que `sudo` no se inventa donde no está.
- **Tests de plan cambiados (y por qué).**
  `a_writable_device_needs_no_step` pasa a
  `a_writable_device_with_matching_files_needs_no_step`: su estado lleva ahora
  los dos archivos ya coincidentes, porque «escribible» por sí solo ya no
  significa «nada que hacer» — eso era justo A3. Se cambió el ayudante `applying`
  para devolver un `Applied { escalation, device_writable, steps }` con un
  `.plan()`, porque `Plan::Apply` transporta el estado del dispositivo; los tres
  tests que construían `Plan::Apply` a mano lo hacen ahora con `.plan()`.
  `a_dry_run_of_a_writable_device_says_so` gana una aserción de que el texto de
  `NothingToDo` menciona la configuración ya instalada. Ninguna aserción se
  debilitó ni se borró: los cuatro pasos, las rutas, las dos invocaciones de
  `udevadm`, el `--dry-run` que no alcanza al ejecutor y el fallo que detiene el
  plan siguen afirmándose igual que en L22.
- **`--dry-run` con el dispositivo escribible y los archivos de persistencia
  ausentes**, que es literalmente esta máquina (no hay ningún archivo de Mando en
  `/etc`; `ls` de las dos rutas sigue dando «No existe el fichero o el
  directorio» después de imprimirlo), sin escalar nada y sin escribir nada:

  ```
  Plan para arreglar la configuración del mando (/dev/uinput es escribible ahora, pero falta la configuración instalada), con «pkexec»:
    1. instalar /etc/udev/rules.d/60-mando-uinput.rules
       $ pkexec tee /etc/udev/rules.d/60-mando-uinput.rules
         (el contenido va por la entrada estándar)
    2. instalar /etc/modules-load.d/mando-uinput.conf
       $ pkexec tee /etc/modules-load.d/mando-uinput.conf
         (el contenido va por la entrada estándar)
    3. recargar las reglas de udev y volver a activar uinput
       $ pkexec udevadm control --reload-rules
       $ pkexec udevadm trigger --name-match=uinput

  Simulación: no se ha escrito nada ni se ha pedido ninguna contraseña.
  ```

  En el caso no escribible (mismo `unshare -rm` con `tmpfs` sobre `/dev` de L22)
  la cabecera pasa a `(/dev/uinput no es escribible)` y los tres pasos son los
  mismos. `mando doctor` sin banderas sigue imprimiendo sus cinco líneas
  idénticas y saliendo con 0.
- **Verificación:** `cargo run -p xtask -- ci` verde con **159 tests** (23
  `mando-app` —18 previos y 5 nuevos—, 18 `mando-core`, 11 `mando-input`, 5 de
  integración de `mando-input`, 61 unitarios de `mando-server`, 8 de estáticos y
  QR, 8 de descubrimiento, 3 de `health`, 7 de layouts, 2 de mando, 6 de status,
  7 de WebSocket), con `cargo fmt --all --check` y
  `cargo clippy --workspace --all-targets -- -D warnings` limpios.

**L25 (T8: fase A del force-feedback + el camino completo hasta el móvil, 2026-12-05):**
la vibración del juego **sí** puede llegar al móvil sin `unsafe` en nuestro código:
`evdev` 0.13.2 hace los tres ioctls que hacían falta. La fase B (protocolo, costura
en el mando, cableado del servidor, frontend y tests) está entregada; el lector
real de `uinput` queda como paso siguiente porque necesita una decisión de
dependencia que no es de este slice.

- **Fase A — veredicto: sí, sin `unsafe`.** Las tres piezas, cada una con su API:

  1. **Anunciar rumble utilizable.** `VirtualDeviceBuilder::with_ff(&AttributeSetRef<FFEffectCode>)`
     (`evdev-0.13.2/src/uinput.rs`): «Set the force-feedback effects that can be
     emitted by this device», que emite `UI_SET_EVBIT(EV_FF)` y un
     `UI_SET_FFBIT` por efecto, **más** `with_ff_effects_max(u32)` («Set the
     maximum number for a force-feedback effect for this device»), que se copia
     a `uinput_setup.ff_effects_max` en `build()`. Con
     `FFEffectCode::FF_RUMBLE` y 16 efectos el kernel publica
     `capabilities/ff = 10000 0` y `capabilities/ev = 200003` (bit 21, `EV_FF`).
     Comprobado en esta máquina: sin FF el mismo aparato da `capabilities/ff = 0`,
     `capabilities/ev = 3` y `EVIOCSFF` responde `ENOSYS` (38) «Function not
     implemented»; con FF, `EVIOCSFF` de un efecto `FF_RUMBLE` funciona y devuelve
     `id = 0`.
  2. **Subir y borrar efectos.** El kernel pide permiso escribiendo en el
     descriptor de `uinput` un `input_event` con `type = EV_UINPUT (0x0101)`,
     `code = UI_FF_UPLOAD (1)` y `value = request_id`; al borrar, `code =
     UI_FF_ERASE (2)`. `evdev` envuelve los tres ioctls que lo contestan:
     `VirtualDevice::process_ff_upload(UInputEvent)` hace
     `unsafe { sys::ui_begin_ff_upload(...) }` y devuelve un `FFUploadEvent`
     cuyo `Drop` hace `unsafe { sys::ui_end_ff_upload(...) }`; lo mismo
     `process_ff_erase` con `ui_begin_ff_erase`/`ui_end_ff_erase`. La magnitud
     del efecto está en `FFUploadEvent::effect() -> FFEffectData`, cuyo `kind` es
     `FFEffectKind::Rumble { strong_magnitude: u16, weak_magnitude: u16 }`
     (`src/ff.rs`). Medido en esta máquina con un efecto
     `strong = 0xffff, weak = 0x8000`: el `UI_BEGIN_FF_UPLOAD` devolvió
     exactamente esos dos valores y `type = 0x50` (`FF_RUMBLE`). Matiz de API:
     `UInputEvent::from_event` es `pub(crate)`, pero el constructor público
     `UInputEvent::new(UInputCode, i32)` basta, porque `process_ff_upload` sólo
     lee `event.code()` y `event.value()`; el `(code, value)` sale de
     `InputEvent::destructure() -> EventSummary::UInput(_, UInputCode, i32)`.
  3. **Saber cuándo suena y con qué fuerza.** El kernel **sí** reenvía la
     reproducción al descriptor de `uinput` como eventos normales, no hay que
     adivinar nada: leer con `VirtualDevice::fetch_events()` (API pública) y
     `destructure()` da `EventSummary::ForceFeedback(_, FFEffectCode, i32)`.
     Medido en esta máquina escribiendo en el nodo `evdev` del aparato:
     `type=0x0015 code=0 value=1` al reproducir, `code=0 value=0` al parar,
     `code=96` (`FF_GAIN`) `value=16384` al cambiar la ganancia, y un último
     `value=0` justo antes del `UI_FF_ERASE`. La fuerza que se manda al móvil es
     `max(strong, weak) / 0xFFFF`, activada por el `value` de reproducción y
     escalada por `FF_GAIN / 0xFFFF`: todo dentro de `0.0..=1.0`.
  - **Lo que falta para cerrarlo en el mando real (no entregado aquí, a
    propósito).** `fetch_events` bloquea y pide `&mut VirtualDevice`, el mismo
    préstamo que `emit`; el actor actual sólo escribe. Hacen falta lecturas no
    bloqueantes y hay dos caminos, los dos sin `unsafe` en nuestro código:
    (a) declarar `nix` (o `rustix`) y poner `O_NONBLOCK` en el descriptor, con
    `recv_timeout` + drenaje en el hilo actual, que conserva el actor bloqueante
    del ADR 0002 y es el cambio más pequeño; o (b) activar la feature `tokio` de
    `evdev` y usar `VirtualEventStream`, que ya pone `O_NONBLOCK` y da
    `device_mut()` para escribir, a cambio de meter tokio en `mando-input` y de
    cambiar el modelo de hilo del ADR. Ninguna de las dos es una decisión de este
    slice, y por eso el mando real todavía **no** emite rumble: la costura está
    lista y probada con un mando falso, pero no se finge vibración en ningún sitio.

- **Fase B — protocolo.** `ServerMessage::Rumble { value: f32 }` en
  `crates/mando-core/src/protocol.rs`, serializado por las reglas que ya tenía el
  enum (`tag = "type"`, `rename_all = "snake_case"`,
  `rename_all_fields = "camelCase"`), así que la forma exacta es
  `{"type":"rumble","value":0.5}`. El valor se construye **sólo** con
  `ServerMessage::rumble(value)`, que recorta a `0.0..=1.0` en `clamp_rumble`; un
  valor no finito se convierte en `0.0` (no en el tope) porque significa que el
  backend no supo leer la escala del kernel, y un móvil parado es mejor que uno
  clavado a tope. El recorte vive en un solo sitio: ni el mando ni la sesión
  vuelven a escalar nada.
- **Fase B — costura en el mando.** `mando_input::RumbleSink`
  (`Arc<dyn Fn(f32) + Send + Sync>`, `Clone`, `Debug` manual que imprime
  `wired: true/false`, `RumbleSink::silent()` y `Default` sin callback) y
  `VirtualPad::attach_rumble(&mut self, RumbleSink)`, cuyo **default no hace
  nada** (`NullPad` no cambia de forma). Es un callback, no un sondeo: un mando
  que no tiene nada que contar no cuesta nada. Un mando falso guarda el sink que
  recibe y llama a `report` cuando quiere, que es exactamente lo que hacen los
  tests nuevos.
- **Fase B — cableado del servidor.** `SessionManager::assign` crea el mando y
  acto seguido le pasa un sink que escribe `ServerMessage::rumble(value)` en el
  canal de salida de **ese** cliente (`outbound.clone()`). El mensaje sale por el
  mismo brazo del `select!` que ya reenviaba `settings`, así que en
  `crates/mando-server/src/lib.rs` sólo cambió el nombre de la variable
  (`settings_rx` → `messages`, porque el canal ya no lleva sólo ajustes). «Sólo
  mientras el cliente está conectado» no es una comprobación que se pueda
  olvidar: el canal se crea por conexión y se cierra con ella, de modo que un
  mando que informe después de desconectar escribe en un canal cerrado y el
  mensaje se descarta, sin llegar nunca al socket de otro cliente.
  `vibration_enabled` **no** se filtra en el servidor: manda el frontend, que es
  el único que sabe si el móvil puede vibrar, y así no hay dos fuentes de verdad.
- **Fase B — frontend.** Sólo en `web/components/mando-gamepad.js`: una rama
  `else if (data.type === 'rumble')` en `onmessage` y un método `onRumble(value)`
  que sale sin hacer nada si `this._vibrationEnabled` es falso o no hay
  `navigator.vibrate`, normaliza a `0..1` y llama a `navigator.vibrate` con
  `Math.round(20 + level * 180)` ms (`0.5` → 110 ms, `1.0` → 200 ms); un `0`
  para la vibración en curso (`navigator.vibrate(0)`). Nada más de ese archivo
  cambió. No hay runner de JS en `web/`, así que la verificación fue
  `node --check` sobre la sintaxis de módulo: no se inventó un test que no se
  puede ejecutar.
- **Tests nuevos (8; cada uno con el entorno que lo pone rojo, en su comentario).**
  - `rumble_uses_the_documented_shape` (core): rojo renombrando el campo o el
    tag; RED observado por mutación, `Rumble { level }` →
    `left: "{\"type\":\"rumble\",\"level\":0.5}"`, restaurado el archivo vuelve a
    verde.
  - `a_rumble_outside_the_domain_is_clamped` (core): RED observado con
    `ServerMessage::rumble` sin recortar, `left: {"value":9.0}` frente a
    `{"value":1.0}`. Cubre `9.0`, `-3.0`, `0.0`, `1.0`, `NaN`, `±∞`.
  - `a_wired_sink_reports_every_request_in_order` y
    `a_silent_sink_accepts_reports_and_defaults_to_silent` (input): RED observado
    con `RumbleSink::report` en `todo!()` (`not yet implemented: RED: the sink
    keeps the value and never calls its callback`).
  - `a_pads_rumble_reaches_only_its_own_client` (unitario de sesión): RED
    observado sin cableado en `assign`, revienta en `the session must wire a
    rumble sink`; comprueba además que el otro cliente no oye nada y que un `7.0`
    del mando llega como `Rumble { value: 1.0 }`.
  - `a_fake_pads_rumble_reaches_the_connected_client`,
    `an_out_of_domain_rumble_is_clamped_on_the_wire` y
    `a_pad_rumble_after_disconnect_reaches_no_socket`
    (`crates/mando-server/tests/rumble.rs`, socket real): los tres en rojo con el
    mismo `the session must wire a rumble sink`. El tercero conecta dos clientes,
    tira el primero, espera a que la sesión se libere y hace que el mando del
    desconectado informe `0.9`: el que sigue conectado debe recibir después sólo
    su propio `0.1`, así que un `0.9` filtrado sería el primer mensaje de su
    socket. Un mando falso que sobrevive a su sesión es a propósito: un hilo de
    backend puede informar una vez más cuando ya no hay cliente.
  - Ningún test existente se debilitó ni se borró: `rumble` sigue siendo un
    `type` **desconocido** en la dirección cliente → servidor
    (`is_known_kind("rumble")` sigue en `false`, y el test de paridad que manda
    `{"type":"rumble","value":1}` al servidor sigue pasando).
- **Verificación:** `cargo run -p xtask -- ci` verde con **167 tests** (23
  `mando-app`, 20 `mando-core` —2 nuevos—, 13 `mando-input` —2 nuevos—, 5 de
  integración de `mando-input`, 62 unitarios de `mando-server` —1 nuevo—, 8 de
  estáticos y QR, 8 de descubrimiento, 3 de `health`, 7 de layouts, 2 de mando,
  3 de rumble —nuevos—, 6 de status, 7 de WebSocket), con
  `cargo fmt --all --check` y `cargo clippy --workspace --all-targets -- -D warnings`
  limpios. Los 159 tests de L24 siguen pasando.

**L26 (T8 completo: fuerza real del kernel hasta el móvil, 2026-12-05):** cierra
la deuda que L25 dejó abierta. El actor del mando ya lee su propio descriptor, así
que la vibración que un juego pide por el kernel sale por el socket de su cliente.
Sin `async` dentro de `mando-input`, sin `unsafe` y sin tocar `NullPad`.

- **Dependencia nueva: `nix` 0.29, feature `fs`.** `cargo add --dry-run -p
  mando-input nix` resuelve hoy **0.32.0**, pero ahí `fcntl` no está entre sus
  features; en **0.29** el módulo `fcntl` compila siempre y lo que sí está detrás
  de una feature es lo que usamos (`FcntlArg` y `OFlag` viven bajo `fs`). Se fija
  0.29 para casar con la que ya arrastra `evdev`, y así `Cargo.lock` sólo gana una
  arista (`nix` pasa a ser dependencia de `mando-input`), ningún paquete nuevo: es
  la misma compilación que ya estaba en el grafo. Declarada en
  `[workspace.dependencies]` y referida con `.workspace = true` sólo para Linux.
  `fcntl(F_GETFL)` + `fcntl(F_SETFL(O_NONBLOCK))` son funciones seguras, así que
  el `unsafe_code = "forbid"` del workspace sigue intacto.
- **Mecanismo, en el actor que ya existía** (`crates/mando-input/src/uinput.rs`):
  1. **Anuncio.** `create_device` añade `.with_ff(&effects)?` con `FF_RUMBLE` y
     `FF_GAIN` y `.with_ff_effects_max(FF_EFFECTS_MAX)` con 16 efectos. Medido por
     el lado cliente con `Device::supported_ff()`: el nodo `evdev` declara
     `FF_RUMBLE`, así que un juego ve rumble utilizable.
  2. **Subida y borrado.** El descriptor se pone una sola vez en `O_NONBLOCK`, y
     el bucle drena sus eventos sin bloquear: `UI_FF_UPLOAD` se contesta con
     `process_ff_upload` (el `Drop` del `FFUploadEvent` envía `UI_END_FF_UPLOAD`,
     que es lo que desbloquea el `EVIOCSFF` del cliente) y `UI_FF_ERASE` con
     `process_ff_erase`. Del `FFEffectData` sólo se guarda lo que se puede
     renderizar: `FFEffectKind::Rumble { strong_magnitude, weak_magnitude }` →
     `max(strong, weak)` por `effect_id`. Un efecto de otro tipo olvida ese id.
  3. **Reproducción.** Cada `EV_FF` pasa por `RumbleDecoder::playback(code, value)`:
     `code == FF_GAIN` ajusta la ganancia global a la escala **del kernel**
     (`0..=0xFFFF`, con un valor fuera de esa escala encajado ahí) y no informa
     nada; para un efecto conocido, `value != 0` informa
     `max(strong, weak)/0xFFFF * gain/0xFFFF` y `value == 0` informa `0.0`; un id
     desconocido no informa nada. El resultado no puede salirse de `0.0..=1.0` por
     construcción, y el **único** recorte al dominio del navegador sigue siendo
     `ServerMessage::rumble` (L25); el valor va al `RumbleSink` que la sesión ya
     cableaba en `assign`.
- **Forma del bucle y coste en despertares.** Tres pasos por vuelta: (1) drenar
  comandos con `try_recv` —primero, para que el sink esté puesto antes de que se
  pueda informar de nada—, (2) drenar el dispositivo con `fetch_events`, que en
  modo no bloqueante devuelve `EAGAIN` cuando no hay nada, y (3) un
  `recv_timeout(DEVICE_POLL_INTERVAL)` de **4 ms**. Ese plazo sólo limita lo que
  tarda en notarse la vibración (un cuarto de fotograma a 60 Hz): una pulsación o
  un eje despiertan el hilo al instante porque el canal los entrega. Coste medido
  en esta máquina con un mando inactivo: **245 despertares voluntarios por segundo**
  (teórico 250 = 1/4 ms) y **0,0070 s de CPU en 2 s = 0,35 % de un núcleo** por
  mando parado. Está escrito junto a la constante y en ADR 0002, con la frase que
  faltaba: el descriptor en modo no bloqueante y esos 250 despertares por segundo
  por mando inactivo.
- **Nada cambia para `NullPad` ni para una máquina sin `/dev/uinput`:** `NullPad`
  sigue ignorando `attach_rumble` (default del trait) y un equipo sin nodo falla
  al crear el dispositivo exactamente igual que antes, con el mismo aviso y el
  mismo `NullFactory` de respaldo. Las capacidades de FF sólo se declaran dentro
  de `create_device`, que es justo lo que no llega a ejecutarse sin nodo.
- **Prueba de extremo a extremo con el kernel de verdad**
  (`crates/mando-input/tests/uinput.rs`, misma disciplina que las demás: falla con
  la instrucción de la regla udev en vez de saltarse): se crea el mando con
  `UinputPad::open`, se le engancha un `RumbleSink` a un canal, se abre **su**
  nodo `event` como cliente `Device`, se sube un `FF_RUMBLE` y se reproduce con la
  API de `evdev` (`upload_ff_effect` + `FFEffect::play/stop`). Evidencia observada:
  - `supported_ff()` del cliente contiene `FF_RUMBLE`.
  - efecto de `0x8000` y `play(1)` → el sink recibe **0.5000076** (aserción con
    tolerancia 0,01);
  - `stop()` → **0.0** exacto;
  - efecto de `0xFFFF` y `play(1)` → **1.0** exacto, nunca por encima;
  - `stop()` → **0.0** exacto.
  - Que el `EVIOCSFF` devuelva ya prueba que alguien contesta el `UI_FF_UPLOAD`:
    sin respuesta esa llamada se queda bloqueada.
- **Cadena completa en vivo**, con el servidor real y un cliente WebSocket real
  (`./target/debug/mando serve --port 7397`, cliente en Python sobre socket con
  handshake WebSocket propio, el juego simulado desde `ctypes`/`fcntl` sobre el
  nodo `event` del mando que crea el servidor):
  - `hello` → `playerId 1`; el mando aparece en `/dev/input/event28`.
  - `EVIOCSFF` de un `FF_RUMBLE` con `strong = weak = 0x8000` → aceptado con
    `id 0` (si el actor no contestara, ese ioctl no volvería).
  - `EV_FF` de reproducción → el servidor manda al móvil
    `{"type": "rumble", "value": 0.5000076}`.
  - `EV_FF` de parada → `{"type": "rumble", "value": 0.0}`.
  - al cerrar el socket: `pads left after the client left: []`, ningún mando
    fantasma. (El primer intento usó un `target/debug/mando` viejo de L20, sin
    `with_ff`, y `EVIOCSFF` devolvió `ENOSYS` errno 38: eso es exactamente lo que
    se ve sin el anuncio, y confirma el rojo que cita el test.)
- **Tests nuevos (5; cada uno declara en su comentario qué lo pone rojo).**
  - `playing_a_rumble_effect_reports_the_uploaded_magnitude` — RED observado
    mutando `uploaded` para guardar `u16::MAX` en vez de la magnitud:
    `0 passed; 1 failed`.
  - `stopping_a_rumble_effect_reports_silence` — RED observado quitando el caso
    `value == 0`: `left: Some(1.0)` en vez de `Some(0.0)`.
  - `the_gain_scales_playback_and_is_not_a_request_of_its_own` — RED observado
    quitando el factor de ganancia: `0 passed; 1 failed`; comprueba además que
    `FF_GAIN` no informa por sí mismo, que un `0x10_0000` no puede pasar de `1.0`
    y que el valor decodificado nunca sale del dominio.
  - `an_unknown_or_erased_effect_reports_nothing` — RED observado dejando `erased`
    sin efecto: `left: Some(1.0)`.
  - `a_game_that_uploads_and_plays_a_rumble_effect_reaches_the_sink` (kernel) — RED
    observado de dos formas: quitando `with_ff`/`with_ff_effects_max`, revienta en
    `the pad must advertise force feedback to its clients` (y un `EVIOCSFF` de un
    cliente daría `ENOSYS`, errno 38, comprobado en la fase A); quitando el brazo
    `EventSummary::ForceFeedback` del actor, el sink se queda mudo y falla en
    `the pad must report the force feedback the kernel told it to render: Timeout`.
  - Los 167 tests de L25 siguen pasando; ninguno se debilitó ni se borró.
- **Verificación:** `cargo run -p xtask -- ci` verde con **172 tests** (23
  `mando-app`, 20 `mando-core`, 17 `mando-input` —4 nuevos—, 6 de integración de
  `mando-input` —1 nuevo—, 62 unitarios de `mando-server`, 8 de estáticos y QR, 8
  de descubrimiento, 3 de `health`, 7 de layouts, 2 de mando, 3 de rumble, 6 de
  status, 7 de WebSocket), con `cargo fmt --all --check` y
  `cargo clippy --workspace --all-targets -- -D warnings` limpios.

**L27 (T10: persistencia por dispositivo y escritura de layouts, 2026-12-06):**
cierra el bug de layout global y entrega las rutas de escritura del editor.

- **Fichero de configuración** (`crates/mando-server/src/config.rs`, nuevo):
  `$XDG_CONFIG_HOME/mando/config.toml`, o `~/.config/mando/config.toml` si la
  variable falta o está vacía. Forma exacta:

  ```toml
  default_layout = "default"

  [devices]
  3f2a91c0d4e5b607 = "racing"
  ```

  `default_layout` es su propio ajuste: ninguna petición por cliente lo toca.
  `[devices]` mapea huella → identificador de layout. Los layouts de usuario
  siguen en `$XDG_DATA_HOME/mando/layouts`.
- **Carga que nunca impide arrancar:** fichero ausente, vacío, ilegible o
  corrupto → **un** aviso en español (`tracing::warn!`) y valores por defecto.
  Un `default_layout = ""` se normaliza al integrado para no pedir
  `/api/layouts/`. Todas las funciones puras reciben el directorio como
  parámetro y `AppState::with_config_directory` / `with_layouts_directory` lo
  inyectan en el router, así que la suite nunca escribe en el directorio real.
- **Guardado atómico:** `ConfigWriter` (trait, inyectable) con
  `AtomicWriter` de producción: se escribe `.config.toml.<pid>-<n>.tmp` en el
  mismo directorio y se renombra encima; si algo falla se borra su temporal y el
  fichero anterior queda intacto. Un fallo de guardado no revierte la elección en
  memoria (el cliente mantiene su layout durante la sesión) pero sí se registra.
  Se evita reescribir cuando el dispositivo ya tiene ese layout.
- **Huella de dispositivo:** `session::fingerprint(user_agent, platform,
  max_touch_points)`, FNV-1a de 64 bits sobre los tres campos separados por
  `0xFF` (para que `("ab","c")` y `("a","bc")` no colisionen) y `-` como marcador
  de `maxTouchPoints` ausente, en 16 dígitos hex. Sólo se guarda la huella: el
  fichero no contiene ni el user agent ni la plataforma. Es estable entre
  reconexiones y distingue un iPad de un iPhone.
- **Aplicación por dispositivo:** al recibir `device_info`, el servidor mira la
  huella en el fichero; si ese dispositivo eligió un layout la última vez, lo
  aplica a la sesión y empuja un `settings` (sólo si cambia algo, para no
  re-renderizar en cada reconexión). Gana a lo que el navegador recuerde por su
  cuenta, que es lo que el admin eligió para ese mando. `POST
  /api/clients/{id}/settings` con `layout` cambia ese cliente y, si la huella se
  conoce, la recuerda ahí; sin huella (aún sin `device_info`) no se persiste nada.
- **Se va el parche del servidor Bun:** borrado el comentario de paridad y la
  línea `state.default_layout = layout`, que era exactamente el bug: un móvil
  eligiendo layout cambiaba lo que recibía el siguiente.
- **API de escritura** (`POST /api/layouts`, `DELETE /api/layouts/{id}`), con las
  formas que ya usa el panel:
  - `POST {id,name,areas}` → `201 {"success":true,"id":"mi-layout"}`. Los tres
    campos son obligatorios (`400 {"error":"Body inválido"}` si falta alguno);
    `id` contra `^[a-z0-9-]+$` antes de construir ninguna ruta
    (`400 {"error":"Identificador de layout inválido"}`); se escribe en el
    directorio de usuario (`{"id","name","areas"}` en pretty JSON). Si el `id`
    es de un layout integrado **se permite** (así se clona uno de serie) y se
    avisa con un `warn!` en español de que lo tapa.
  - `DELETE /api/layouts/{id}` → `200 {"success":true}`, `404 {"error":"Layout no
    encontrado"}` si no hay fichero de usuario con ese id, `400` con id inválido.
    Sólo se borra del directorio de usuario: un layout embebido no se puede
    tocar, y borrar un `id` que sólo existe en el binario es un `404`.
  - Recorrido de rutas: el `id` se valida antes de tocar el disco en las dos
    rutas (y otra vez dentro de `layouts::save`/`delete`), así que
    `../../Cargo.toml` ni se abre, ni se escribe, ni se borra.
- **Tests nuevos (25; cada uno declara en su comentario qué lo pone rojo), y el
  entorno observado para cada rojo:**
  - `what_is_saved_is_what_loads_back` — ROJO observado haciendo que
    `remember_layout` no llame al writer: `left: None`, `right: Some("racing")`.
  - `the_file_is_toml_with_a_default_layout_and_a_device_map`,
    `a_save_replaces_the_file_by_renaming_a_temporary_one` — ROJO observado
    escribiendo el destino en sitio (`std::fs::write(&target, …)`): el inodo no
    cambia, `left: 388917`, `right: 388917`.
  - `a_failing_save_leaves_the_previous_file_intact` — ROJO observado escribiendo
    el destino desde el store antes de delegar en el writer: el fichero ya está
    machacado cuando el guardado falla.
  - `a_failed_rename_removes_its_temporary_file` — ROJO observado quitando el
    `remove_file` del camino de error: queda
    `.config.toml.<pid>-0.tmp` junto al fichero.
  - `a_missing_file_is_not_an_error`, `a_corrupt_file_falls_back_to_the_defaults`,
    `an_empty_file_is_not_a_broken_start`, `a_file_without_a_default_layout_…`,
    `an_empty_default_layout_is_normalised`, `the_directory_prefers_the_xdg_config_home`,
    `without_a_directory_the_settings_live_in_memory_only`,
    `an_empty_fingerprint_is_never_remembered`,
    `saving_the_same_layout_again_does_not_touch_the_file`,
    `a_named_directory_writes_through_the_atomic_writer`.
  - `tests/warnings.rs` (un único test a propósito: `tracing` cachea el interés
    de cada *callsite* en una tabla global y un subscriber de ámbito compite con
    los *callsites* que otros tests registran en paralelo; con un solo test en su
    binario la captura es determinista): ROJO observado quitando el `warn!` del
    fichero corrupto (`left: 0`, `right: 1` de `WARN`), y ROJO observado callando
    el aviso de layout que tapa uno integrado. Cubre también los avisos de
    fichero ausente y vacío, uno cada uno.
  - `the_config_file_keeps_the_fingerprint_and_never_the_user_agent` — ROJO
    observado guardando el user agent como clave: el fichero contiene `Mozilla`
    y la clave ya no mide 16 hex.
  - `a_device_that_comes_back_gets_the_layout_remembered_for_it` — ROJO
    observado quitando la consulta al fichero en `handle_client_text`: el móvil
    que vuelve se queda con el layout por defecto y no llega ningún `settings`
    (`timeout esperando un mensaje del servidor`). Es el punto observable de la
    tarea y va por socket real, no por el helper de configuración.
  - `changing_one_clients_layout_does_not_change_the_default_for_a_new_client`
    (la regresión) — ROJO observado devolviendo `state.default_layout = layout` a
    `update_settings`: el segundo cliente recibe `racing` en su `hello`.
  - `the_default_layout_in_the_config_file_is_what_new_clients_get` — ROJO si
    `build_shared` ignora `config.default_layout()`.
  - `a_corrupt_config_file_does_not_stop_the_server` — ROJO si la carga propaga
    el error de parseo: el servidor no llega a escuchar.
  - `a_device_fingerprint_is_stable_short_and_hex` — ROJO si se usa el user agent
    como identidad: los valores no son 16 hex y colisionan al mover un carácter
    entre campos.
  - `a_saved_layout_is_listed_served_and_deleted`,
    `invalid_ids_missing_fields_and_unknown_layouts_are_rejected`,
    `deleting_an_embedded_layout_is_a_404_and_leaves_it_served`,
    `a_user_layout_that_shadows_a_builtin_one_is_served_and_deletable` — ROJO
    observado quitando `.post()`/`.delete()` del router (`405
    METHOD_NOT_ALLOWED`, `panicked at tests/layouts.rs:161`) y ROJO observado
    quitando la validación de `id` del handler (el `id` llega a la ruta y la
    respuesta es `500`/`404` en vez de `400`).
  - `writing_and_deleting_layouts_are_not_implemented_yet` **desaparece**: era el
    test que fijaba el estado que esta tarea cambia (405 en POST/DELETE). Lo
    sustituyen los cuatro tests de escritura de arriba, más estrictos: mismo
    método, cuerpo real, efectos en disco y códigos de error. Ningún otro test se
    debilitó ni se borró; los 172 de L26 siguen verdes.
- **Verificación:** `cargo run -p xtask -- ci` verde con **197 tests** (23
  `mando-app`, 20 `mando-core`, 17 `mando-input`, 6 de integración de
  `mando-input`, 78 unitarios de `mando-server` —14 nuevos—, 8 de estáticos y QR,
  8 de descubrimiento, 3 de `health`, 10 de layouts —3 nuevos—, 2 de mando, 3 de
  rumble, 6 de status, 1 de avisos —nuevo—, 12 de WebSocket —5 nuevos—), con
  `cargo fmt --all --check` y `cargo clippy --workspace --all-targets -- -D
  warnings` limpios.
- **Dependencia nueva:** `toml` 1.2 (misma MSRV 1.85 que el workspace) y
  `tracing-subscriber` como `dev-dependency` de `mando-server` para capturar los
  avisos.

**L28 (T10.1: un layout se recuerda, se aplica o se usa por defecto sólo si el
catálogo lo puede servir, 2026-12-06):** cierra el aviso A1 de la verificación
independiente de `d34d33c`. Era un defecto real, no cosmético: un id desconocido
llegaba a `config.toml`, se empujaba al móvil en cada reconexión y
`web/components/mando-gamepad.js` se quedaba sin layout (`/api/layouts/<id>` es
`404` sin `areas` y `web/components/grid-engine.js` lanza): **el mando se queda en
blanco**. Un `default_layout` escrito a mano hacía lo mismo al arrancar, y en
silencio.

- **La regla, en un solo sitio:** `layouts::exists(user_directory, id)` — el
  catálogo es exactamente lo que sirve `layouts::find`, así que un fichero de
  usuario sigue tapando al integrado con el mismo id (no cambia la semántica del
  catálogo) y un `id` con formato imposible no pasa.
- **Los tres cruces, cerrados:**
  1. `POST /api/clients/{id}/settings` con un layout que el catálogo no sirve
     → **`400 {"error":"El layout no-existe no existe"}`** (el id va en el
     mensaje) y **no cambia nada**: se valida antes de tocar la sesión, así que
     tampoco se aplican el `soundEnabled` ni el `vibrationEnabled` que vinieran en
     el mismo cuerpo, y no se escribe el fichero.
  2. `default_layout` del fichero → `ConfigStore::validate_default_layout`, que se
     llama en `build_shared` antes de que nadie lo lea: si el catálogo no lo
     sirve, cae al integrado (`default`) con **un** aviso en español («el layout
     por defecto no existe: se usa el integrado»). El fichero **no** se reescribe:
     lo escribió el usuario y el aviso vuelve a salir en el siguiente arranque.
     El `default_layout` fijado por `AppState::with_default_layout` pasa por la
     misma regla (si no existe, también cae al integrado con su aviso).
  3. Layout recordado de una huella cuyo fichero ya no está →
     `ConfigStore::remembered_layout` devuelve `Remembered::Gone`: **no se aplica**
     (la sesión pasa al layout por defecto y se empuja `settings`, para que el
     navegador no se quede con el layout que acaba de borrar), avisa **una** vez
     («el layout recordado para este dispositivo ya no existe: se usa el
     integrado») y **borra la entrada del fichero** (`forget_layout`, misma
     escritura atómica). Así la siguiente conexión de ese móvil devuelve
     `Remembered::Nothing` y no vuelve a avisar; si la escritura falla, la entrada
     se va igualmente de memoria y se registra el fallo aparte.
- **Tests nuevos (6; cada uno declara en su comentario qué lo pone rojo), con el
  entorno observado para cada rojo:**
  - `an_unknown_layout_is_rejected_and_leaves_the_config_alone` (WebSocket) —
    ROJO observado quitando la comprobación de `update_settings`: `left: 200`,
    `right: 400`, y el fichero pasa a llevar `no-existe`.
  - `an_unknown_default_layout_falls_back_to_the_builtin_one` (WebSocket) — ROJO
    observado quitando `validate_default_layout` de `build_shared`: `left:
    String("no-existe")`, `right: "default"` en el `hello`.
  - fase 5 de `tests/warnings.rs` (mismo test único de captura de logs) — ROJO con
    la misma mutación: el estado compartido se queda en `no-existe`; cubre además
    que se emite **un** solo `WARN` con «el layout por defecto no existe».
  - `a_remembered_layout_that_no_longer_exists_falls_back_to_the_default`
    (WebSocket, punta a punta: se crea `mi-layout`, se asigna, el admin lo borra,
    el móvil vuelve) — ROJO observado aplicando el recordado sin preguntar al
    catálogo: el `settings` empujado es `mi-layout` y no llega el `default`
    (`timeout esperando un mensaje del servidor`); ROJO también sin borrar la
    entrada, porque el fichero seguiría llevando `mi-layout`.
  - fase 6 de `tests/warnings.rs` — ROJO con esa misma mutación: `left:
    Layout("borrado")`, `right: Gone`; cubre el aviso único y que la entrada
    desaparece del fichero y de la memoria.
  - `a_user_layout_round_trips_from_the_editor_to_the_pad` (WebSocket, la sonda del
    verificador) — ROJO observado haciendo que `exists` sólo mire el catálogo
    embebido: `left: 400`, `right: 200` al asignar un layout recién guardado.
  - `config::tests::a_remembered_layout_the_catalogue_cannot_serve_is_dropped` y
    `config::tests::an_unknown_default_layout_falls_back_and_keeps_the_file`
    (unitarios) — ROJOS observados con las mutaciones de arriba (`Layout("borrado")`
    en vez de `Gone`, y el fichero sin validar).
  - Los 197 tests de L27 siguen pasando; ninguno se debilitó ni se borró.
- **Verificación:** `cargo run -p xtask -- ci` verde con **203 tests** (23
  `mando-app`, 20 `mando-core`, 17 `mando-input`, 6 de integración de
  `mando-input`, 80 unitarios de `mando-server` —2 nuevos—, 8 de estáticos y QR, 8
  de descubrimiento, 3 de `health`, 10 de layouts, 2 de mando, 3 de rumble, 6 de
  status, 1 de avisos, 16 de WebSocket —4 nuevos—), con `cargo fmt --all --check`
  y `cargo clippy --workspace --all-targets -- -D warnings` limpios.
- **Fuera de alcance, como avisos y no como deuda olvidada:** A2 (`fsync` antes
  del `rename`) y A3 (un directorio en el sitio del fichero) siguen sin tocar. Se
  observa además que el layout que el propio navegador reclama en `device_info`
  se sigue aplicando tal cual si no hay nada recordado: es la elección que esa
  página ya renderizó y no es uno de los tres cruces que pedía esta tarea;
  validarlo sería un cuarto sitio, y queda para que lo decida la revisión.

**L29 (T10.1 bis: el cuarto cruce, el layout que reclama `device_info`, 2026-12-06):**
cierra el sitio que L28 dejó anotado como observación y con él T10. Era el que un
móvil pisa de verdad: la página manda su propia elección en `device_info.layout` y
el servidor la aplicaba tal cual cuando no había nada recordado. Un móvil con una
elección guardada que apunta a un layout que el admin borró la reclama, el
servidor la aceptaba, y `grid-engine.js` reventaba con el `404`: mando en blanco.

- **Dónde se aplica la regla:** en `handle_client_text` (`crates/mando-server/src/
  lib.rs`), que es el único sitio donde el id que reclama el cliente y el catálogo
  están a la vez. Tras aplicar el `device_info` se compara lo reclamado con lo que
  la sesión ya tenía: si cambia y `layouts::exists` no lo sirve, se **deshace el
  cambio** (`session.set_layout(before)`), se avisa una vez y no se responde nada
  al cliente. La regla es la misma de L28, sin una segunda definición de «layout
  válido».
- **Aviso exacto:** «el layout que reclama el cliente no existe: se mantiene el
  actual», con `player_id` y `layout = %id` como campos, así que el id aparece en
  la línea.
- **Qué se conserva:** lo que la sesión ya tenía —el layout recordado si lo hay, o
  el de por defecto—, y el mensaje no se contesta con un error (es un flujo de
  mensajes, no una petición): no se rompe la página. Tampoco se toca la entrada
  recordada por una reclamación mala; `remembered_layout` corre después y sigue
  mandando lo del admin, que es lo que el móvil acaba recibiendo cuando su página
  se había quedado atrás.
- **Efecto sobre el caso de L28 (layout recordado cuyo fichero ya no está):** como
  la reclamación se rechaza antes, la sesión se queda en el layout por defecto y
  ya no hay nada que empujar; el resultado observable es el mismo (la sesión acaba
  en `default`) y la entrada obsoleta se sigue borrando del fichero. El test de
  L28 se ajustó a ese observable (deja de esperar un `settings` y comprueba el
  estado de la sesión), sin debilitar ninguna aserción.
- **Tests nuevos (3 en WebSocket; `tests/warnings.rs` sigue con un único test, ahora
  con una fase 7 por socket), con el entorno observado para cada rojo:**
  - `a_device_info_claim_the_catalogue_cannot_serve_keeps_the_current_layout` —
    ROJO observado aplicando la reclamación sin preguntar al catálogo (`if false`
    en la comprobación): `left: "no-existe"`, `right: "default"` en
    `/api/clients`. Comprueba además que no llega ningún `settings` en 200 ms, que
    el socket sigue vivo (un cambio legítimo del admin llega después) y que no se
    escribe `config.toml`.
  - `a_device_info_claim_the_catalogue_can_serve_is_applied` — el camino normal: la
    página restaura su propia elección y no se le empuja nada de vuelta. ROJO
    observado con un arreglo demasiado amplio (`if current != before`, revertir
    toda reclamación que difiera): `left: "default"`, `right: "shooter"`.
  - `a_stale_claim_does_not_drop_the_remembered_layout` — reconexión con una página
    una versión por detrás: gana el layout del admin y `config.toml` queda
    byte a byte igual. ROJO observado escribiendo el fallback en la entrada
    recordada al rechazar la reclamación: la sesión acaba en `default` y el fichero
    cambia.
  - fase 7 de `tests/warnings.rs` (mismo test único de captura, ahora con un
    WebSocket real y un `button_down` detrás del `device_info` para saber que el
    frame se procesó, porque el bucle de un cliente es ordenado): ROJO con la misma
    mutación del primer test — la sesión se queda en `no-existe` y no hay ningún
    `WARN`. Comprueba un solo aviso, el texto en español con el id, y que no llega
    ningún `settings`.
  - Los 203 tests de L28 siguen pasando; ninguno se debilitó ni se borró.
- **Verificación:** `cargo run -p xtask -- ci` verde con **206 tests** (23
  `mando-app`, 20 `mando-core`, 17 `mando-input`, 6 de integración de
  `mando-input`, 80 unitarios de `mando-server`, 8 de estáticos y QR, 8 de
  descubrimiento, 3 de `health`, 10 de layouts, 2 de mando, 3 de rumble, 6 de
  status, 1 de avisos —con una fase más—, 19 de WebSocket —3 nuevos—), con
  `cargo fmt --all --check` y `cargo clippy --workspace --all-targets -- -D
  warnings` limpios.

**L30 (T11: instalador único, AppImage, binario estático y release, 2026-12-06):**
T11 queda entregado contra S3 (instalador que lo hace todo con comprobaciones),
S5 (dos artefactos), S6 (integridad) y S7 (el mismo `install.sh` en cualquier
distro). El binario estático musl es la premisa de las tres: sin él, un solo
script no podría servir a Ubuntu, Debian, Arch y Fedora. **Nada de esto se ha
publicado ni etiquetado.**

- **`mando doctor --probe-pad` (la puerta de ADR 0004, que no existía).**
  `crates/mando-input/src/probe.rs` crea un mando con la fábrica real, toma la
  lista de dispositivos Xbox publicados en `/sys/class/input` *antes*, espera uno
  nuevo con la identidad exacta (`Microsoft X-Box 360 pad`, `045e:028e:0114` bus
  `03`), escribe el botón A (pulsar y soltar) y el eje X a tope, suelta el mando
  y espera a que el dispositivo desaparezca. Falla con `ProbeError::Create`
  (no hay `/dev/uinput`), `Missing` (no llega al kernel), `Write` (el kernel
  rechaza un evento) o `Survived` (el dispositivo no se destruye). La creación se
  reintenta hasta agotar el plazo: justo después de `udevadm trigger` la ACL puede
  llegar milisegundos tarde y una apertura fallida no debe convertir una
  instalación correcta en rechazada. El listón before/after evita que un mando
  Xbox físico ya conectado haga pasar la prueba.
  `doctor` solo ejecuta la sonda con `--probe-pad` (no se combina con
  `--fix-udev` ni con `--dry-run`: sale con error en español) y no escribe nada
  en disco. `cargo build -p mando-app && ./target/debug/mando doctor
  --probe-pad` en esta máquina, ejecutado:

  ```
  [OK  ] mando de prueba creado: Microsoft X-Box 360 pad (045e:028e:0114 bus 03) en /sys/devices/virtual/input/input500
  [OK  ] el kernel aceptó el botón A y el eje X del mando de prueba
  [OK  ] mando de prueba destruido: /sys/devices/virtual/input/input500 ya no existe

  El mando virtual funciona en este equipo.
  ```

  y salida 0. El fallo real se observó en un namespace (`unshare -rm` con un
  `tmpfs` sobre `/dev`, sin `/dev/uinput`): salida 1 y
  `Error: no se pudo crear el mando de prueba: el backend de entrada no está
  disponible: no se pudo crear el mando virtual en /dev/uinput: No such file or
  directory (os error 2)`.
- **`install.sh`, el artefacto que se descarga.** Pasos que imprime y ejecuta,
  en orden: comprobar Linux x86_64; descargar `mando-x86_64` y `SHA256SUMS` del
  release; verificar el SHA-256; instalar el binario; instalar la regla udev;
  instalar `modules-load.d`; `modprobe uinput`; `udevadm control --reload-rules`
  y `udevadm trigger --name-match=uinput`; escribir la unidad `systemd --user`;
  escribir la entrada XDG de autostart; `systemctl --user daemon-reload`; y
  terminar ejecutando `mando doctor --probe-pad`, que bloquea la instalación si
  no pasa (el diagnóstico en español del binario queda arriba).
- **Rutas.** Instalación normal: `/usr/local/bin/mando`,
  `/etc/udev/rules.d/60-mando-uinput.rules`,
  `/etc/modules-load.d/mando-uinput.conf`,
  `~/.config/systemd/user/mando.service` y
  `~/.config/autostart/mando.desktop`. `--prefix DIR` es escalonada: las cinco
  rutas bajo `DIR` (`DIR/bin`, `DIR/etc/udev/rules.d`,
  `DIR/etc/modules-load.d`, `DIR/etc/systemd/user`, `DIR/etc/xdg/autostart`), sin
  `modprobe`, `udevadm` ni `systemctl`, y sin privilegios; la prueba funcional sí
  se ejecuta, sobre el binario instalado en el prefijo. `~/.config/mando` no se
  lee, ni se escribe, ni se borra nunca.
- **Elevación.** Solo los cinco comandos de root, acumulados y ejecutados en un
  único `pkexec sh -c` (preferido) o `sudo sh -c`; si ya se es root, se ejecutan
  directamente. La unidad, el autostart y la prueba funcional no escalan. Si no
  hay `pkexec` ni `sudo`, el instalador se para antes de escribir nada.
- **Integridad.** La suma se busca por el nombre del activo (`mando-x86_64`) en
  `SHA256SUMS` con `awk`, se calcula con `sha256sum` (o `shasum -a 256`) y una
  discrepancia cancela la instalación con las dos sumas en el mensaje. El
  `--binary` local exige `--sums`: no hay forma de saltarse la verificación.
- **Idempotencia.** `install` sobrescribe el binario y los ficheros de sistema;
  las rutas de usuario se escriben solo si el contenido cambia (si no,
  «sin cambios») y con `mv` sobre un temporal. Dos ejecuciones idénticas dejan el
  mismo árbol byte a byte.
- **Tests nuevos (17; cada uno declara en su comentario el entorno que lo pone
  rojo). Seis unitarios de `probe.rs`, dos de `doctor`, uno de punta a punta
  contra el binario, seis del instalador y dos del AppImage:**
  - `mando-input` (6 unitarios de `probe.rs`): fábrica que no crea (`Create`),
    `NullFactory` que nunca publica identidad (`Missing`), fixture que sobrevive
    al `drop` (`Survived`), fixture que aparece-responde-desaparece (`Ok`, 3 pasos
    y directorio borrado), dispositivo preexistente que no se confunde con la
    sonda, y fábrica que falla dos veces y a la tercera crea (ACL tardía, 3
    intentos). Rojos observados por mutación: quitando `wait_until_gone` de
    `probe_with`, el del superviviente falla con `Report { device:
    …/event9/device, … }`; quitando `create_with_retry`, el de la ACL tardía
    falla con `Create` en el primer intento (`0 passed; 1 failed` en cada
    filtro).
  - `mando-app` (2 unitarios de `doctor`): `--probe-pad` no se combina con los
    otros modos, y una fábrica sin dispositivo propaga el diagnóstico del backend
    (`/dev/uinput` en el mensaje, salida distinta de cero). El segundo usa el
    directorio y el plazo inyectados, así que no necesita dispositivo.
  - `mando-app/tests/probe_pad.rs` (1, punta a punta real): ejecuta
    `CARGO_BIN_EXE_mando doctor --probe-pad` y exige salida 0 y las tres frases.
    Rojo en una máquina sin `/dev/uinput` escribible, con la instrucción de
    `modprobe uinput` y la regla del ADR 0004, nunca un skip.
  - `mando-app/tests/installer.rs` (6): `--dry-run` imprime los once pasos del
    plan (URLs incluidas), nombra `pkexec` y no ejecuta nada (log del ejecutor fake
    vacío, `home`/`config`/`tmp` vacíos); un binario manipulado se rechaza antes
    de instalar; `--prefix` deja binario, regla, módulo, unidad y autostart
    exactos (la regla y el módulo byte a byte iguales a `packaging/`) y solo
    ejecuta la sonda; una sonda que falla hace fallar la instalación y conserva
    el diagnóstico; dos ejecuciones idénticas dan el mismo árbol y conservan
    `~/.config/mando/config.toml`; `uname -m = aarch64` se rechaza antes de nada.
    Rojos observados por mutación (una por mutación, restaurada después):
    quitando la comparación de sumas, falla el de la suma manipulada; quitando
    la guarda `DRY_RUN` de `apply_root`, el ejecutor fake registra el `pkexec` y
    falla el de simulación; ignorando el código de salida de la sonda, falla el
    de la sonda rota.
  - `mando-app/tests/appimage.rs` (2): un binario dinámico se rechaza
    (`not statically linked`) y el AppDir contiene `AppRun` ejecutable (con
    `doctor --fix-udev` y `exec "$BINARY" serve`), `usr/bin/mando` byte a byte,
    `.desktop` con `Exec=mando serve`, `Icon=mando` y `X-AppImage-Version`, y el
    icono. `appimagetool` se sustituye por un fake que copia el AppDir, así que
    no hace falta FUSE. Rojo observado anulando la comprobación estática
    (`ALLOW_DYNAMIC -eq 2`): falla el del binario dinámico.
- **Ningún test escala ni toca el sistema.** Los instaladores de prueba usan un
  `PATH` con `pkexec`, `sudo`, `udevadm`, `modprobe`, `systemctl`, `curl` y
  `wget` falsos que solo escriben su línea en un log; el ejecutor se inyecta por
  ese `PATH`. Los directorios temporales se crean bajo `TMPDIR` y un `Drop` los
  borra aunque falle una aserción. `~/.config/mando` de ejemplo es un centinela
  dentro del scratch.
- **AppImage.** `scripts/build-appimage.sh` monta el AppDir (`AppRun`, `usr/bin/mando`,
  `mando.desktop`, `mando.png` de 256×256 y `.DirIcon`) y llama a `appimagetool
  --no-appstream`. `scripts/appimage/AppRun` comprueba `/dev/uinput` en cada
  arranque; con terminal ofrece `mando doctor --fix-udev`, sin terminal avisa y
  arranca el servidor (`exec "$BINARY" serve "$@"`). Toolchain: binario musl
  estático, `appimagetool` (en CI se extrae del AppImage porque el runner no
  tiene FUSE), `rsvg-convert` o ImageMagick, y coreutils. **Se ejecutó el montaje
  del AppDir con un `appimagetool` fake y `--allow-dynamic` (el binario de esta
  máquina no es estático); el AppImage real no se puede construir aquí.**
- **Workflow nuevo `.github/workflows/release-rust.yml`** (el `release.yml` de
  Bun no se toca): en un tag `v*` instala stable + target musl + `musl-tools` y
  `librsvg2-bin`, prepara `/dev/uinput` para el runner (no tiene asiento logind;
  regla 99 de CI solo para los tests), `bash -n` de los scripts, `cargo run -p
  xtask -- ci`, build `--release --locked --target x86_64-unknown-linux-musl`
  con `musl-gcc`, comprueba `statically linked` con `file`, construye el
  AppImage, genera `mando-installer.sh` sustituyendo `@MANDO_VERSION@` y falla si
  queda el marcador, escribe `SHA256SUMS` de los tres ejecutables, attesta
  procedencia (`attest-build-provenance@v2`) y publica los cuatro activos.
  **Solo se validó leyéndolo y parseándolo con `yaml.safe_load`; no se ejecutó.**
- **`mando uninstall` queda fuera de T11** y anotado en el ADR: deshacer toca
  configuración de usuario y `--purge`, que merecen su propia tarea.
- **Ejecutado frente a solo leído.** Ejecutado aquí: `cargo run -p xtask -- ci`,
  la sonda real y su fallo en namespace, los tests de instalador/AppImage con
  ejecutores falsos, `bash -n` de `install.sh`, `scripts/build-appimage.sh` y
  `scripts/appimage/AppRun`. Solo leído: el build musl estático, el AppImage con
  `appimagetool` real y el workflow de GitHub. `shellcheck` no está instalado en
  esta máquina (`command -v shellcheck` sin resultado), así que no hay resultado
  que reportar; los scripts sí pasan `bash -n`.
- **Verificación:** `cargo run -p xtask -- ci` verde con **223 tests** (25
  `mando-app` —23 previos + 2 de `doctor`—, 2 de AppImage, 6 de instalador, 1 de
  sonda real, 20 `mando-core`, 23 `mando-input` —17 previos + 6 de `probe`—, 6
  de integración de `mando-input`, 80 unitarios de `mando-server`, 8 de estáticos
  y QR, 8 de descubrimiento, 3 de `health`, 10 de layouts, 2 de mando, 3 de
  rumble, 6 de status, 1 de avisos, 19 de WebSocket), con `cargo fmt --all
  --check` y `cargo clippy --workspace --all-targets -- -D warnings` limpios. Los
  206 tests de L29 siguen pasando; ninguno se debilitó ni se borró.

**L31 (T11.1: los dos bloqueantes y los cinco avisos de la verificación de
729313e, 2026-12-06):** cerrados los dos bloqueantes (el AppImage no podía
ejecutar el comando que él mismo recomienda; ejecutarlo como root instalaba los
ficheros de usuario en el home de root) y los avisos 3, 4, 5, 7, 8, 9 y 10. Cada
test nuevo declara en su comentario el entorno que lo pone rojo, y ese rojo se
observó por mutación, no se supuso.

- **Bloqueante 1 — AppRun reenvía subcomandos.** `scripts/appimage/AppRun`
  terminaba en `exec "$BINARY" serve "$@"`, así que `./mando.AppImage doctor
  --fix-udev` se convertía en `mando serve doctor --fix-udev` y clap salía con 2;
  y ese es justo el comando que AppRun aconseja cuando no hay terminal (el doble
  clic normal). Ahora el último bloque es un `case` sobre `${1:-}`: `serve` y
  `doctor` se pasan tal cual (`exec "$BINARY" "$@"`) y cualquier otra cosa
  conserva la inserción (`exec "$BINARY" serve "$@"`), así que
  `mando.AppImage --port 7400` sigue funcionando. DOS tests nuevos ejecutan el
  AppRun real de `scripts/appimage/AppRun` con un binario grabador:
  `the_runner_forwards_a_subcommand_verbatim` exige que el registro sea
  exactamente `doctor --fix-udev`, y
  `the_runner_still_inserts_serve_for_server_options` exige `serve --port 7400`
  tanto para `--port 7400` como para `serve --port 7400`. ROJO observado
  revirtiendo AppRun al `exec … serve "$@"` anterior: falla el primer test
  (`0 passed; 1 failed` en su filtro).
- **Bloqueante 2 — nunca se ejecuta como root.** Con uid 0 el script no ponía
  prefijo de escalada y resolvía la unidad y el autostart bajo `$HOME` (`/root`
  con `sudo`): el usuario del escritorio no recibía autostart, el resumen decía
  que sí y la prueba funcional comprobaba el usuario equivocado. Ahora
  `refuse_root` corre justo después de `parse_args`, antes de descargar o
  escribir nada, y sale con 1 con este mensaje exacto:

  ```
  mando-installer: error: no ejecutes el instalador como root: la unidad de usuario y el autostart se escribirían en el home de root y la prueba funcional comprobaría el usuario equivocado; ejecútalo con tu usuario normal y te pedirá la contraseña solo cuando haga falta
  ```

  Se quitó la rama de root de `check_prerequisites` (ya no hay `id -u` = 0 que
  valga), el consejo «o ejecuta este instalador como root» del error sin
  `pkexec`/`sudo` y la rama «Ejecutando como root» de `apply_root`, que quedaba
  inalcanzable; `apply_root` ahora exige un envoltorio y muere si no lo hay.
  Test `the_installer_refuses_to_run_as_root`: `id` falso que imprime `0` y todos
  los comandos de root stubbeados; exige salida distinta de cero, el mensaje, el
  home vacío y el log del ejecutor sin crear. ROJO observado quitando la llamada
  a `refuse_root` de `main`: el script sigue y el test falla (`0 passed; 1
  failed`).
- **Aviso 3 — el resumen describe solo lo instalado.** El resumen afirmaba
  siempre «El servidor arranca al entrar en el escritorio, sin root», también en
  `--prefix`, donde no se registra autostart. Ahora la rama escalonada dice «no
  se ha registrado ninguna entrada de autostart, así que el servidor no arrancará
  solo» y la normal mantiene la frase de login. El test de `--prefix` exige la
  frase nueva y prohíbe la antigua. ROJO observado devolviendo la frase de login
  a la rama escalonada: falla `a_prefix_install_writes_the_expected_tree_and_
  runs_the_gate`.
- **Aviso 4 — el autostart se instala el último.** `install_user_files` se parte
  en `install_unit` e `install_autostart`; `main` ejecuta ahora `install_unit`,
  `reload_user_services`, `run_probe` y solo entonces `install_autostart`. Un
  gate fallido ya no deja la máquina armada para arrancar un servidor sin
  mandos. El mensaje de fallo de `run_probe` se corrigió para decirlo («… y no se
  ha registrado el autostart»), y el aviso de `reload_user_services` ya no
  atribuye el arranque a una entrada que todavía no existe. Tests: el de la sonda
  rota exige que `etc/xdg/autostart/mando.desktop` no exista y que el mensaje
  nombre el autostart. ROJO observado adelantando `install_autostart` antes de
  `run_probe`: falla `a_failing_probe_fails_the_installation_and_keeps_the_
  diagnosis`.
- **Aviso 5 — repositorio de descarga.** `RELEASE_BASE` ya no es una constante
  escondida: `UPSTREAM_REPOSITORY="verdulife/mando"` es el valor por defecto y
  `MANDO_RELEASE_REPOSITORY` (forma `propietario/repositorio`, validada con una
  expresión regular) permite apuntar a un fork o a un renombrado;
  `check_release_repository` rechaza cualquier otra forma antes de construir la
  URL. En CI, `the_installer_points_at_the_repository_that_publishes_it` compara
  la constante con `GITHUB_REPOSITORY` y se salta cuando la variable no existe
  (uso local). Tests de comportamiento:
  `the_release_repository_can_be_overridden_and_malformed_values_are_refused`
  comprueba que la URL del override llega al plan, que el valor por defecto es
  `verdulife/mando` y que `acme/mando/extra` se rechaza con
  «propietario/repositorio». ROJO observado fijando
  `RELEASE_REPOSITORY="$UPSTREAM_REPOSITORY"`: falla ese test; y ejecutando el
  test de CI con `GITHUB_REPOSITORY=acme/renamed` falla con el nombre del
  repositorio esperado (con `verdulife/mando` pasa).
- **Aviso 7 — descargas acotadas.** `curl` lleva `--connect-timeout 15`,
  `--max-time 300`, `--retry 3` y `--retry-delay 2`; `wget` lleva
  `--timeout=30`, `--tries=3` y `--waitretry=2`. Una conexión colgada ya no deja
  el instalador esperando para siempre. Test
  `the_downloads_are_bounded_in_time`: el `curl` falso registra su invocación y
  el test exige `--max-time 300` y `--retry 3`; para el respaldo `wget` se
  construye un `PATH` mínimo con enlaces a `uname`, `id`, `mktemp`, `rm` y `sh`
  (sin `curl`) y se exige `--timeout=30` y `--tries=3` en el registro. ROJO
  observado quitando ambos grupos de banderas: falla el test.
- **Aviso 8 — ayuda del receta AppImage.** `usage()` usaba
  `sed -n '2,44p'`, que se pasaba del encabezado y escupía cuerpo de script como
  documentación. Ahora `awk` imprime solo el bloque de comentarios inicial y
  para en la primera línea que no es comentario. Test
  `the_help_prints_only_the_comment_header`: exige «Usage:» y la última frase del
  encabezado y prohíbe `set -euo pipefail` y `ALLOW_DYNAMIC=` en la salida. ROJO
  observado restaurando el rango `sed`: falla el test.
- **Aviso 9 — el ADR nombraba `/dev/input/by-id`.** La prueba funcional mira
  `/sys/class/input`, no `/dev/input/by-id`. Corregido el punto 6 de la decisión:
  espera la identidad de Xbox 360 en `/sys/class/input`, escribe un botón y un
  eje, lo destruye y comprueba que el dispositivo ya no está; si falla, no se
  registra el autostart. No hay test para texto de ADR; se comprobó con `grep`
  que no queda ninguna aparición de `by-id`.
- **Aviso 10 — invocación coherente.** Los activos del release se descargan sin
  permiso de ejecución, así que la ayuda ya no muestra `./mando-installer.sh`:
  dice `Uso: bash mando-installer.sh`, explica que el archivo no lleva permiso de
  ejecución y todos los ejemplos usan `bash`. Test
  `the_usage_matches_how_the_release_asset_is_invoked`: exige `Uso: bash
  mando-installer.sh`, prohíbe `./mando-installer.sh` y exige la frase del
  permiso. ROJO observado volviendo a `./`: falla el test.
- **Lista de pasos resultante:** comprobar plataforma (tras rechazar root y
  validar el repositorio), descargar binario y sumas, verificar SHA-256, instalar
  binario, regla udev y modules-load.d, cargar uinput y recargar udev, aplicar
  los pasos con privilegios en una sola solicitud, instalar la unidad
  `systemd --user`, recargar el gestor de usuario, ejecutar `mando doctor
  --probe-pad` y, solo si pasa, instalar la entrada de autostart, y resumir.
- **Tests nuevos (8; 11 en `tests/installer.rs` y 5 en `tests/appimage.rs`):**
  los ocho son los nombrados arriba. Los 223 tests de L30 siguen pasando; ninguno
  se debilitó ni se borró, y los dos tests de estilo (raíz y uso) afirman el
  comportamiento observable por la salida, no detalles internos.
- **Verificación:** `cargo run -p xtask -- ci` verde con **231 tests** (25
  `mando-app`, 5 de AppImage —3 nuevos—, 11 de instalador —5 nuevos—, 1 de sonda
  real, 20 `mando-core`, 23 `mando-input`, 6 de integración de `mando-input`, 80
  unitarios de `mando-server`, 8 de estáticos y QR, 8 de descubrimiento, 3 de
  `health`, 10 de layouts, 2 de mando, 3 de rumble, 6 de status, 1 de avisos, 19
  de WebSocket), con `cargo fmt --all --check` y `cargo clippy --workspace
  --all-targets -- -D warnings` limpios, y `bash -n` de los tres scripts. El
  build musl estático, el AppImage con `appimagetool` real y el workflow siguen
  sin poder ejecutarse aquí; no se han tocado.

**L32 (T12: la documentación describe lo que existe, 2026-12-06):** `AGENTS.md`,
`ARCHITECTURE.md` y `README.md` reescritos. Solo documentación: no se ha tocado
ningún archivo de código, ni `install.sh`, ni los workflows, ni `web/`.

- **`AGENTS.md` (en inglés)**, secciones: qué es el proyecto · las dos
  implementaciones en una tabla y cuál es la activa · estado de release dicho sin
  adornos (Bun publicado, Rust nunca publicado) · comandos que existen (Rust y
  Bun) · estructura del repositorio · convenciones en vigor · restricciones
  reales · cómo verificar un cambio · dónde está escrito el diseño.
- **`ARCHITECTURE.md` (en inglés)**, secciones: workspace y qué posee cada crate ·
  superficie HTTP con las rutas reales · superficie WebSocket con las formas
  exactas · sesiones e identificadores de mando · identidad de `uinput` y por qué
  importa · force-feedback del kernel al móvil · descubrimiento por Avahi sobre
  D-Bus · `config.toml` · catálogo de layouts · estáticos embebidos · CLI y
  diagnóstico · empaquetado · flujo de datos · la implementación Bun como legacy ·
  fricción conocida.
- **`README.md` (en español, voz de usuario)**: qué se puede descargar hoy ·
  capturas · características de Windows · cómo usar · Linux (qué hay y qué falta,
  qué hará el instalador, requisitos) · desarrollo Rust · desarrollo Bun congelado ·
  releases · notas.

**Hallazgos: documentación anterior contra el código.**

1. Las dos guías viejas describían **solo** la app Bun. La instalación activa
   (`crates/`, `web/`, `xtask/`, `install.sh`, `packaging/`, `docs/adr/`,
   `odd/`) no aparecía en ninguna, ni en el árbol de archivos ni en los comandos.
2. `GET /health` estaba documentado como el cuerpo rico (IP local, mDNS, ViGEm,
   mandos activos) y `GET /api/status` como «igual que `/health`». En el código
   `/health` devuelve solo `status`/`version`/`port`/`protocol`, y el cuerpo rico
   vive en `/api/status`.
3. Las formas del WebSocket estaban incompletas: `hello` no llevaba `layout`, la
   lista de mensajes del servidor no incluía `rumble`, y `device_info` no admitía
   el `layout` opcional. Las cuatro formas reales están ahora copiadas del código.
4. Los códigos de botón documentados eran `A`/`B`/`X`/`Y`; lo que envía el
   frontend es `BA`/`BB`/`BX`/`BY` (según `layouts/diccionario.js`). El servidor
   acepta los dos juegos, pero la guía nombraba el alias, no el código real.
5. «No hay base de datos ni persistencia: todo es estado en memoria» y «los
   layouts de usuario se guardan en `%APPDATA%/Mando/layouts/`»: falso para el
   árbol activo. La variante Rust persiste `~/.config/mando/config.toml` (layout
   por defecto y un mapa de huellas por dispositivo) y los layouts en
   `$XDG_DATA_HOME/mando/layouts`.
6. El descubrimiento se documentaba solo como `bonjour-service` con vuelta atrás a
   la IP. La variante Rust publica `mando.local` pidiéndoselo a Avahi por D-Bus y
   no abre nunca el 5353.
7. El CSS se documentaba como `bun run build:css` con PostCSS y `@source` de ruta
   absoluta. En el árbol activo es `web/build-css.sh`, `@source` relativo, motor en
   `.css-engine/` y `web/styles.css` versionado.
8. El puerto solo se documentaba con `PORT` (Bun). La CLI Rust usa `--port`/`-p` y
   `MANDO_PORT`.
9. «Lanzar un release: GitHub Actions compila y publica el Release» ocultaba que
   ahora cada etiqueta dispara **dos** flujos, uno por implementación, y que el de
   Rust nunca se ha ejecutado.
10. El árbol de archivos de `AGENTS.md` listaba `src/public/styles.css`, que está
    generado y en `.gitignore` (no existe en un checkout limpio), y omitía
    `layout-builder.js`, `proto-mono.css`, `proto-mono.woff2`,
    `test-multi-vigem.ts` y `test-tw.html`.
11. El `README.md` decía que en la primera ejecución Mando «descargará e instalará»
    ViGEmBus; `AGENTS.md` y el propio código lo describen como **embebido** en el
    ejecutable. Contradicción previa entre los dos documentos, sin tocar el código.
12. `docs/adr/0004`, decisión 5, sigue prometiendo `mando uninstall`; la CLI solo
    tiene `serve` y `doctor` (las notas de T11 del mismo ADR sí lo dejan fuera de
    alcance). Sin corregir: el ADR queda fuera de esta tarea.
13. `docs/adr/0004`, decisión 2, dice que el instalador «termina ejecutando
    `mando doctor`»; el código ejecuta `mando doctor --probe-pad`, que es solo la
    prueba funcional. Las cinco comprobaciones del entorno las imprime `doctor` sin
    banderas y el instalador no las corre. Sin corregir (mismo motivo), pero el
    `README.md` ya describe lo que hace el script y no lo que decía el ADR.
14. La lista «Estado actual: implementado y probado» certificaba el proyecto como
    terminado mientras la línea activa no ha publicado nada. Ningún documento
    decía «esto no está publicado»; ahora lo dicen los tres.

**Idioma:** `AGENTS.md` y `ARCHITECTURE.md` pasan a inglés (artefacto de
repositorio); el `README.md` sigue en español (artefacto de usuario). Este log y
los ADR siguen en español: se documenta en `AGENTS.md` que cada archivo mantiene
su idioma en vez de convertirlo.

**Verificado aquí, y solo esto:** `cargo run -p xtask -- ci` verde con **231
tests** (25 `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 20
`mando-core`, 23 `mando-input`, 6 de integración de `mando-input`, 80 unitarios de
`mando-server`, 8 de estáticos y QR, 8 de descubrimiento, 3 de `health`, 10 de
layouts, 2 de mando, 3 de rumble, 6 de status, 1 de avisos, 19 de WebSocket), con
`fmt` y `clippy --workspace --all-targets -D warnings` limpios; `cargo run -p
mando-app -- doctor` con las cinco comprobaciones en `OK` en esta máquina; y
`bash install.sh --dry-run --version v0.1.0`, que imprime los once pasos sin tocar
nada. **Sin verificar, y así se dice en los tres documentos:** el build musl
estático, `scripts/build-appimage.sh` con `appimagetool` real, el workflow
`release-rust.yml` y cualquier instalación en una máquina limpia.

**L33 (AGENTS.md regenerado, y el acoplamiento del CSS documentado como esperado, 2026-12-06):**
`AGENTS.md` se regeneró con el mismo contenido y la misma estructura que la
entrega de L32, después de que el padre lo perdiera: para quitar una línea de
prueba ejecutó `git checkout AGENTS.md`, que restauró el archivo desde `HEAD` y se
llevó por delante la reescritura entera. `ARCHITECTURE.md`, `README.md` y este log
no se tocaron en ese accidente y siguen con los cambios de L32. En esta pasada
solo se reescribió `AGENTS.md` y se añadió esta nota.

- **El acoplamiento con la hoja es comportamiento esperado, no un defecto.** La
detección automática de fuentes de Tailwind se queda a propósito: restringirla
con `source(none)` más una lista explícita de archivos se llevó por delante
quince utilidades que el frontend sí genera (`outline`, `blur`, `grow`,
`contents`, `inline`, `invisible`, `static`, `filter` y otras), porque
`web/layout-builder.js` construye elementos y estilos en línea mediante cadenas,
así que esas clases nunca aparecen literales en un archivo escaneado. Queda
escrito en `AGENTS.md` (restricciones reales y pasos de verificación): una edición
de documentación puede cambiar `web/styles.css`, y regenerarla con
`web/build-css.sh` forma parte del cambio.
- **Regla operativa nueva.** No se deshace una edición temporal con
`git checkout <archivo>` en un árbol con trabajo sin confirmar: descarta **todos**
los cambios sin confirmar de ese archivo, no solo la línea que se quería quitar.
Se copia el archivo aparte antes, o se revierte la edición a mano. Está en
`AGENTS.md`, en las convenciones en vigor.
- **Estado del árbol:** `web/styles.css` sigue modificado por el experimento del
padre sobre la hoja; esta tarea no lo ha tocado (está fuera de sus superficies) y
no se ha revertido nada.
- **Verificación:** `cargo run -p xtask -- ci` verde con **231 tests**, `fmt` y
`clippy --workspace --all-targets -D warnings` limpios, después de reescribir
`AGENTS.md`. Sin cambios de código.

**L34 (T13: vista previa en vivo del panel y el D-pad que el mando virtual no tenía, 2026-12-06):**
la primera rebanada del frontend que no es paridad con la app Bun: el panel deja de
preguntar por los dispositivos y pasa a escucharlos (la dirección y el QR siguen
consultándose por HTTP, ver L36), y por el camino se cierra un defecto real que
dejaba un D-pad entero sin efecto.

- **El defecto del D-pad.** `web/components/mando-pad.js` despacha `UP`, `DOWN`,
  `LEFT` y `RIGHT` en modo `dpad`, y `mando_core::pad::button_input` no los conocía:
  la pulsación se apuntaba en la sesión y no llegaba nunca al mando, así que el
  panel la contaba y el juego no la veía. El dispositivo tampoco declaraba
  `BTN_DPAD_*`, o sea que ni siquiera se podía arreglar en el backend. Cerrado en
  los dos lados del cruce: `PadButton` gana `Up`, `Down`, `Left` y `Right` (nombres
  x360 `UP`/`DOWN`/`LEFT`/`RIGHT`) y `button_input` los mapea; `mando-input`
  declara `BTN_DPAD_UP`/`DOWN`/`LEFT`/`RIGHT` (`KEY_CODES` pasa de 12 a 16,
  `ALL_BUTTONS` de 10 a 14, y `button_code` tiene sus cuatro brazos). Los alias
  `BA`/`BB`/`BX`/`BY` y todo el mapeo anterior quedan intactos.
- **Evidencia de kernel del D-pad.** `crates/mando-input/tests/uinput.rs` crea el
  mando real, abre su nodo `event`, comprueba que `supported_keys` contiene las
  cuatro teclas `BTN_DPAD_*` y que cada dirección llega como su propia tecla y se
  libera (`every_dpad_direction_reaches_the_kernel_as_its_own_btndpad_key`).
  Entorno rojo declarado en el propio test: máquina sin `/dev/uinput` escribible
  (falla con el arreglo exacto), y —con lo demás hecho— mandar una dirección a otra
  tecla o no declarar la tecla: el kernel no reporta lo que se le pidió, así que la
  espera de `wait_for_key_state` se agota. El rojo observado al escribir el test fue
  de tipo: `error[E0599]: no variant ... named 'Up'` para las cuatro variantes.
- **Hallazgo fuera de alcance, registrado:** en modo `dpad` el componente despacha
  además eventos `axis` con los nombres `dpadVert`/`dpadHorz`, que `axis_input`
  tampoco conoce. Esta tarea mapea solo los cuatro códigos de botón que pedía la
  spec; la vía del eje sigue sin traducir y pertenece a un slice posterior (el
  frontend copiado no se toca aquí).
- **El canal del panel: `GET /ws/admin`, de solo lectura.** Tres formas exactas,
  serializadas desde `crates/mando-server/src/admin.rs`:

  ```json
  {"type":"pads","pads":[{"playerId":1,"label":"iPhone","buttons":["BA","LB"],"axes":{"leftX":0.42,"leftY":0.0,"rightX":0.0,"rightY":0.0,"leftTrigger":0.0,"rightTrigger":0.0},"soundEnabled":true,"vibrationEnabled":true,"layout":"default"}]}
  {"type":"pad","playerId":1,"label":"iPhone","buttons":["BA"],"axes":{"leftX":0.42,"leftY":0.0,"rightX":0.0,"rightY":0.0,"leftTrigger":0.0,"rightTrigger":0.0},"soundEnabled":true,"vibrationEnabled":true,"layout":"default"}
  {"type":"gone","playerId":1}
  ```

  El snapshot es el primer mensaje y solo ese lleva el envoltorio; `pad` es el
  mismo objeto sin envoltorio, no el objeto abreviado del enunciado, porque así el
  `label` puede aparecer cuando llega `device_info` y un cambio de ajustes puede
  volver al panel sin que tenga que preguntar. `label` sale de `device_info`
  (`platform`, o `iOS` si el navegador solo dijo eso) y, mientras el móvil no se
  presente, de `Mando N`.
- **De dónde sale el dato.** `Session::view()` lo construye desde lo que la sesión
  ya guarda —`buttons` y `axes`—, nunca desde el cable, y `AxesView::from_names`
  reutiliza `mando_core::axis_input`, así que el filtro de nombres desconocidos y
  el recorte al dominio son exactamente los del mando.
- **Solo lectura, de verdad.** Ningún frame del panel se aplica: `serve` los
  descarta y el socket no se cierra por uno. `a_frame_from_the_admin_socket_changes_nothing`
  manda `button_down`, `axis`, `device_info` y «not json» por el socket del panel y
  comprueba que `/api/clients` sigue con un único cliente, `buttonsCount` 0,
  `axesCount` 0 y `layout` por defecto, y que después una pulsación real del móvil
  llega a ese mismo suscriptor (o sea, el socket sigue vivo).
- **Coalescencia y camino de entrada.** Un `broadcast` de 256 eventos: publicar es
  una escritura en un anillo fijo, nunca una espera, y se hace siempre *después* de
  soltar el candado del estado, así que el móvil no paga por un panel. Cada
  suscriptor recibe todos los eventos y decide cuándo escribe: un botón, un ajuste
  o la llegada de un mando se envían en el acto; el movimiento de eje se marca
  sucio y se envía como mucho cada 34 ms (por debajo de 30 Hz, no justo en el
  límite), comparando contra lo último enviado a ese panel, así que un stick quieto
  no genera tráfico y una pulsación mantenida tampoco. Medido: **300 eventos de eje
  seguidos → 3 mensajes de panel en una ventana de 304 ms**, y uno de esos tres es
  la aparición del mando, o sea dos actualizaciones de eje para 301 eventos. Un
  suscriptor que se atrasa más que el anillo no pierde el hilo: se le resincroniza
  con las mismas tres formas (`gone` para las tarjetas que ya no existen y `pad`
  para lo que cambió), sin inventar un cuarto mensaje.
- **Los seis tests del canal, sobre sockets reales** (`crates/mando-server/tests/admin.rs`):
  el snapshot en la conexión con un mando por cada conectado y su `label`;
  la pulsación que produce un `pad` nombrando `BA` y su liberación; `gone` al
  desconectar; la ráfaga de ejes con techo calculado desde el tiempo medido
  (`seen <= 30·s + 2` y `seen·5 < 300`) y el último valor conservado; el frame del
  panel que no cambia nada; y la pulsación de 40 ms que llega con sus dos bordes.
  Entornos rojos, en el comentario de cada uno: `/ws/admin` inexistente (404 en la
  conexión, que es el rojo observado al escribir los seis: 0 de 6), un snapshot que
  no es el primer mensaje o que omite mandos, una pulsación visible solo al
  siguiente sondeo, una tarjeta que sobrevive a su mando, un panel que aplica lo
  que recibe o que se cierra al recibirlo, y un canal que funde los dos bordes de
  una pulsación corta en un solo envío (el sondeo de dos segundos que esto
  sustituye es el caso extremo de ese error).
- **Vista previa: `web/components/mando-preview.js` + `web/admin.html`.** El
  componente pide `/preview/gamepad.svg`, lo inyecta en su **shadow root** y pinta
  por id: `BA→BBottom`, `BB→BRight`, `BX→BLeft`, `BY→BTop`, `LB→L1`, `RB→R1`,
  `LT→L2`, `RT→R2`, `SE→LMeta`, `ST→RMeta`, las cuatro direcciones a
  `DUp`/`DRight`/`DDown`/`DLeft` y `L3`/`R3` a `LStickOutline`/`RStickOutline`. Los
  ids y las máscaras `url(#…)` del dibujo quedan en el ámbito de cada shadow root,
  así que dos mandos en pantalla no se pisan: cada instancia tiene sus propios
  `BTop` y `path-8-inside-1`, y por eso el SVG no hay que tocarlo. Los sticks
  trasladan `LeftStick`+`LStickDot` y `RightStick`+`RStickDot` hasta 18 unidades de
  usuario (con el signo de `leftY` invertido: el navegador lo manda positivo hacia
  arriba y el eje y del dibujo crece hacia abajo), los gatillos muestran la presión
  como relleno proporcional, y no hay ni un número, ni una fecha, ni un texto de
  encendido/apagado: solo el dibujo. El SVG va sobre una tarjeta clara dentro del
  propio shadow (`#f8fafc`), porque el dibujo tiene trazo oscuro. El archivo
  `web/preview/gamepad.svg` no se ha modificado.
- **El panel deja de preguntar por los clientes.** `setInterval(refresh, 10000)`
  sigue consultando `/api/status` —cada diez segundos, no cada dos— para las cinco
  filas del servidor y el QR (corregido en L36: esta frase se leía antes como que no
  quedaba ninguna consulta, y no era cierto), pero
  la lista de dispositivos se dibuja solo con lo que llega por `/ws/admin`: una
  tarjeta por mando, con su `label`, su vista previa y los tres controles de
  siempre (sonido, vibración y layout, que siguen escribiendo en
  `/api/clients/:id/settings`), repintadas sin reconstruir el DOM para que un stick
  a 30 Hz no destruya el control que el usuario está tocando. Una desconexión deja
  «Sin conexión con el servidor. Reintentando...» y reintenta cada 2 s.
  `/api/clients` queda como estaba, para compatibilidad y para los tests que ya lo
  usan.
- **Consecuencia aceptada:** el mensaje del canal no lleva `isIOS` (la forma la fija
  la spec), así que el panel ya no desactiva la casilla de vibración en iOS como
  hacía al leer `/api/clients`. Se registra aquí en vez de ampliar la forma por
  detrás.
- **Hoja de estilos.** `web/styles.css` está regenerado con `./web/build-css.sh`
  después de tocar clases en `web/admin.html` y de añadir el componente; el motor
  resolvió desde `.css-engine/` en 4.3.5. Digest final: `e0d5c2a5a97f6278261f5b3c6672b24f48a8ee057d6d9abccdb268bc69deb946`.
- **Comprobación diferencial del camino del móvil.** El cambio toca código
  compartido (`handle_client_text` se parte en `apply_client_message` + publicación),
  así que se comparó el mismo guion contra el árbol base y contra el nuevo, en dos
  servidores a la vez: `hello`, pulsación y liberación de `BA`, eje `leftX`, D-pad
  `UP`, `device_info`, un mensaje desconocido y un frame que no es JSON, más
  `/api/clients` y `/api/status`. Salida idéntica salvo el puerto efímero del
  cliente en `remoteAddress`, que cambia en cada conexión. Los 19 tests de
  `tests/websocket.rs` escritos antes de este slice pasan sin tocarlos.
- **Verificación.** `cargo run -p xtask -- ci` verde con **240 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 21 `mando-core`,
  23 `mando-input`, 7 de integración de `mando-input`, 80 unitarios de
  `mando-server`, 6 de admin, 9 de estáticos y QR, 8 de descubrimiento, 3 de
  `health`, 10 de layouts, 2 de mando, 3 de rumble, 6 de status, 1 de avisos, 19 de
  WebSocket), con `fmt` y `clippy --workspace --all-targets -D warnings` limpios.
  Los nueve tests nuevos sobre los 231 de L33 son: uno de mapeo puro del D-pad, el
  de kernel del D-pad, los seis de `/ws/admin` y el de estáticos que sirve la
  imagen y el componente de la vista previa.

**L35 (T13.1: el D-pad que llega como dos ejes, 2026-12-06):** cerrado el hueco que
L34 dejó declarado. L34 mapeó los códigos `UP`/`DOWN`/`LEFT`/`RIGHT` y declaró
`BTN_DPAD_*`, pero el componente que se envía no manda ninguno de esos códigos: en
modo `dpad` despacha `axis` con `dpadVert`/`dpadHorz` y un valor absoluto. El
preview enseñaba un D-pad que no se movía porque el servidor no traducía esa vía;
ahora la traduce.

- **El mapeo, en `mando_core::pad`.** `dpad_edges(name, value)` devuelve los dos
  bordes que implica una lectura absoluta, porque un solo evento puede soltar una
  dirección y pulsar la contraria:

  | lectura | bordes |
  |---|---|
  | `dpadVert: 1` | pulsa `UP`, suelta `DOWN` |
  | `dpadVert: -1` | pulsa `DOWN`, suelta `UP` |
  | `dpadVert: 0` | suelta `UP` y `DOWN` |
  | `dpadHorz: 1` | pulsa `RIGHT`, suelta `LEFT` |
  | `dpadHorz: -1` | pulsa `LEFT`, suelta `RIGHT` |
  | `dpadHorz: 0` | suelta `RIGHT` y `LEFT` |

  Decide el **signo**, no la igualdad: un móvil a tope de recorrido manda `0.9999`,
  y eso pulsa. Una lectura que no es un número finito es neutra, nunca una
  dirección. Cualquier otro nombre devuelve `None`, así que el camino de los ejes
  analógicos queda exactamente como estaba. `is_dpad_axis(name)` nombra la misma
  lista para quien solo necesita distinguir una lectura de D-pad de un movimiento
  analógico, y `DPAD_VERTICAL`/`DPAD_HORIZONTAL` guardan las dos cadenas una sola
  vez.
- **Dónde se enrutan los bordes.** `Session::set_axis` los manda por
  `press_button`, que es el mismo camino que un botón: la dirección entra en
  `buttons` (de ahí la lee el panel, y por eso el preview enciende
  `DUp`/`DDown`/`DLeft`/`DRight`) y el evento de liberación sale hacia el mando.
  Usa `as_x360_name()` para recuperar el código de layout, que para las cuatro
  direcciones es el mismo que usa el navegador. Consecuencia buscada: `release_all`
  ya sabe soltarlas al desconectar, porque están en `buttons`, y no hace falta una
  segunda lista de direcciones retenidas. Efecto secundario aceptado: una lectura
  de D-pad ya no se guarda en el mapa `axes`, así que en `/api/clients` sube
  `buttonsCount` y no `axesCount`; es lo que de verdad ocurre en el mando.
- **Una lectura de D-pad no es movimiento.** `PadEvent::for_message` clasifica el
  mensaje: `dpadVert`/`dpadHorz` son cambio discreto y se envían en el acto, no en
  la ventana de 34 ms. Si se coalescieran como un eje, una pulsación más corta que
  la ventana se fundiría en la nada — el mismo defecto que L34 cerró para los
  botones, reabierto por la puerta del eje. Entorno rojo de su test unitario:
  clasificar `dpadVert`/`dpadHorz` como `Axes`.
- **Evidencia de kernel.** `crates/mando-input/tests/uinput.rs`,
  `the_edges_a_dpad_axis_resolves_to_reach_the_kernel`: abre un mando real, aplica
  los bordes que devuelve `dpad_edges` y comprueba en el nodo `event` que `1.0`
  deja `BTN_DPAD_UP` pulsado y `BTN_DPAD_DOWN` libre, que `-1.0` pulsa abajo y
  suelta arriba en la misma lectura, que `dpadHorz: -1` pulsa izquierda sin
  derecha, y que un `0` deja las cuatro libres. Entorno rojo: máquina sin
  `/dev/uinput` escribible (falla con el arreglo exacto) y, con el dispositivo
  delante, un par de bordes equivocado — pulsar abajo sin soltar arriba deja las
  dos direcciones pulsadas a la vez y la espera de `BTN_DPAD_UP == false` se agota.
- **Evidencia sobre socket real.**
  `a_dpad_axis_from_a_phone_reaches_both_the_panel_and_the_pad` (en
  `crates/mando-server/tests/admin.rs`) conecta un móvil y un panel: el móvil manda
  `{"type":"axis","axis":"dpadVert","value":1}`, `-1` y `0`, y el panel recibe
  `buttons: ["UP"]`, luego `["DOWN"]` y luego `[]`; además, una pulsación de 10 ms
  (más corta que la ventana de coalescencia) llega con sus dos bordes. El mismo
  test comprueba el backend del servidor, que ahora es un `PadFactory` que graba:
  recibe `Up:true, Down:false, Down:true, Up:false, Up:false, Down:false,
  Up:true, Down:false, Up:false, Down:false`, en ese orden. Entorno rojo:
  `set_axis` guardando `dpadVert` como eje desconocido (el rojo observado: la espera
  de `UP` se agota a los 5 s y no llega ningún `pad`), o unos bordes que llegan al
  panel pero no al mando (la lista del grabador no coincide).
- **Los otros tests nuevos y sus entornos rojos.** En `mando_core`:
  `dpad_axes_become_the_two_edges_they_imply` (rojo sin el mapeo: las seis filas de
  la tabla), `a_dpad_reading_is_resolved_by_its_sign` (rojo si se compara contra
  `1.0`/`-1.0` exactos: `0.9999` dejaría de pulsar) y `no_other_axis_name_is_a_dpad`
  (rojo si la rama se lleva por delante `leftX` y compañía). En `mando-server`:
  `a_dpad_axis_becomes_the_direction_it_points_at` (rojo si `set_axis` no enruta por
  el camino de botón: `buttons` vacío y el mando sin recibir nada) y
  `a_direction_held_by_a_dpad_axis_is_released_on_disconnect` (rojo si los bordes no
  pasan por `buttons`: `release_all` no tiene nada que soltar y la dirección se
  queda pulsada tras la desconexión). En `admin.rs`:
  `a_dpad_reading_is_a_discrete_change_and_a_stick_is_motion` (rojo si una lectura
  de D-pad se clasifica como `Axes`).
- **Matiz de diseño:** una lectura neutra emite las dos liberaciones siempre, esté
  la dirección retenida o no. Es una escritura redundante en el kernel a cambio de
  que el estado del dispositivo no pueda quedarse desincronizado del navegador.
- **Verificación.** `cargo run -p xtask -- ci` verde con **248 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  23 `mando-input`, 8 de integración de `mando-input`, 83 unitarios de
  `mando-server`, 7 de admin, 9 de estáticos y QR, 8 de descubrimiento, 3 de
  `health`, 10 de layouts, 2 de mando, 3 de rumble, 6 de status, 1 de avisos, 19 de
  WebSocket), con `fmt` y `clippy --workspace --all-targets -D warnings` limpios.
  Los ocho tests nuevos sobre los 240 de L34 son: tres en `mando-core`, dos en
  `mando-server` (sesión), uno en `mando-server/src/admin.rs`, el de kernel del
  D-pad y el del socket del panel. `web/` no se ha tocado: el preview ya se
  iluminaba con `UP`/`DOWN`/`LEFT`/`RIGHT`, y ahora esos códigos llegan.

**L36 (T13.2: los botones de cara que no se encendían, la tarjeta que se quedaba vacía y una frase falsa en L34, 2026-12-06):**
la verificación independiente se negó a dejar enseñar el panel y tenía razón: en los
layouts que se envían, pulsar A/B/X/Y no encendía nada. Los otros dos hallazgos eran
más pequeños, pero uno era una afirmación mía que no se sostenía.

- **El bloqueante: dos familias de código para los mismos cuatro botones.** Los
  layouts que se envían usan los contenedores de pad (`AB`, `AX`, `AY`), y
  `web/components/mando-pad.js` despacha las referencias que dibuja: `A`, `B`, `X`,
  `Y`. La sesión guarda el código tal cual y `button_input` acepta las dos familias,
  así que el mando virtual funcionaba; pero `web/components/mando-preview.js` solo
  mapeaba `BA`/`BB`/`BX`/`BY`, de modo que en **todos** los layouts enviados una
  pulsación de botón de cara no encendía nada. La tabla de destinos acepta ahora las
  dos, con el mismo elemento en cada pareja según la geometría del dibujo:
  `A`/`BA`→`BBottom`, `B`/`BB`→`BRight`, `X`/`BX`→`BLeft`, `Y`/`BY`→`BTop`. Las
  entradas `B?` siguen ahí: un layout con `mando-button` manda el código de cable y
  también tiene que encender.
- **El test de regresión, en `crates/mando-server/tests/assets.rs`.** Pide el
  componente servido (`/components/mando-preview.js`), parsea su tabla
  `BUTTON_TARGETS` y exige las ocho parejas, que `UP` siga siendo `DUp`, que `R3`
  siga siendo `RStickOutline` y que la tabla tenga exactamente veinte entradas
  (dieciséis códigos de layout más las cuatro referencias del pad), para que nadie
  pueda colar dos códigos apuntando al mismo elemento por accidente. Rojo observado
  antes del arreglo: `left: None`, `right: Some("BBottom")` para la entrada `A`.
  Entorno rojo: quitar cualquiera de las cuatro referencias nuevas, o hacer que un
  `B?` y su referencia no apunten al mismo elemento.
- **El caso de socket que fija la pareja.**
  `a_face_button_sent_as_a_pad_reference_reaches_the_panel_unchanged` (en
  `crates/mando-server/tests/admin.rs`) manda `button_down`/`button_up` con `A`,
  `B`, `X` y `Y` desde el móvil y comprueba que el canal del panel informa de esos
  mismos códigos, uno por mensaje y con `buttons` vacío tras soltar, y que el
  backend grabador del servidor recibió `A:true, A:false, B:true, B:false, X:true,
  X:false, Y:true, Y:false`. Pasa hoy, como decía el hallazgo: su valor es impedir
  que alguien normalice los códigos a la familia `B?` o los descarte, que es lo que
  dejaría al panel sin poder distinguir las dos familias.
- **La tarjeta que se quedaba vacía para siempre.** Si el `fetch` del dibujo fallaba,
  la promesa se rechazaba sin nadie que la recogiera, no había reintento y
  `_building` se quedaba en `true`: la tarjeta era un rectángulo claro vacío hasta
  recargar la página. Ahora el fallo se ve y se puede recuperar: la tarjeta muestra
  «No se pudo cargar la vista previa.» (sin nada por consola que un usuario tenga
  que leer), `_building` se limpia y el estado del siguiente mensaje del canal
  vuelve a intentar la descarga, con un enfriamiento de cinco segundos: el canal
  manda estado hasta treinta veces por segundo y un `fetch` roto no puede
  convertirse en treinta peticiones por segundo. Además el caché del módulo olvida
  una promesa rechazada, porque si no el primer fallo envenenaba a todas las
  tarjetas posteriores: el reintento tiene que volver a pedir el archivo de verdad.
- **La frase falsa de L34, corregida.** El resumen de L34 («el panel deja de
  preguntar y pasa a escuchar») se leía como que no quedaba ninguna consulta, y no
  era cierto: `/api/status` se sigue consultando para las cinco filas del servidor,
  la dirección y el QR. L34 queda corregido en su primera frase y en la viñeta del
  panel, y el intervalo pasa de 2 s a **10 s**: la dirección y el QR solo cambian si
  cambia la red o el puerto, y diez segundos bastan mientras evitan repintar la
  imagen del QR (que el servidor regenera en cada consulta) cada dos. El estado de
  los mandos sigue llegando por el canal en vivo y no depende de esa consulta. El
  pie del panel dice ahora «cada 10 segundos».
- **Conocido y no arreglado, fuera de alcance.** (1) La rama analógica de los
  gatillos en `mando-preview.js` (relleno proporcional a `leftTrigger`/`rightTrigger`)
  es hoy inalcanzable: los layouts que se envían mandan `LT`/`RT` como botones, así
  que el gatillo solo se enciende y se apaga. (2) `web/admin.html` usa
  `class="card"` en tres contenedores y no hay ninguna regla `card` en
  `web/styles-input.css`; es deuda del frontend heredado y no cambia nada de lo que
  se ve.
- **Verificación.** `cargo run -p xtask -- ci` verde con **250 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  23 `mando-input`, 8 de integración de `mando-input`, 83 unitarios de
  `mando-server`, 8 de admin, 10 de estáticos y QR, 8 de descubrimiento, 3 de
  `health`, 10 de layouts, 2 de mando, 3 de rumble, 6 de status, 1 de avisos, 19 de
  WebSocket), con `fmt` y `clippy --workspace --all-targets -D warnings` limpios.
  Los dos tests nuevos sobre los 248 de L35 son el de regresión del mapeo (rojo
  antes del arreglo) y el del socket que fija la pareja de códigos.
  `web/styles.css` no cambió al regenerarlo: el digest sigue siendo
  `e0d5c2a5a97f6278261f5b3c6672b24f48a8ee057d6d9abccdb268bc69deb946`, porque los
  cambios de `admin.html` fueron texto y ninguna clase nueva.

**L37 (T13.3: los tests de kernel encontraban el mando de otro, 2026-12-06):** un
defecto de aislamiento, no del cambio anterior. Con `mando serve` en marcha y un
móvil conectado, los ocho tests de `crates/mando-input/tests/uinput.rs` fallaban en
cualquier máquina: el fichero resolvía «el mando Xbox 360» por nombre en
`/sys/class/input`, así que encontraba el dispositivo del servidor del usuario —mismo
nombre, mismo `045e:028e`, misma versión— y concluía que el suyo no se había
destruido. En esta máquina el suyo era `event28`, del servidor del usuario, mientras
el test miraba su propio `input963`. Un test que falla siempre que la aplicación está
abierta, que es casi siempre, no es un test.

- **Cómo se identifica ahora el dispositivo propio.** Cada test toma una foto de los
  directorios de identidad **antes** de crear su mando
  (`let foreign = xbox360_directories();`), abre el suyo y se queda con el que no
  estaba: `own_device(&mut pad, &foreign)` hace la diferencia de conjuntos, que es
  exactamente la regla que ya seguía `crate::probe` para el `doctor --probe-pad`
  (`published` + `wait_for_new`). El nombre se deja de usar como identidad: los
  dispositivos se comparan por su directorio canónico, y `xbox360_directories`
  sigue exigiendo el nombre y los identificadores (`id/vendor`, `id/product`) para
  publicar un candidato.
- **Si aparecen dos a la vez.** Si el usuario conecta otro móvil en esa misma
  ventana, la diferencia de conjuntos trae dos candidatos y el test no elige «el
  último que apareció»: pregunta al mando. `identify` pulsa A en su propio handle y
  espera `BTN_SOUTH` en el nodo `event` de cada candidato; el que lo reporta es el
  que está detrás de ese descriptor, y es el único sitio donde el kernel dice algo
  sobre la propiedad del dispositivo. Después suelta A, así que el mando queda como
  el test espera encontrarlo. Con un solo candidato no hay marcador: es el propio.
- **Qué afirma cada test.** Solo lo que es suyo. `dropping_the_pad_destroys_the_device`
  espera a que **su** directorio desaparezca, y en vez de contar todos los mandos de
  la máquina —que un móvil conectándose o desconectándose a mitad del test rompería—
  comprueba que el suyo ya no está. `each_pad_is_its_own_device` identifica sus dos
  mandos con la misma foto, exige que los dos directorios sean distintos, y tras
  soltar cada handle comprueba que desaparece el suyo y sigue el otro; al final,
  que no queda ninguno de los dos. El de force-feedback también identifica su
  dispositivo, y los de D-pad y rangos abren el nodo `event` del propio, no el del
  primero que aparezca. La identidad exacta se sigue afirmando donde toca
  (`NAME`, `045e:028e`, versión `0114`, `BUS_USB`), así que el test sigue probando
  lo que probaba.
- **Evidencia de que ahora pasa con un mando ajeno delante.** Se levantó una segunda
  instancia (`target/debug/mando serve --port 7403`, PID 2555388) y un cliente
  WebSocket que mantiene un mando real: `/sys/class/input/event28/device/name`
  publicaba `Microsoft X-Box 360 pad` antes de lanzar la suite. Con ese mando vivo,
  `cargo test -p mando-input --test uinput` dio **8 de 8 en verde** (0.68 s), y
  `cargo run -p xtask -- ci` completo dio **250 tests, 0 fallos** con el mando ajeno
  todavía presente. El servidor del usuario (PID 2548959, puerto 7355) estaba en
  marcha al mismo tiempo, aunque sin móvil conectado en ese momento. Después se
  pararon los dos procesos propios por PID exacto y el mando ajeno desapareció; el
  servidor del usuario no se tocó.
- **Evidencia de que sigue cazando una fuga de verdad.** Con el mando ajeno delante
  se rompió a propósito la destrucción en `Drop for UinputPad` (`std::mem::forget`
  del canal y del `JoinHandle`, así que el actor mantiene el descriptor abierto):
  `dropping_the_pad_destroys_the_device` falló con
  `/sys/devices/virtual/input/input963 still exists: the device was not destroyed`,
  o sea el nombre propio del mando del test, no el ajeno. Se deshizo la mutación
  editando a mano (nunca con `git checkout`), `git diff crates/mando-input/src/uinput.rs`
  quedó vacío, el mismo test volvió a verde con el mando ajeno todavía presente, y el
  dispositivo filtrado desapareció al terminar el proceso de test (lo cierra el
  kernel al cerrarse el descriptor). La misma comprobación se había hecho antes con
  `input931`.
- **Nada relajado.** No hay `#[ignore]`, ni `#[allow]`, ni `unsafe`, ni se quitó
  ninguna aserción: `exclusive()` sigue serializando el fichero y
  `require_uinput()` sigue fallando con el arreglo exacto cuando la máquina no puede
  crear mandos. `web/` no se ha tocado en esta rebanada (el árbol trae cambios sin
  confirmar del padre en el SVG y en el componente, y se han dejado tal cual).
- **Verificación.** `cargo run -p xtask -- ci` verde con **250 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  23 `mando-input`, 8 de integración de `mando-input`, 83 unitarios de
  `mando-server`, 8 de admin, 10 de estáticos y QR, 8 de descubrimiento, 3 de
  `health`, 10 de layouts, 2 de mando, 3 de rumble, 6 de status, 1 de avisos, 19 de
  WebSocket), con `fmt` y `clippy --workspace --all-targets -D warnings` limpios,
  medido con un mando ajeno vivo en la máquina. `web/styles.css` no se ha
  regenerado: esta rebanada no toca ninguna hoja ni ninguna clase.

**L38 (T13.4: la Y de los dos sticks iba al revés en el mando virtual, 2026-12-06):**
confirmado con el juego y con un lector de la Gamepad API. El eje vertical de los dos
sticks se movía al contrario de la mano, y no era el preview: era el cruce entre dos
convenciones que nadie traducía.

- **Las dos convenciones.** El navegador manda `leftY`/`rightY` **positivo hacia
  arriba**: `web/components/mando-joystick.js` niega el delta del puntero antes de
  despachar. El kernel, en un mando tipo Xbox 360, hace correr `ABS_Y`/`ABS_RY` desde
  el **mínimo arriba** hasta el máximo abajo, y así lo leen SDL y la Gamepad API. Un
  valor positivo que se pasaba tal cual llegaba al tope de la Y, o sea «abajo»:
  `axis_input` recortaba y no traducía nada, y el backend escribía el mismo signo.
  En horizontal las dos partes ya coincidían (positivo a la derecha), y el D-pad ni
  es un eje: se resuelve a `BTN_DPAD_*` en `mando_core::pad`.
- **Dónde vive la inversión: un solo sitio.** `mando-input/src/uinput.rs`,
  `axis_value(axis, value)`, el único punto donde el dominio del navegador se
  convierte en el del kernel. `is_vertical_stick` nombra el par (`LeftY`, `RightY`) y
  el valor se niega **antes** de escalar, para que los dos topes sigan exactos:
  `stick_value(-value)` hace que `-1.0` (abajo en el navegador) llegue a
  `STICK_MAX` y no a `STICK_MAX - 1`. El comentario de la función escribe las dos
  convenciones, para que nadie lo voltee otra vez.
- **Por qué no en `axis_input` ni en `Session::set_axis`.** Esos dos llevan el
  dominio del navegador, y de ahí leen el panel y `/api/clients`: invertirlo allí
  habría dado la vuelta también al preview, que solo niega al dibujar (su
  `-leftY` es una conversión de pantalla, no la del dispositivo). La Y se invierte
  donde el cable se encuentra con el aparato, no antes.
- **Aserción existente que cambia, y por qué no es un debilitamiento.**
  `uinput::tests::each_axis_reading_uses_the_scale_of_its_own_range` recorría
  `ALL_AXES` afirmando que una lectura a fondo llega siempre al máximo, que es
  exactamente la conducta que había que romper en las dos Y. Ahora las salta y lo
  dice en su comentario, y la dirección exacta queda fijada por el test nuevo:
  `the_vertical_sticks_are_inverted_between_browser_and_kernel` exige `LeftY` y
  `RightY` a `STICK_MIN` con `1.0` y a `STICK_MAX` con `-1.0`, centro en `0.0`,
  `LeftX`/`RightX` a `STICK_MAX` con `1.0` y a `STICK_MIN` con `-1.0`, y que medio
  recorrido (`LeftY = 0.5`) dé `STICK_MIN / 2`, o sea que solo cambie el signo y no
  la escala. Entorno rojo: quitar la negación (rojo observado antes del arreglo,
  `left: 32767`, `right: -32768`), o negar también la X (falla el bloque horizontal),
  o negar después de escalar (falla el medio recorrido).
- **No se tocaron, a propósito:** `session::tests::axes_are_tracked_and_clamped`
  (afirma que `rightY: 9.0` se recorta a `1.0`, que es el dominio del navegador
  dentro de la sesión) y los tests del panel y de `AxesView`, que siguen viendo el
  valor tal como lo mandó el móvil. La inversión es de la frontera con el kernel.
- **Evidencia de kernel.** `crates/mando-input/tests/uinput.rs` añade
  `the_kernel_reads_up_as_the_bottom_of_the_vertical_axis`, que identifica su propio
  mando por diferencia de conjuntos (L37), abre su nodo `event` y lee el estado real:
  `leftY = 1.0` deja `ABS_Y` en `STICK_MIN` (−32768), `leftX = 1.0` deja `ABS_X` en
  `STICK_MAX` (32767), `leftY = -1.0` lleva `ABS_Y` a `STICK_MAX`, y
  `rightY = 1.0` lleva `ABS_RY` a `STICK_MIN`. Entorno rojo declarado: sin la
  inversión el test se agota esperando `ABS_Y = -32768` (es el rojo observado, 5 s de
  espera) porque el tope que llegaba era el máximo; y si la regla se lleva por
  delante la X, la comprobación de `ABS_X` falla.
- **Verificación.** `cargo run -p xtask -- ci` verde con **252 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  24 `mando-input`, 9 de integración de `mando-input`, 83 unitarios de
  `mando-server`, 8 de admin, 10 de estáticos y QR, 8 de descubrimiento, 3 de
  `health`, 10 de layouts, 2 de mando, 3 de rumble, 6 de status, 1 de avisos, 19 de
  WebSocket), con `fmt` y `clippy --workspace --all-targets -D warnings` limpios.
  Los dos tests nuevos sobre los 250 de L37 son el unitario de la convención y el de
  kernel. `web/` no se ha tocado.

**L39 (T14: el panel de administración pone los dispositivos en el centro, 2026-12-06):**
la petición fue de estructura, no de aplicación nueva: «los dispositivos conectados
sean los protagonistas, con el mando mucho más grande», «el estado del servidor
tiene que mostrar solo si está en línea en la esquina superior derecha», «conectar
un dispositivo tiene que estar oculto tras un botón + modal» y «crear layout tiene
que ir junto con el dispositivo». Se conserva cada conducta que ya funcionaba: el
canal `/ws/admin`, el parcheo por dispositivo y el refresco del catálogo.

- **Estructura resultante de `/admin`.** Una cabecera con el nombre del producto a
  la izquierda y, a la derecha, solo dos cosas: la píldora de estado y un `+`. Un
  `<main>` con una rejilla de tarjetas de dispositivo — una columna en pantalla
  estrecha, dos desde `xl` — y el estado vacío debajo. El contenedor pasó de
  `max-w-5xl` a `max-w-7xl` justo para que dos tarjetas quepan con el mando grande.
  Desaparecen del flujo la tarjeta «Estado del servidor» (IP, puerto, ViGEmBus,
  mandos activos) y la tarjeta «Conectar un dispositivo». También se va el pie que
  anunciaba una consulta cada diez segundos, porque ya no existe.
- **La píldora solo sabe una cosa.** `setServerState(online)` escribe «En línea» o
  «Sin conexión» y pinta el punto con `bg-success`/`bg-danger`. El dato sale del
  canal de administración: `open` del WebSocket significa en línea, `close`
  significa sin conexión, y el reintento de dos segundos que ya existía vuelve a
  ponerla en verde. No hay ninguna otra fuente: si el servidor responde pero el
  socket no, la píldora dice la verdad de este panel. `status-server` sigue siendo
  el id del texto; `status-chip` y `status-dot` son nuevos.
- **El modal.** `<dialog id="connect-dialog">` nativo, con `showModal()`, que trae
  gratis la trampa de foco y el cierre con Escape. El contenido se pide **al abrir**:
  `refreshConnectInfo()` limpia la QR y la lista, consulta `/api/status` y pinta
  dirección recomendada y, si hay Avahi, la alternativa mDNS; si la consulta falla,
  el hueco dice «No se pudo consultar el servidor.» en vez de quedarse con el texto
  anterior. El foco se pone explícitamente en el botón de cerrar después de
  `showModal()`, para no depender de cuál sea el primer elemento enfocables. El
  fondo cierra porque un clic en el `::backdrop` llega al propio elemento `<dialog>`
  y se distingue con `event.target === dialog`; el botón × llama a `dialog.close()`.
  Con esto `/api/status` queda con un único lector y el `setInterval` de diez
  segundos desaparece.
- **Crear layout viaja con el dispositivo.** El botón `+ Crear layout` sale de la
  cabecera y entra en la fila de controles de cada tarjeta, junto al selector. El
  destino es el mismo `window.openBuilder()` de siempre. `openBuilder(existing)`
  acepta `{id, name, areas}` y copia `areas`; `/api/layouts` solo lista
  `{id, name}`, así que la tarjeta pide el cuerpo a `/api/layouts/{id}` — la misma
  ruta que carga el móvil — y se lo pasa, de modo que el layout nuevo arranca desde
  el que ese mando está usando. Si el `fetch` falla o el dispositivo no tiene
  layout, se abre vacío: el editor nunca deja de abrirse. El guardado sigue
  llamando a `window._refreshLayouts`, que repuebla el selector de **todas** las
  tarjetas.
- **Tamaño del mando.** `<mando-preview class="w-full max-w-[560px] mx-auto">`
  dentro de una tarjeta `flex-col items-center`: unos 560 px de ancho en pantalla
  ancha, centrado, con el nombre del dispositivo encima en `text-lg font-semibold`.
  Los controles (sonido, vibración, selector, crear layout) quedan en una fila
  compacta debajo del dibujo. El componente no cambia: sigue pintando trazos claros
  y no lleva tarjeta propia.
- **Ids que el JavaScript consulta, conservados:** `clients-list`, `clients-empty`,
  `qr-code`, `url-list`, `status-server`. Renombrados en los dos sitios: la lista de
  dispositivos sigue siendo `clients-list` (ahora una rejilla), el estado vacío
  invita a pulsar `+` («Ningún dispositivo conectado. Pulsa + para conectar uno.»)
  y el contador de mandos ya no se escribe en ninguna parte porque la cabecera dejó
  de mostrarlo. El snapshot repinta todos los mandos, `pad` repinta solo el suyo y
  `gone` retira la tarjeta, igual que antes.
- **CSS y caché.** `./web/build-css.sh` regenerado; `web/styles.css` es el mismo
  artefacto con las utilidades nuevas (`bg-success`, `bg-danger`, `bg-muted`,
  `xl:grid-cols-2`, `max-w-[560px]`, `w-[min(92vw,30rem)]`) y con el modal centrado
  por `.connect-dialog { margin: auto }` más `::backdrop`, que el reset del tema
  dejaba sin centrar al poner todos los márgenes a cero. `CACHE_NAME` sube a
  `mando-v7`, porque los estáticos se sirven caché primero.
- **Test nuevo.** `crates/mando-server/tests/assets.rs`,
  `admin_serves_the_device_first_panel`: exige el control `+` con su `aria-label`, el
  `<dialog id="connect-dialog">` con su botón de cerrar, la píldora con punto y
  palabra, los cuatro ids que el script consulta, la **ausencia** de `status-ip`,
  `status-port`, `status-vigem` y `status-controllers`, y la ausencia de
  `setInterval`. Entorno rojo observado: con `web/admin.html` en la versión anterior
  el test falla en la primera aserción («the header must carry the + control that
  opens the connect modal») y, si se le dejara seguir, volvería a fallar en la lista
  de campos prohibidos, que es donde vivía el estado detallado. Las dos aserciones
  que ya cubrían `/admin` (`admin_serves_the_admin_panel` y la del `styles.css`
  compilado) quedan intactas.
- **Verificación.** `cargo run -p xtask -- ci` verde con **253 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  24 `mando-input`, 9 de integración de `mando-input`, 83 unitarios de
  `mando-server`, 8 de admin, **11 de estáticos y QR** — diez más el nuevo —, 8 de
  descubrimiento, 3 de `health`, 10 de layouts, 2 de mando, 3 de rumble, 6 de status,
  1 de avisos, 19 de WebSocket), con `fmt --all --check` y `clippy --workspace
  --all-targets -- -D warnings` limpios. El único aviso de la compilación es el
  `unused field authors` del manifiesto del workspace, que ya estaba.
- **Deuda que deja este slice.** El comentario de `/api/status` en
  `crates/mando-server/src/lib.rs` sigue diciendo que el panel «shows the pad backend
  and the number of active controllers». Ya no los muestra; el cuerpo de la respuesta
  no cambia y ningún test lo afirma, pero la frase es falsa y `src/lib.rs` no estaba
  en las superficies de este cambio. Nada de la API se ha tocado: `/api/status`
  mantiene todos sus campos.

**L40 (T15: el D-pad y los cuatro botones se leen como botones, los sticks dejan
de estar huecos y los textos del panel se limpian, 2026-12-06):** la petición fue
de acabado, no de estructura nueva: «que el D-pad y los cuatro botones se lean
como botones, rellenar los interiores de los sticks y limpiar los textos». No se
tocó nada fuera de `web/` y del test de estáticos.

- **Los ocho controles eran símbolos huecos.** Cada uno de `DUp`, `DRight`,
  `DDown`, `DLeft`, `BTop`, `BRight`, `BBottom` y `BLeft` era un `<g>` con un
  `<mask id="path-N-inside-M">` (la numeración de Figma salta del 11 al 13) y un
  `<path>` cuyo trazo quedaba recortado por esa máscara. Se han ido las ocho
  máscaras con sus `id`, el atributo `mask="url(#…)"` de cada `<path>` y el
  `path-N-inside-M` que ya no referencia nadie. El `d` de los ocho no cambia: se
  comparó contra `HEAD` y los ocho valores son idénticos y en el mismo orden, así
  que esto es hacer visible lo que estaba dibujado, no redibujarlo.
- **Atributos exactos de los ocho `<path>`:** `fill="currentColor"`,
  `fill-opacity="0.10"`, `stroke="currentColor"`, `stroke-width="3"`. El
  `stroke-width` baja de 6 a 3 porque era 6 justamente para que la máscara
  dejara medio trazo visible; sin máscara, 3 es el mismo grosor que el resto del
  dibujo. Todo sigue en `currentColor` para que el componente pueda pisarlo.
- **Los sticks.** `LeftStick` y `RightStick` pasan de `fill="rgba(0,0,0,0)"` a
  `fill="currentColor" fill-opacity="0.10"`; `LStickDot` y `RStickDot`, a
  `fill="currentColor" fill-opacity="0.18"` para que un stick movido muestre algo
  dentro. Los trazos no se tocan, incluido el `stroke="rgba(255,255,255,0)"`
  invisible de los dos puntos.
- **Lo que el cambio de dibujo obligó a tocar en el componente.**
  `mando-preview.js` solo cambia dos cosas. Una es el comentario de cabecera,
  que ya no habla de máscaras: el shadow root sigue siendo lo que aísla los
  `id` de dos mandos en la misma página. La otra es el relleno al pulsar:
  `fill-opacity` **multiplica** al `fill`, no lo sustituye, así que un
  `style.fill = rgba(96,165,250,0.9)` sobre un `fill-opacity="0.10"` habría
  llegado al 9 % de azul y la pulsación se habría visto solo en el trazo.
  `_paintElement` acepta `fillOpacity`, lo pone a `1` mientras el botón está
  pulsado y lo devuelve a vacío al soltar — con vacío vuelve a mandar el
  `0.10` del dibujo —, y lo guarda en `_painted` como los otros valores. Es la
  única forma de que la pulsación siga viéndose con los atributos pedidos.
- **Textos.** La cabecera es solo `<h1 class="text-2xl">Mando</h1>`: se va el
  `<p>Panel de administración</p>` y con él el `div` que lo agrupaba. Se va el
  `<h2>Dispositivos conectados</h2>` de encima de la rejilla, porque las tarjetas
  ya dicen lo que son.
- **Estado vacío.** Un bloque centrado con `mt-24`, una frase
  (`<p id="clients-empty-text">Ningún dispositivo conectado.</p>`) y un
  `<button id="connect-empty">Conectar un dispositivo</button>` que llama al
  mismo `openConnectDialog` que el `+` de la cabecera. La frase vive en su propio
  elemento porque `updateEmptyState()` escribía el aviso con `textContent` sobre
  el contenedor, y eso habría borrado el botón en el primer repintado; ahora
  cambia el texto y el `hidden` del contenedor. El aviso inicial es la propia
  frase de vacío (antes era un «Conectando con el servidor...» que duraba hasta
  que abría el socket), y sin conexión sigue diciendo «Sin conexión con el
  servidor. Reintentando...».
- **Pie.** `<footer>` con dos cosas: `<span id="app-version">Mando</span>` y un
  enlace a `https://github.com/verdulife/mando` etiquetado «Código en GitHub»
  (`target="_blank" rel="noreferrer"`). La versión no está en el marcado:
  `loadVersion()` pide `/api/status` una vez en `boot()` y escribe
  `` `Mando v${status.version}` ``; si la petición falla, el pie se queda en
  «Mando» antes que enseñar un número que no puede sostener. No hay ningún
  intervalo: el único `setTimeout` es el reintento de dos segundos del canal de
  administración. Para que el pie caiga al fondo, el contenedor pasa a
  `min-h-full flex flex-col` y `<main>` a `flex-1`; el `body` conserva su
  `h-screen overflow-y-auto p-6`, que es su propio contenedor de scroll.
- **CSS y caché.** `./web/build-css.sh` regenerado. Utilidades nuevas en el
  artefacto: `border-t`, `inline-flex`, `min-h-full`, `mt-24`, `pt-4`; desaparece
  la utilidad de relleno de la tarjeta del estado vacío, que era su único uso. No
  se inventó ningún color:
  el botón usa `bg-accent`/`text-white` como el `+`, el pie `text-muted`,
  `border-panel-border` y `hover:text-text`, todos del tema. `CACHE_NAME` sube a
  `mando-v8`.
- **Test.** Se amplía `crates/mando-server/tests/assets.rs::admin_serves_the_device_first_panel`
  con tres bloques: el pie (`id="app-version"`, la presencia de `status.version`
  y la **ausencia** de `v0.1.0`, que es lo que impide volver a escribir el número
  a mano, y la URL del repositorio), el estado vacío (`id="connect-empty"` y la
  frase en español dentro del bloque) y el dibujo servido (los ocho `id` siguen
  ahí, y no queda ni `<mask` ni `mask="url(`). Entorno rojo observado con el
  árbol anterior: el test falla en «the empty state must offer the button that
  opens the connect dialog», que es la primera aserción nueva del bloque. La de
  la máscara se comprobó sobre el fichero de `HEAD`, sin volver a mutar el árbol:
  `git show HEAD:web/preview/gamepad.svg` trae ocho `<mask` y ocho `mask="url(`,
  y el test exige cero, así que también habría fallado; hoy quedan cero. El
  número de tests **no cambia** (253, los mismos que L39) porque es una
  ampliación, no un test nuevo.
- **Evidencia visual.** `web/preview/gamepad.svg` renderizado con
  `rsvg-convert 2.63.4` a 700 px y compuesto sobre `#0a0a0a`: antes los ocho
  controles desaparecían —su máscara recortaba el trazo hasta dejarlo en
  nada—, ahora se leen como botones con cuerpo, y los sticks se ven como un
  disco relleno con un punto más claro dentro. Comprobado por píxel: el cuerpo
  del stick compone a `(32,32,32)` sobre el panel y el punto a `(67,68,70)`.
- **Verificación.** `cargo run -p xtask -- ci` verde con **253 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  24 `mando-input`, 9 de integración de `mando-input`, 83 unitarios de
  `mando-server`, 8 de admin, 11 de estáticos y QR, 8 de descubrimiento, 3 de
  `health`, 10 de layouts, 2 de mando, 3 de rumble, 6 de status, 1 de avisos, 19 de
  WebSocket) con `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios. `gamepad-source.svg`
  no se ha tocado.

**L41 (T16: la versión junto al título y el repositorio como píldora en la
cabecera, 2026-12-06):** dos retoques de cabecera. La versión deja el pie y se
sienta al lado de `Mando`, más pequeña; el enlace al repositorio sube a la derecha
de la cabecera, **antes** del indicador de en línea, con la marca oficial del
Octocat en línea y forma de píldora. El pie se queda sin nada y desaparece.

- **Cabecera resultante.** `<h1 class="text-2xl">Mando</h1>` y
  `<span id="app-version" class="text-sm text-muted"></span>` dentro de un
  `div.flex.items-baseline.gap-2` a la izquierda — la versión comparte línea base
  con el título, que es lo que la deja «pegada» a él y no flotando—; a la derecha,
  en este orden, el enlace `#source-link`, la píldora `#status-chip` y el `+`.
- **La versión sigue viniendo del servidor.** `loadVersion()` se queda como
  estaba: un `fetchStatus()` en `boot()`, y escribe `` `v${status.version}` `` en
  `#app-version`. No hay número en el marcado (el test lo prohíbe buscando
  `v0.1.0`) y si la petición falla el `span` se queda vacío, que es la misma
  conducta prudente de antes: no enseñar una cifra que no puede sostener. Es el
  único lector de `/api/status` en la carga; el diálogo sigue siendo el otro, al
  abrirse.
- **La píldora del repositorio.** `<a id="source-link">` con `target="_blank"`,
  `rel="noreferrer"`, `aria-label="Abrir el repositorio de Mando en GitHub en una
  pestaña nueva"` —la etiqueta visible, «GitHub», es corta, así que el nombre
  accesible lo dice el `aria-label`— y una clase
  `inline-flex items-center gap-2 px-3 py-1.5 bg-panel border border-panel-border
  rounded-full text-sm text-muted hover:border-accent hover:text-text
  transition-colors`: la misma forma y los mismos tokens que la píldora de
  estado, para que las dos se lean como hermanas. La marca va inline, sin
  petición extra: `<svg viewBox="0 0 24 24" width="16" height="16"
  fill="currentColor" aria-hidden="true" focusable="false" class="shrink-0">` con
  el `path` oficial del Octocat, exactamente el que se pidió. `fill="currentColor"`
  hace que herede el `text-muted` y el `text-text` del hover, así que no se
  inventó ningún color.
- **El pie desaparece.** El `<footer>` con `#app-version` y «Código en GitHub» se
  va entero, con su `pt-4`, su `border-t` y su `justify-between`. El contenedor
  conserva `min-h-full flex flex-col gap-5` y `<main>` su `flex-1`: sin pie, el
  `flex-1` ya no empuja nada, pero tampoco deja una franja vacía, porque el `gap`
  solo separa a los dos hijos que quedan (cabecera y `main`).
- **CSS y caché.** `./web/build-css.sh` regenerado:
  `web/styles.css` = `fa0ec2024ca253ebf03d11570ecf67d3a4e798ee35bd43f11771ad912503b622`.
  Comparado contra `HEAD` por conjuntos de selectores, la hoja gana **una** clase,
  `items-baseline`, y no pierde ninguna (las del pie —`border-t`, `pt-4`,
  `flex-wrap`— siguen usándose en otros sitios). `CACHE_NAME` sube a `mando-v9`.
- **Tests.** El bloque del pie se reescribe y se separa en un test propio,
  `crates/mando-server/tests/assets.rs::admin_header_carries_the_version_and_the_source_pill`,
  porque entero no compilaba: el test original llegó a 138 líneas y `clippy`
  (`too_many_lines`, 100) lo rechaza, y no se relaja un lint. El test nuevo recorta
  la cabecera (`<header>`…`</header>`) y afirma, sobre esa rebanada:
  `id="app-version"` dentro de la cabecera, `status.version` en el script, la
  **ausencia** de `v0.1.0`, la **ausencia** de `<footer` en toda la página, y que
  la URL del repositorio aparece **antes** que `id="status-chip"`. Sobre la
  etiqueta de apertura del enlace: `rel="noreferrer"`, `target="_blank"`,
  `aria-label="Abrir el repositorio…"` y `rounded-full`. Sobre el contenido de la
  píldora: `<svg`, `viewBox="0 0 24 24"`, `fill="currentColor"`,
  `aria-hidden="true"`, `focusable="false"` y el `d="M12 .297c-6.63` del Octocat.
  El test de estructura conserva todas sus aserciones y solo cede el bloque de
  cabecera. Entorno rojo observado en dos pasos: con el árbol de `HEAD` falla en
  «the header must carry the element the running version is written into», que es
  donde el `id="app-version"` estaba en el pie; ya con la cabecera nueva, el
  propio test falló una vez en «the link keeps rel=noreferrer» por un error mío de
  rebanada —cortaba la etiqueta justo en el `href`, dejando fuera `target` y
  `rel`—, y se corrigió cortando la etiqueta de apertura completa hasta su `>`,
  no relajando la aserción.
- **Verificación.** `cargo run -p xtask -- ci` verde con **254 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  24 `mando-input`, 9 de integración de `mando-input`, 83 unitarios de
  `mando-server`, 8 de admin, **12 de estáticos y QR** —once más el nuevo—, 8 de
  descubrimiento, 3 de `health`, 10 de layouts, 2 de mando, 3 de rumble, 6 de status,
  1 de avisos, 19 de WebSocket), con `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios. El único aviso es el
  `unused field authors` del manifiesto, que ya estaba.

**L42 (T17: la rejilla de dispositivos llena la ventana y se adapta a cuántos
mandos hay, 2026-12-06):** la rejilla deja de ser dos clases fijas de Tailwind y
pasa a deber su forma al número de mandos. Sin tope de ancho en ningún sitio, y con
el scroll en la rejilla —nunca en la página— a partir del noveno mando.

- **La regla, tal como queda en `shapeGrid()`.** `--cols` = 2 con 1–4 mandos, 3 con
  5–6, 4 con 7 o más; `--rows` = 1 con 1–2, 2 con 3 o más. De ahí salen los cuatro
  casos pedidos sin ninguna rama más: un mando ocupa media anchura (2 columnas, una
  fila, una celda), 2 mandos = 2 × 1, 3–4 = 2 × 2, 5–6 = 3 × 2, 7–8 = 4 × 2, y más
  de ocho se quedan en 4 × 2 y se desplazan. `count > 8` añade la clase
  `is-scrollable` a la propia rejilla.
- **Marcado.** El contenedor de la página pierde `max-w-7xl mx-auto min-h-full` y se
  queda en `w-full h-full flex flex-col gap-5`: con `min-h-full` la altura no era
  definida y la rejilla no tenía contra qué recortar. `<main>` pasa a
  `flex flex-col gap-4 flex-1 min-h-0` y la rejilla queda como `<div
  id="clients-list">`, sin clases: su forma vive en `web/styles-input.css`, no en
  utilidades repartidas por el marcado.
- **CSS de la rejilla** (capa `components`, tokens del tema, `gap: 1rem`):
  `#clients-list { display: grid; flex: 1; min-height: 0; gap: 1rem;
  grid-template-columns: repeat(var(--cols, 2), minmax(0, 1fr));
  grid-template-rows: repeat(var(--rows, 1), minmax(0, 1fr)); overflow: hidden; }`
  más `#clients-list:empty { display: none; }` para que el estado vacío ocupe el
  sitio cuando no hay ninguna tarjeta. Los valores por defecto de `var()` son los
  del caso de un mando, así que el primer pintado ya es correcto antes de que el
  script escriba nada.
- **La tarjeta se aparta.** `flex flex-col items-center gap-2 p-3 … rounded-xl
  min-h-0`; el nombre `shrink-0`, la fila de controles `shrink-0` y el
  `<mando-preview>` `w-full flex-1 min-h-0` sin `max-w-` ni `mx-auto`. El nombre y
  los controles conservan su altura y el dibujo se queda con el resto; `min-h-0` en
  la tarjeta y en la vista previa es lo que impide que un dibujo alto empuje la
  tarjeta fuera de su celda (los ítems de rejilla se estiran por defecto, así que la
  celda es la que manda).
- **La vista previa participa.** En `web/components/mando-preview.js`, `:host` y
  `.frame` ganan `min-height: 0`, `.frame` pasa a `height: 100%` y el `svg` de
  `width: 100%; height: auto` a `width: 100%; height: 100%`: con altura definida
  (celda de rejilla) el dibujo se ajusta con el `preserveAspectRatio` por defecto
  (`xMidYMid meet`) en lugar de crecer por anchura y desbordar. Sin altura definida
  —el componente suelto— el porcentaje se resuelve como `auto` y el `width="350"`
  con el `viewBox="0 0 441 403"` del propio dibujo dan la proporción, así que sigue
  escalando por anchura como hoy.
- **Desviación deliberada, y por qué.** Con más de ocho mandos, las filas que la
  rejilla crea para el resto no tienen altura definida: una tarjeta dimensionada por
  contenido deja a su vista previa en cero, porque `flex: 1` reparte espacio libre y
  en una caja automática ese espacio es cero. Por eso `#clients-list.is-scrollable`
  fija `grid-template-rows: repeat(var(--rows, 2), minmax(20rem, 1fr))` y
  `grid-auto-rows: minmax(20rem, 1fr)`: el mismo suelo para todas las filas, así las
  tarjetas que se desplazan conservan altura y todas se ven iguales. El suelo solo
  existe en ese estado; con ocho o menos mandos la rejilla sigue siendo exactamente
  `1fr` por fila y no se desplaza.
- **Lo que se ha verificado leyendo la estructura, no en un navegador.** No hay
  navegador en este entorno, así que nada de esto es una comprobación visual. Leído
  del árbol servido: con un mando la rejilla tiene `--cols: 2` y una fila, de modo
  que la única tarjeta ocupa la primera de dos columnas iguales; con 3–4 los dos
  valores dan 2 × 2; con 5–6, 3 × 2; con 7–8, 4 × 2; con 9 o más, 4 × 2 más
  `is-scrollable`, que cambia `overflow: hidden` por `overflow-y: auto` en la
  rejilla mientras el contenedor de la página es `h-full` dentro de un `body`
  `h-screen`, así que la cabecera no se mueve. Queda **sin probar**: que la altura
  de cada celda sea agradable en un viewport corto (una fila de 2 con 600 px de alto
  deja unos 200 px por tarjeta), el aspecto exacto del dibujo dentro de celdas muy
  anchas y bajas (se ajusta por `meet`, con bandas), y el comportamiento real de la
  barra de scroll con fracciones de `1fr` y suelos. Nada de eso se afirma como
  correcto.
- **Tests.** `crates/mando-server/tests/assets.rs::admin_grid_fills_the_window_and_follows_the_pad_count`
  (nuevo, para no engordar el de estructura): la rebanada de la etiqueta del
  contenedor de página —la primera `<div>` tras `<body>`— contiene `w-full` y
  `h-full` y ningún `max-w-`; la línea de `card.className` y la de
  `preview.className` no contienen `max-w-`; el script contiene
  `setProperty('--cols'`, `setProperty('--rows'`, `classList.toggle('is-scrollable'`
  y `_pads.size`; la hoja servida contiene
  `repeat(var(--cols,2), minmax(0, 1fr))`, `repeat(var(--rows,1), minmax(0, 1fr))`,
  `grid-auto-rows:minmax(20rem,1fr)`, `overflow:hidden` y `overflow-y:auto`; y el
  componente servido contiene `min-height: 0`, `width: 100%` y `height: 100%`.
  Entorno rojo observado: con el árbol anterior el test falla en «the page container
  must not cap its width» con `max-w-7xl` en la etiqueta.
- **Un fallo de sintaxis que `ci` no ve.** El primer texto del bloque `style` del
  componente metía `preserveAspectRatio` entre acentos graves dentro de una plantilla
  de JavaScript, y eso cerraba la plantilla: el componente no habría cargado y
  `cargo test` seguía verde, porque solo compara cadenas del fichero servido. Lo
  detectó `node --check web/components/mando-preview.js`, no la suite. Queda como
  riesgo conocido de este slice: `ci` no valida el JavaScript del frontend.
- **CSS y caché.** `./web/build-css.sh` regenerado;
  `web/styles.css` = `41c575ae4841bd67951d953a011ed307711a40296585dc7cf8e8296f53c32899`.
  `CACHE_NAME` sube a `mando-v10`.
- **Verificación.** `cargo run -p xtask -- ci` verde con **255 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  24 `mando-input`, 9 de integración de `mando-input`, 83 unitarios de
  `mando-server`, 8 de admin, **13 de estáticos y QR** —doce más el nuevo—, 8 de
  descubrimiento, 3 de `health`, 10 de layouts, 2 de mando, 3 de rumble, 6 de status,
  1 de avisos, 19 de WebSocket), con `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios. Los dos ficheros
  JavaScript tocados, `node --check` limpio.

**L43 (T18: el panel de datos de la píldora de estado y el `+` que dice «Añadir»,
2026-12-06):** dos remates de cabecera. La píldora de «En línea» gana un panel que
enseña lo que la cabecera dejó de mostrar —dirección, nombre mDNS, versión y número
de mandos—, al pasar el ratón y al llegar con el teclado. El botón `+` conserva la
marca y añade la palabra visible `Añadir`, en el mismo lenguaje de píldora que sus
vecinos.

- **Marcado.** La píldora y su panel viven en un contenedor nuevo,
  `<div id="status-wrap" class="relative">`, que es lo que da al panel su punto de
  anclaje. La píldora `#status-chip` gana `tabindex="0"` —para que el panel sea
  alcanzable con el teclado— y `aria-describedby="status-details"`. El panel es
  `<div id="status-details" role="tooltip" aria-hidden="true" class="status-tooltip">`
  y **nace vacío**: no hay texto de relleno en el marcado, así que mientras la
  consulta no haya funcionado no hay nada que enseñar ni que anunciar.
- **`aria-hidden` y `aria-describedby` a la vez, a propósito.** El panel no debe
  leerse dos veces —es un duplicado visual del estado—, pero sí debe ser la
  descripción de la píldora. La especificación de *accessible name* incluye el texto
  de un nodo oculto cuando es el destino directo de `aria-labelledby` o
  `aria-describedby`, así que `aria-hidden="true"` lo saca del recorrido del lector
  y `aria-describedby` lo mete como descripción. Si se quitara cualquiera de los dos,
  se rompería una de las dos cosas.
- **CSS, en `web/styles-input.css` junto a las otras reglas de componente.**
  `.status-tooltip`: `position: absolute; top: 100%; right: 0; z-index: 20;
  margin-top: .75rem; max-width: min(18rem, calc(100vw - 3rem)); padding: .5rem .75rem;
  border: 1px solid var(--color-panel-border); border-radius: .5rem;
  background: var(--color-panel); color: var(--color-muted); font-size: .75rem;
  line-height: 1.625; box-shadow: 0 12px 32px rgb(0 0 0 / 0.45);
  pointer-events: none; opacity: 0; visibility: hidden;
  transform: translateY(-.25rem); transition: opacity 120ms ease-out,
  transform 120ms ease-out, visibility 120ms`. El anillo de foco de la píldora es
  `#status-chip:focus-visible { outline: 2px solid var(--color-accent);
  outline-offset: 2px }`. Ningún color nuevo: `var(--color-*)` son los tokens del
  tema y la sombra es negro con alfa, como el `::backdrop` del diálogo.
- **La flecha.** `.status-tooltip::before`: un cuadrado de `.6rem` rotado 45°, en
  `top: -.3rem; right: 1.15rem`, con `background: var(--color-panel)` y solo los dos
  bordes que tocan el panel (`border-left`, `border-top`). Apunta a la píldora y no
  añade ningún nodo al DOM.
- **Cómo se abre.** Solo con CSS: `#status-wrap[data-ready='true']:hover
  .status-tooltip` y `#status-wrap[data-ready='true']:focus-within .status-tooltip`
  llevan `opacity: 1; visibility: visible; transform: none`. El atributo
  `data-ready` es la puerta: sin datos el panel no se abre aunque se pase el ratón
  por encima. La transición son 120 ms de opacidad y un cuarto de rem de
  desplazamiento; `visibility` va en la misma transición para que el panel se pueda
  ocultar después del fundido. `pointer-events: none` y `position: absolute`
  garantizan que no mueve la página ni roba el puntero, y `right: 0` lo alinea con la
  píldora sin poder salirse por la derecha; `max-width: min(18rem, 100vw - 3rem)` lo
  mantiene dentro de la ventana en un móvil.
- **De dónde salen los valores.** `loadVersion()` pasa a `loadStatus()` pero es la
  misma consulta única del arranque: guarda `_status` y escribe la versión junto al
  título como antes. `renderStatusTooltip()` construye las filas con
  `Dirección` (`http://<localIp>:<port>`), `mDNS` (el valor tal cual, que ya es
  `mando.local:7355` según `discovery::Endpoint::endpoint()`) **solo si el servidor lo
  publicó** —si no, la fila no existe, no se deja un hueco—, `Versión` (`v…`) y
  `Dispositivos` (`_pads.size`). Los valores se escriben con `textContent` en nodos
  creados uno a uno, nunca como HTML.
- **Sin consulta, sin panel.** Si `_status` es `null`, `renderStatusTooltip()`
  vacía el panel y quita `data-ready`, así que no aparece aunque tenga el foco; la
  versión se queda vacía como en L41. Es la conducta pedida: antes que enseñar
  huecos, no enseñar nada.
- **El contador sigue la verdad.** `updateEmptyState()` —que ya corre con cada
  snapshot, cada actualización y cada `gone`— llama a `renderStatusTooltip()`. Para
  no reconstruir el DOM treinta veces por segundo, el panel solo se rehace si cambia
  la firma `localIp:port|mdns|version|número de mandos`.
- **El botón de añadir.** Misma píldora que el vecindario:
  `inline-flex items-center gap-1.5 pl-3 pr-4 py-1.5 rounded-full bg-accent
  text-white text-sm font-semibold hover:brightness-110 transition-all`. Dentro,
  `<span aria-hidden="true" class="text-lg leading-none">+</span>` y
  `<span>Añadir</span>`. El nombre accesible es `aria-label="Añadir un dispositivo"`:
  sigue diciendo qué añade —una `Añadir` a secas no vale— y además contiene la
  etiqueta visible, que es lo que exige WCAG 2.5.3 para quien use control por voz. El
  `+` va `aria-hidden` para que no se lea «más Añadir».
- **Tests.** `crates/mando-server/tests/assets.rs::admin_status_pill_describes_itself_with_a_tooltip`
  (nuevo): la etiqueta de la píldora lleva `aria-describedby="status-details"` y
  `tabindex="0"`; la del panel lleva `role="tooltip"` y `aria-hidden="true"`; el
  panel **nace cerrado** (lo que sigue a su etiqueta de apertura es `</div>`, que es
  la aserción de «sin texto de relleno»); el script contiene
  `renderStatusTooltip`, `_status.localIp`, `_status.mdns`, `_status.version`,
  `_pads.size` y `removeAttribute('data-ready')`; la hoja servida contiene
  `.status-tooltip{`, `.status-tooltip:before{`, `position:absolute`,
  `pointer-events:none`, `opacity:0`, `visibility:hidden`, `transition:opacity` y los
  dos selectores de revelado ya minificados; y el control de añadir contiene `>Añadir<`,
  la marca `>+<` con `aria-hidden="true"` y `aria-label="Añadir un dispositivo"`. En
  el test de estructura se **cambia** la aserción del `aria-label` —de «Conectar un
  dispositivo» a «Añadir un dispositivo», que es el nombre honesto ahora— en vez de
  borrarla. Entorno rojo observado: con `web/admin.html` en `HEAD` el test nuevo falla
  en «the pill must name the element that describes it». Además, mi primera versión
  de la aserción del `+` exigía `aria-hidden="true">+<` pegado y falló por un `class`
  en medio; se corrigió comprobando los dos hechos por separado (`>+<` y
  `aria-hidden="true"`), no relajando la comprobación.
- **CSS y caché.** `./web/build-css.sh` regenerado; el artefacto entregado es
  `web/styles.css` = `4d89363b0c14150291387ba97990f51c774c8495513f3f6a20e506e4f2993e5b`.
  Frente a `HEAD` la hoja gana las reglas de la rejilla de L42, las del panel
  (`#status-chip:focus-visible`, `.status-tooltip`, `.status-tooltip:before`), las
  utilidades nuevas de la tarjeta y del botón (`.h-full`, `.min-h-0`, `.pl-3`,
  `.pr-4`) y `.transition`, que es lo que añade este mismo párrafo al nombrar la
  palabra: Tailwind mira el árbol entero, documentación incluida, y eso está
  aceptado. Pierde las que ya no usa nadie (`grid-cols-1`, `h-10`, `w-10`, `p-4`).
  `CACHE_NAME` sube a `mando-v11`. El minificador deja `[data-ready=true]` sin
  comillas y `min(18rem, 100vw - 3rem)` sin `calc`, que es CSS válido en ambos casos;
  las aserciones usan la forma minificada a propósito.
- **Sin probar, por no haber navegador.** Nada de esto es una comprobación visual:
  el aspecto del panel, la posición real de la flecha, que no se salga por la derecha
  en una pantalla estrecha, el fundido de 120 ms, el `hover` en un dispositivo táctil
  y —lo más importante— que un lector de pantalla anuncie de verdad la descripción a
  través de un nodo con `aria-hidden`, que aquí se razona desde la especificación de
  *accessible name*, no se comprueba con NVDA ni VoiceOver. `node --check` sí pasa
  sobre el script del panel y sobre `web/sw.js`.
- **Verificación.** `cargo run -p xtask -- ci` verde con **256 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  24 `mando-input`, 9 de integración de `mando-input`, 83 unitarios de
  `mando-server`, 8 de admin, **14 de estáticos y QR** —trece más el nuevo—, 8 de
  descubrimiento, 3 de `health`, 10 de layouts, 2 de mando, 3 de rumble, 6 de status,
  1 de avisos, 19 de WebSocket), con `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios.

**L44 (T19: la palabra en Orbitron y el acento de acero en el casco y en los
botones, 2026-12-06):** el marcador de posición deja de ser azul y el nombre del
producto deja de ser texto de sistema. La rampa sale de la fotografía de referencia
del casco del Mandaloriano: acero frío, medios tonos, sin negros y sin nada cercano
al blanco.

- **La rampa, como tokens.** En `@theme` de `web/styles-input.css`, junto a los que
  ya estaban: `--color-accent-deep: #3f4a51` (la mejilla en sombra),
  `--color-accent-mid: #6d7a84` (el tono medio) y `--color-accent-light: #8f9ba4`
  (el brillo difuso de la cúpula; el especular blanco queda fuera a propósito).
  `--color-accent` deja de ser `#3b82f6` y apunta a `#6d7a84`, así que bordes, texto
  y anillo de foco siguen teniendo un color sólido con el que trabajar: el medio
  mide 4.15:1 sobre el panel `#151515` y 4.49:1 sobre el fondo de tarjeta `#0a0a0a`,
  por encima del 3:1 que pide un límite no textual.
- **El casco (`web/logo.svg`).** Un `<linearGradient id="helmet">` con
  `gradientUnits="userSpaceOnUse"` y el vector `x1=3947 y1=728 x2=10452 y2=8666`,
  que es exactamente la caja del `viewBox` (`3947 728` + `6505 × 7938`): la luz cae
  desde arriba a la izquierda y la rampa cubre el casco una sola vez en lugar de
  repetirse dentro de cada `path`. Tres paradas, ninguna extra: `0 → #8f9ba4`,
  `0.45 → #6d7a84`, `1 → #3f4a51`. Los tres `path` pasan a `fill="url(#helmet)"` y
  desaparece el `fill="#e6e9ef"` plano que heredaba la raíz. Se conservan el
  `viewBox`, `role="img"` y `aria-label="Mando"`; el fichero sigue sin `transform`,
  sin ids de editor y en una sola línea.
- **El relleno de acento, en un solo sitio.** `.accent-fill {
  background-image: linear-gradient(135deg, var(--color-accent-deep), #5d6972) }`
  en la capa de componentes. El extremo claro es `#5d6972` y **no**
  `--color-accent-light`: con la etiqueta blanca encima, la parada clara tiene que
  pasar AA en todo el relleno, y `#8f9ba4` mide 2.84:1 con blanco. El valor vive en
  la regla y no como cuarto token para que la rampa siga siendo exactamente la
  pedida; el comentario de la regla dice de dónde sale. `#connect-button` y
  `#connect-empty` cambian `bg-accent` por `accent-fill` y conservan
  `hover:brightness-110`, que oscurece o aclara el degradado entero por igual, así
  que el hover sigue funcionando.
- **Contraste medido (blanco `#ffffff` sobre el relleno).** Peor caso en la parada
  clara `#5d6972`: **5.63:1**; extremo profundo `#3f4a51`: **9.09:1**. Los dos pasan
  AA para texto normal. Para la comparación: `#6d7a84` daría 4.41:1 y `#8f9ba4`
  2.84:1, que son los números que descartaron usar el extremo claro bajo una
  etiqueta. El sombreado `brightness-110` solo puede subir el contraste del blanco
  (aclara el fondo) y bajarlo como mucho a 9.09:1/1.1², que sigue muy por encima.
- **La fuente.** `@font-face` en `web/styles-input.css`, fuera de toda capa:
  `font-family: "Orbitron"`, `src: url("/fonts/orbitron-600.woff2") format("woff2")`,
  `font-weight: 600`, `font-style: normal`, `font-display: swap` y un
  `unicode-range` limitado a latino (el del subset de Google: `U+0000-00FF`,
  `U+0131`, `U+0152-0153`, `U+02BB-02BC`, `U+02C6`, `U+02DA`, `U+02DC`, `U+0304`,
  `U+0308`, `U+0329`, `U+2000-206F`, `U+2074`, `U+20AC`, `U+2122`, `U+2191`,
  `U+2193`, `U+2212`, `U+2215`, `U+FEFF`, `U+FFFD`), de modo que un glifo suelto se
  quede en la pila del sistema en vez de arrastrar otra familia. La familia se
  declara como `--font-orbitron: "Orbitron", ui-sans-serif, system-ui,
  -apple-system, "Segoe UI", Roboto, sans-serif`, que es lo que genera la utilidad
  `font-orbitron`.
- **Dónde se aplica.** Solo en `<h1 class="text-2xl font-orbitron font-semibold">`.
  El cuerpo, las etiquetas, los botones, el panel de la píldora y el resto del panel
  siguen en `font-proto`. El test lo comprueba contando una única aparición de
  `font-orbitron` en `/admin`. Resto del panel y app del móvil, intactos: la app
  comparte hoja y hereda el acento nuevo sin tocar su marcado (hoy no pinta ningún
  relleno de acento, así que no cambia nada en ella).
- **Tests.** `crates/mando-server/tests/logo.rs::the_logo_is_painted_with_the_steel_gradient`:
  `linearGradient`, `gradientUnits="userSpaceOnUse"`, el vector del `viewBox`, las
  tres paradas con sus offsets y colores, tres `fill="url(#` y ni un `fill="#`. Las
  dos aserciones anteriores del viewBox apretado y del no-`matrix` se conservan.
  En `crates/mando-server/tests/assets.rs`:
  `the_wordmark_font_is_served_and_only_the_title_uses_it` (`/fonts/orbitron-600.woff2`
  responde 200 como `font/woff2`, más de 4 KB, empieza por `wOF2`; la hoja declara
  `@font-face`, la URL, `font-display:swap` y `unicode-range:`; el `<h1>` pide
  `font-orbitron` y `font-semibold`; `font-orbitron` aparece una sola vez; y la
  licencia `web/fonts/OFL.txt` existe, menciona «SIL Open Font License» y la nota de
  «Reserved Font Name» — se lee del árbol, no por HTTP, porque la tabla de tipos de
  `src/assets.rs` no mapea `txt` y ese fichero está fuera de este slice; el `.txt`
  viaja igualmente dentro del binario, que es lo que empotra `web/`) y
  `the_accent_fill_is_a_gradient_a_label_can_sit_on` (los cuatro tokens en la hoja
  servida, `.accent-fill` con `linear-gradient(135deg`, el extremo profundo antes
  que `#5d6972` en el degradado, sin `--color-accent-light` dentro de la regla, el
  panel usando `accent-fill` y `bg-accent` a cero apariciones). Entorno rojo
  observado en los tres: el del logo falla en «the mark must be painted with a
  gradient, not a flat colour», el del acento en «the palette must expose the steel
  ramp as tokens: --color-accent-deep:#3f4a51 is missing» y el de la fuente en «the
  served sheet must declare the face: @font-face is missing», todos ejecutados antes
  del cambio correspondiente.
- **CSS y caché.** `./web/build-css.sh` regenerado;
  `web/styles.css` = `32def110c9247ce0336a2189473d349730be163254383da21ca0bbb69fc3bd8b`.
  `CACHE_NAME` sube de `mando-v12` a `mando-v13`: la hoja, el logo y el icono cambian
  y el service worker los sirve caché primero.
- **Sin probar, por no haber navegador.** Nada visual: que Orbitron se vea bien —
  es ancha y el título `text-2xl` puede quedar apretado contra la versión en
  `text-sm` con `gap-2`—, que el degradado del casco dé la sensación de metal
  pulido, que el relleno de los botones se lea como acero y no como gris, y que el
  `hover:brightness-110` se note. Tampoco se ha comprobado que el navegador aplique
  el `unicode-range` al glifo «ó» de otros textos: solo lo usa el `<h1>`, que es
  ASCII. La app del móvil comparte la hoja y no se ha abierto.
- **Verificación.** `cargo run -p xtask -- ci` verde con **261 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  24 `mando-input`, 9 de integración de `mando-input`, 83 unitarios de
  `mando-server`, 8 de admin, **16 de estáticos y QR** —los 14 de `HEAD` más los dos
  nuevos—, 8 de descubrimiento, 3 de `health`, 10 de layouts, **3 de logo** —los 2
  de `HEAD` más el nuevo—, 2 de mando, 3 de rumble, 6 de status, 1 de avisos, 19 de
  WebSocket), con `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios. `node --check` limpio en
  `web/sw.js`, que es el único JavaScript tocado; el `logo.svg` parsea como XML y sus
  tres `path` comparten un único degradado.

**L45 (T20: cada dispositivo se renombra desde el panel y el nombre sobrevive al
reconectar, 2026-12-06):** la tarjeta gana un lápiz junto al nombre y el nombre deja
de ser efímero: vive en el mismo sitio que el layout recordado, así que el mismo
móvil vuelve con su nombre tras recargar, reconectar o reiniciar el servidor.

- **La representación del fichero.** `[devices]` pasa de `BTreeMap<String, String>`
  a `BTreeMap<String, DeviceEntry>`, donde `DeviceEntry` es una enum `untagged`:
  `Layout(String)` o `Settings { layout: Option<String>, name: Option<String> }`.
  El fichero que ya existía sigue siendo válido y sigue siendo el mismo texto:
  `6edbb434c3973303 = "racing"` se lee como «racing, sin nombre propio», y una entrada
  solo crece a tabla cuando se le pone nombre:

  ```toml
  [devices]
  "3f2a91c0d4e5b607" = "racing"

  [devices."8a1c55d0e29b7f34"]
  layout = "shooter"
  name = "Salón"
  ```

  Se eligió esto y no una tabla para todas las entradas porque el fichero lo lee una
  persona: el formulario corto es el que ya estaba y el largo aparece solo cuando hay
  algo más que contar. `DeviceEntry::normalized()` colapsa a `Layout` cuando no hay
  nombre y elimina la entrada cuando no queda ningún campo, de modo que limpiar un
  nombre no deja `name = ""` ni una tabla vacía. Escribir un nombre conserva el
  layout porque ambos son campos de la misma entrada; escribir un layout conserva el
  nombre por la misma razón. Un fichero mixto —valores y tablas en el mismo
  `[devices]`— se serializa bien: los valores van antes que las tablas.
- **Sesión y etiqueta.** `Session` gana `name: Option<String>`; `label()` resuelve en
  este orden: nombre propio, plataforma que reportó el navegador, `iOS`, `Mando N`.
  `PadView` y `ClientSummary` publican además `name` (`null` cuando no hay) porque la
  tarjeta necesita el valor crudo para pre-rellenar el campo, no la etiqueta ya
  resuelta, que puede ser «iPhone».
- **La API.** `SettingsPatch` acepta `name` junto a `soundEnabled`, `vibrationEnabled`
  y `layout`. `session::clean_name()` recorta espacios, cuenta **caracteres** (24 como
  máximo), rechaza caracteres de control y devuelve `None` para la cadena vacía, que
  significa «olvida el nombre propio». Los dos rechazos son un `400` con el mensaje
  exacto en español:
  - `El nombre no puede tener más de 24 caracteres`
  - `El nombre contiene caracteres no válidos`

  No se trunca nunca en silencio: quien escribió el nombre tiene que saber cuál se
  guardó. Las dos validaciones —layout y nombre— corren antes de tocar nada, así que
  un patch rechazado no aplica el resto ni escribe el fichero.
- **Sin huella todavía.** Un cliente que no ha enviado `device_info` no tiene
  fingerprint, y sin fingerprint no hay clave estable donde guardar. El nombre se
  aplica a la sesión —la tarjeta se actualiza— pero no al fichero, y la respuesta lo
  dice en vez de callarlo:
  `{"success":true,"nameRemembered":false,"notice":"El nombre se aplica solo a esta sesión: el dispositivo aún no se ha identificado"}`.
  Con huella, `nameRemembered` es `true`. `nameRemembered` viaja solo cuando el patch
  traía `name`, así que la respuesta de sonido, vibración o layout no cambia.
- **Al reconectar.** `apply_client_message()` lee `config.name_for(fingerprint)` al
  recibir `device_info` y lo pone en la sesión **antes** de reconciliar el layout, de
  modo que el evento que ya se publica para ese mensaje lleva la etiqueta nueva. La
  entrada caducada de un layout borrado conserva el nombre: `forget_layout()` quita
  solo el layout.
- **En vivo.** El nombre viaja en `PadView`, y como `flush()` compara la vista entera,
  un renombrado llega al socket abierto como un `pad`; el snapshot de una pestaña
  abierta después también lo trae.
- **El panel.** Cada tarjeta pone el nombre y el lápiz en una fila propia. El lápiz es
  un `<button>` con `aria-label="Cambiar el nombre del dispositivo"` y un SVG inline de
  14 px con `stroke="currentColor"`, `aria-hidden="true"` y `focusable="false"`. Al
  pulsarlo, la etiqueta se sustituye **en el sitio** por un `<input>` con
  `aria-label="Nombre del dispositivo"` y `maxLength = 24`: Enter o perder el foco
  guardan, Escape cancela —el `finished` evita que el blur que sigue al Escape guarde
  lo cancelado— y el valor vacío manda `{"name":""}`, que el servidor lee como borrar
  el nombre y volver a la etiqueta automática. La petición es la de siempre,
  `POST /api/clients/:id/settings`, con `name` al lado de los otros ajustes. Si el
  servidor contesta `400`, el panel enseña su mensaje; si la respuesta trae `notice`,
  también. Mientras el campo está abierto, `applyPad()` no toca la etiqueta: una
  actualización del flujo no puede pisar lo que se está escribiendo.
- **Tests.** `crates/mando-server/src/config.rs` (6 nuevos):
  `the_short_form_a_file_had_before_names_still_loads`,
  `a_name_and_a_layout_round_trip_together`, `adding_a_name_does_not_drop_the_layout`,
  `a_renamed_device_does_not_rewrite_the_entries_of_the_others`,
  `clearing_the_name_leaves_the_layout_and_an_empty_entry_is_removed` y
  `a_corrupt_device_entry_does_not_take_the_server_down`; el de huella vacía se
  amplía para cubrir también `remember_name`. `session.rs` (2 nuevos):
  `a_name_is_trimmed_capped_and_emptied` y
  `the_label_prefers_the_custom_name_then_the_report_then_the_id`.
  `tests/websocket.rs` (3 nuevos): `a_renamed_device_keeps_its_name_when_it_comes_back`
  —renombrar con huella, desconectar, reconectar con el mismo `device_info` y el nombre
  sigue; el layout sigue también; y `{"name":""}` lo borra—,
  `an_invalid_name_is_refused_and_stores_nothing` y
  `a_name_without_a_fingerprint_lives_only_in_this_session`.
  `tests/admin.rs` (1 nuevo): `a_rename_reaches_the_open_panel_and_a_later_snapshot`.
  `tests/assets.rs` (1 nuevo): `the_panel_renames_a_device_with_a_pencil_in_place`.
  Entornos rojos observados, ejecutando los tests contra `HEAD` en una copia temporal
  (nunca commiteada): el de persistencia falla en `left: Null, right: true`
  (`nameRemembered` no existía), el de validación en `left: 200, right: 400`, el de la
  sesión sin huella en `left: Null, right: false`, el del panel en vivo agota el tiempo
  esperando el `pad` con el nombre, el del panel servido falla en «the pencil needs the
  name a screen reader reads» y el del formulario de tabla en
  `left: None, right: Some("racing")`. Los tests unitarios nuevos no compilan contra
  `HEAD` (`name_for`, `remember_name` y `clean_name` no existían), que es su rojo.
- **CSS y caché.** `./web/build-css.sh` regenerado (el lápiz, el campo y la fila del
  nombre traen utilidades nuevas); `web/styles.css` =
  `1e042d99d52c4f3a4cbef604eadb7d4582fbbed52f17245e2af7c99d834e817c`.
  `CACHE_NAME` sube de `mando-v13` a `mando-v14`. `node --check` limpio en `web/sw.js`
  y en el script inline de `web/admin.html`, extraído a un fichero temporal para
  comprobarlo.
- **Sin probar, por no haber navegador.** El gesto completo no se ha visto funcionando:
  que el foco entre en el campo y seleccione el texto, que Escape no guarde nada, que
  el blur guarde una sola vez, que un nombre de 24 caracteres no rompa la fila de la
  tarjeta y que el lápiz se vea a 14 px junto a la etiqueta. Tampoco se ha comprobado
  en un móvil real que el nombre no le importe a la app: el protocolo del navegador no
  cambia, el nombre solo lo leen el panel y `/api/clients`.
- **Verificación.** `cargo run -p xtask -- ci` verde con **274 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  24 `mando-input`, 9 de integración de `mando-input`, **91 unitarios de
  `mando-server`** —los 83 de `HEAD` más los 8 nuevos—, **9 de admin** —los 8 más el
  nuevo—, **17 de estáticos y QR** —los 16 más el nuevo—, 8 de descubrimiento, 3 de
  `health`, 10 de layouts, 3 de logo, 2 de mando, 3 de rumble, 6 de status, 1 de
  avisos, **22 de WebSocket** —los 19 más los 3 nuevos—), con `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios.

**L46 (T20, corrección: solo se dice «recordado» si el fichero se escribió, y un
nombre invisible no se acepta, 2026-12-06):** el verificador encontró dos defectos de
verdad en L45. El primero era una promesa falsa: con el directorio de configuración en
solo lectura, un renombrado contestaba `200 {"nameRemembered":true,"success":true}`, el
fichero no cambiaba y el nombre desaparecía al reiniciar. El segundo era un nombre que
nadie puede ver: `clean_name()` solo rechazaba caracteres de control, así que un
`U+200B` se aceptaba y la tarjeta quedaba en blanco con un nombre «puesto».

- **El fallo de guardado ya no se traga.** `remember_name()` y `remember_layout()`
  devuelven `io::Error`; `update_settings` lo descartaba con un `warn!` y contestaba
  igual. Ahora `persist_settings()` devuelve `SavedSettings { layout: Option<bool>,
  name: Option<bool> }` —`None` significa que el patch no tocó ese ajuste— y la
  respuesta se construye desde ahí. Con el directorio en solo lectura, un renombrado
  contesta `200 {"success":true,"nameRemembered":false,"notice":"No se pudo guardar el
  nombre: no sobrevivirá a un reinicio"}`, el fichero no se crea y un reinicio no trae
  nombre. El `warn!` se queda, porque el registro sigue siendo el sitio donde se
  diagnostica.
- **El mismo error en el camino del layout.** También se descartaba, y la respuesta
  prometía una persistencia que no había. Se corrige sin tocar la respuesta del caso
  correcto: solo cuando la escritura falla aparecen `layoutRemembered: false` y
  `layoutNotice: "No se pudo guardar el layout: no sobrevivirá a un reinicio"`; un
  guardado correcto sigue contestando exactamente `{"success": true}` —más
  `nameRemembered` cuando el patch traía nombre, como en L45—. La forma del éxito no
  cambia.
- **El panel lo dice sin recargar.** `saveName()` ya no abre un `alert` con el `notice`
  del servidor: `showCardNotice(entry, text)` añade un `<p role="status">` con las
  clases `card-notice text-xs text-danger text-center` al final de la tarjeta y
  `setTimeout(() => notice.remove(), 6000)` lo retira solo. Los `400` de validación
  siguen con `alert`, porque son un error de lo que se escribió y no un aviso de
  persistencia.
- **Un nombre invisible no es un nombre.** `clean_name()` rechaza un nombre que, ya
  recortado, no tenga ni un carácter visible: espacios, `U+200B` (espacio de ancho
  cero), `U+200D` (joiner), `U+FEFF` (BOM) y el resto de marcas de formato (`00AD`,
  `061C`, `180E`, `200B–200F`, `202A–202E`, `2060–2064`, `2066–206F`, `FE00–FE0F`,
  `FEFF`) cuentan como invisibles. La cadena vacía exacta sigue significando «olvida el
  nombre»; una cadena de solo espacios ya no: es un `400` con
  `"El nombre no puede quedar vacío"`, en la misma familia que los otros dos mensajes.
  `"Salón"` y `"🎮🎮"` se aceptan: los glifos visibles de cualquier script valen.
- **Tests.** `tests/websocket.rs` (3 nuevos):
  `a_name_that_cannot_be_saved_is_not_reported_as_remembered` y
  `a_layout_that_cannot_be_saved_is_not_reported_as_remembered` ponen el directorio de
  configuración en `0555` con `make_read_only()` y comprueban `200` con
  `success: true`, el `nameRemembered`/`layoutRemembered` en `false` con su aviso
  exacto, que el fichero no se crea y que un `ConfigStore::load` del mismo directorio
  —el reinicio— no trae nombre; el de layout añade que el layout sigue aplicado en
  vivo. `a_name_with_no_visible_characters_is_refused` recorre `"\u200b"`,
  `"\u200b\u200d"`, `"   "` y `"\ufeff"` (400 con el mensaje) y después `"Salón"` y
  `"🎮🎮"` (200, recordados en el fichero). En `session.rs`,
  `a_name_is_trimmed_capped_and_emptied` cambia la expectativa de `"   "` —de `Ok(None)`
  a `Err(Invisible)`— y añade los invisibles, los dos nombres visibles y el mensaje
  nuevo. En `tests/assets.rs`, el test del panel exige `showCardNotice`,
  `notice.setAttribute('role', 'status')`, el `setTimeout` de retirada y la llamada con
  `data.notice`.
- **Rojos observados.** Contra la versión de L45 en una copia temporal (nunca
  commiteada, con los dos `warn!` devolviendo `true` y el `clean_name` anterior): el
  nombre falla en `left: Bool(true), right: false` con
  `{"nameRemembered":true,"success":true}`, el layout en `left: Null, right: false` y el
  nombre invisible en `left: 200, right: 400`.
- **Refactor por clippy.** La versión directa pasaba de 100 líneas en `update_settings`
  (`too_many_lines`) y usaba `Option<Option<String>>` (`option_option`,
  `type_complexity`, `ref_option`), así que salieron `NameChange`
  (`Untouched`/`Forget`/`Set`), `PendingSettings` y `SavedSettings`, con
  `apply_settings()`, `persist_settings()` y `settings_response()`. Sin `#[allow]` y sin
  cambiar ninguna respuesta del caso correcto.
- **CSS y caché.** `./web/build-css.sh` regenerado sin cambios de hash
  (`1e042d99d52c4f3a4cbef604eadb7d4582fbbed52f17245e2af7c99d834e817c`: las clases del
  aviso ya existían); `CACHE_NAME` sube de `mando-v14` a `mando-v15`; `node --check`
  limpio en `web/sw.js` y en el script inline de `web/admin.html`.
- **Verificación.** `cargo run -p xtask -- ci` verde con **277 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  24 `mando-input`, 9 de integración de `mando-input`, 91 unitarios de `mando-server`,
  9 de admin, 17 de estáticos y QR, 8 de descubrimiento, 3 de `health`, 10 de layouts,
  3 de logo, 2 de mando, 3 de rumble, 6 de status, 1 de avisos, **25 de WebSocket**
  —los 22 de L45 más los 3 nuevos—), con `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios.

**L47 (T21: la tarjeta identifica por número y el layout se elige viéndolo, 2026-12-06):**
la tarjeta deja de ser un titular con un lápiz y pasa a identificar el mando por su
número; el nombre se vuelve una línea secundaria, el renombrado desaparece del panel
—el servidor no se toca— y el `<select>` de layouts se sustituye por un modal que
enseña cada layout tal y como lo verá el teléfono.

- **La tarjeta, en tres piezas.** Cabecera, dibujo y accesorios, en una columna que
  sigue llenando su celda (`card.className` con `min-h-0`, como estaba). La cabecera
  lleva a la izquierda un *squircle* —`.squircle` en la capa de componentes:
  `2.25rem` de lado y `border-radius: 34%`, que es la proporción que lo separa de un
  círculo— relleno con `.accent-fill`, el mismo degradado de acero de L44, con
  **solo el número de jugador** en blanco; el número es además su nombre accesible
  (`role="img"`, `aria-label="Mando N"`). El nombre automático (`pad.label`) va como
  línea secundaria (`text-xs text-muted truncate`) entre el squircle y el icono de
  información. El `mando-preview` sigue en el centro (`w-full flex-1 min-h-0`) y los
  accesorios debajo. No se toca ni el marcado de la app del móvil ni la rejilla: la
  forma por número de mandos y el desplazamiento a partir del noveno siguen siendo
  los de T17.
- **El renombrado, fuera del panel.** Se eliminan `editName`, `startRename`,
  `saveName`, el helper `caption()` y el estado `entry.editing`/`entry.name`. El
  servidor no cambia: `name`, `clean_name()`, `remember_name()` y sus tests de
  `config`, `session`, `websocket` y `admin` siguen intactos y sin usar desde el
  panel. `pad.label` ya resuelve nombre propio → plataforma → `iOS` → `Mando N`, así
  que un nombre guardado antes de este cambio se sigue leyendo como etiqueta.
- **El panel de información.** Un `<button>` de 1.75 rem con icono `i`, nombre
  accesible «Información del dispositivo», `title` y `aria-describedby` hacia el
  panel, y el panel con `role="tooltip"` y `aria-hidden="true"`, el mismo patrón que
  la píldora de estado de L43. Lo que enseña, y solo lo que el servidor sabe de
  verdad: **Nombre** (la etiqueta), **Layout** (el nombre del catálogo, con el id
  como respaldo), **Plataforma** (la que reportó el navegador), **Puntos táctiles**,
  **iOS** («Sí»/«No») y **Dirección** (la que ve el servidor). Un campo vacío o
  nulo se omite en lugar de imprimirse en blanco; mientras no hay informe del
  dispositivo, el panel añade una sola nota: «El dispositivo aún no ha enviado sus
  datos.». Se reconstruye solo cuando cambia la firma de esos valores, porque el
  canal de pads llama en cada actualización (30 Hz con un stick en movimiento).
- **De dónde salen esos datos.** `PadView`, lo único que viaja por `/ws/admin`, no
  publica `device_info`; ampliarlo obligaría a tocar `crates/mando-server/src/admin.rs`
  y `session.rs`, fuera de este slice. `GET /api/clients` ya devuelve `ClientSummary`
  con `deviceInfo` completo (`platform`, `maxTouchPoints`, `isIOS`, `userAgent`) y
  `remoteAddress`, así que el panel lo lee de ahí y **no** se toca el servidor. Tres
  lecturas y nunca un temporizador: una al crear cada tarjeta (una sola petición para
  el snapshot entero, con la bandera `_detailsPending`), otra cuando cambia la
  etiqueta —que es exactamente lo que se ve desde el panel cuando un dispositivo se
  identifica— y otra la primera vez que se abre el panel de información de una
  tarjeta. El canal sigue mandando `pads`/`pad`/`gone` y repintando por pad.
- **Los accesorios, sin texto.** Dos `<button>` de 2.25 rem con solo un SVG
  `stroke="currentColor"`, `aria-label` («Sonido al pulsar los botones», «Vibración al
  pulsar los botones»), `title` con la explicación y `aria-pressed` con el estado. El
  icono es **uno compartido** que lleva los dos dibujos dentro: en sonido, el cuerpo
  del altavoz con dos ondas `<g class="icon-on">` o el mismo cuerpo con una barra
  diagonal `<g class="icon-off">`; en vibración, el teléfono con dos ondas a los
  lados o el teléfono con la barra. El CSS de la capa de componentes enseña uno de
  los dos según `[aria-pressed='true']`, así que encendido y apagado son **dibujos
  distintos**, no dos colores. El clic solo manda el cambio: el botón no se pinta a
  sí mismo, enseña lo que el dispositivo reporta en el siguiente `pad`.
- **El selector de layouts.** El `<select>` se va; en su lugar, un `<button>` con
  icono de rejilla, el nombre del layout en uso y `aria-haspopup="dialog"`. Abre
  `#layout-dialog`, un `<dialog>` nativo que el panel sirve vacío (como el de
  conectar) y que `web/layout-builder.js` rellena en cada apertura: una tarjeta por
  layout del catálogo (`/api/layouts`), con el nombre y la miniatura. El layout en
  uso se marca con la palabra «En uso», `aria-current="true"` y el borde de acento:
  no depende del color. La miniatura es **el layout real**: `buildLayout(config)` de
  `components/grid-engine.js`, el motor que renderiza el teléfono, montado en un
  escenario de 288 × 138 px (la proporción 0.48 que ya usa el editor) y escalado con
  un único `transform: scale(ancho/288)` con `transform-origin: top left`; el marco
  solo recorta y toma la altura escalada. El cuerpo de cada layout se pide a
  `/api/layouts/{id}` en cada apertura (sin caché, para que un layout recién guardado
  ya aparezca); uno que no se pueda leer dice «No se pudo cargar la vista previa.» en
  vez de dejar un hueco. `layout-builder.js` ya importaba el motor y registraba los
  componentes, así que el selector vive ahí y el panel solo llama a
  `window.openLayoutPicker`; el script inline del panel sigue siendo clásico.
- **Elegir y cerrar.** Elegir una tarjeta cierra el modal (`finish()`: aborta el
  `AbortController` de esa apertura, quita el `resize`, cierra el diálogo) y después
  manda el patch de ese dispositivo con `POST /api/clients/:id/settings`; si la
  respuesta trae `layoutNotice` o `notice` —el cambio se aplicó pero no se pudo
  escribir— la tarjeta lo dice con `showCardNotice`, que ya existía para el nombre.
  Cerrar se puede por la ✕, por Escape (lo cierra el navegador y el evento `close`
  limpia los listeners) y por clic en el fondo (llega al propio `<dialog>`). El
  editor queda como acción secundaria: «Abrir el editor de layouts» cierra el modal y
  abre `openBuilder` con el layout del dispositivo, que es lo que hacía
  `createLayoutFor` antes desde la tarjeta.
- **Tests.** `crates/mando-server/tests/assets.rs`: el test del lápiz de L45 se
  retira —su sujeto ya no existe; el renombrado del servidor conserva sus tests— y
  entran tres, con un helper `must_carry()`, cada uno por debajo del límite de
  `too_many_lines` de clippy:
  `admin_card_identity_is_a_squircle_and_the_tooltip_describes_the_device` (squircle
  con el número, nombre secundario, icono de información, las filas del panel con
  `/api/clients` y el campo vacío omitido, y las reglas `.squircle`/`.card-tooltip`
  en la hoja),
  `admin_card_accessories_are_icons_that_draw_their_state` (`aria-pressed`, `title`,
  `aria-label`, los grupos `icon-on`/`icon-off`, ni `caption('Sonido')` ni
  `caption('Vibración')`, y las tres reglas de conmutación en la hoja) y
  `admin_card_opens_the_layout_picker_and_the_old_controls_are_gone` (el diálogo y
  sus ids, el módulo con `showModal()`, `buildLayout(config)`, `aria-current`, el
  escalado, `onBuild`; nada de `editName`, `startRename`, `saveName`, `<select>`,
  `<option>` ni `layoutSelect`; y siguen `pads`/`pad`/`gone`, `showCardNotice` y los
  ids del panel).
- **Rojos observados.** Los tres ejecutados contra `HEAD` en una copia temporal
  (nunca commiteada), con el archivo de tests nuevo: el de identidad falla en «the
  card's identity must be a squircle with the accent gradient», el de accesorios en
  «the accessory controls are icons that draw their state: aria-pressed is missing»
  y el del selector en «the pencil, the field and the old select are gone: editName
  is still there». En el árbol con el cambio, los 19 de estáticos y QR están verdes.
- **CSS y caché.** `./web/build-css.sh` regenerado (motor Tailwind 4.3.5 de
  `.css-engine/`); `web/styles.css` =
  `a744fe47e901f2e8206c21cb114d9b477042f2c42b5795ddf5ff08160e895340`. `CACHE_NAME`
  sube de `mando-v15` a `mando-v16`: la hoja y el panel cambian y el service worker
  los sirve caché primero. `node --check` limpio en `web/sw.js`, en
  `web/layout-builder.js` y en el script inline de `web/admin.html`, extraído a un
  fichero temporal.
- **Discrepancias y restos.** (1) El panel de información no puede leer
  `device_info` del canal en vivo: se resuelve con `GET /api/clients`, como se
  explica arriba. (2) `buildLayout` escribe `id="app"` en su raíz, así que el modal
  tiene un id repetido por miniatura; nada consulta `#app` en `web/` (comprobado con
  `grep`) y tocar `grid-engine.js` afectaría a la app del móvil, así que se acepta.
  (3) `web/build-css.sh` recorre todo el repositorio por diseño, así que este mismo
  registro puede añadir utilidades: si un nuevo `git diff --stat web/styles.css`
  aparece tras editar documentación, hay que regenerar.
- **Sin probar, por no haber navegador.** Nada visual del rediseño: que el squircle
  se lea como cuadrado redondeado y no como píldora a 2.25 rem, que el nombre
  truncado no desaparezca en tarjetas estrechas, que el panel de información no
  quede recortado por el `overflow: hidden` de la rejilla en la última fila, que su
  revelado por `:hover`/`:focus-within` se use en un portátil, y que la miniatura sea
  legible a 288 px escalada a la columna de una tarjeta del modal (tres columnas en
  escritorio, dos en pantalla estrecha) y que los `clamp()` de los componentes
  aguanten la escala. Tampoco se ha abierto en un iPad: el panel es de escritorio y
  `:hover` no existe allí, aunque el foco de teclado sigue funcionando. La app del
  móvil comparte hoja y no se ha abierto.
- **Verificación.** `cargo run -p xtask -- ci` verde con **279 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  24 `mando-input`, 9 de integración de `mando-input`, 91 unitarios de
  `mando-server`, 9 de admin, **19 de estáticos y QR** —los 17 de `HEAD`, menos el
  del lápiz, más los 3 nuevos—, 8 de descubrimiento, 3 de `health`, 10 de layouts,
  3 de logo, 2 de mando, 3 de rumble, 6 de status, 1 de avisos, 25 de WebSocket), con
  `fmt --all --check` y `clippy --workspace --all-targets -- -D warnings` limpios y
  sin ningún `#[allow]` nuevo.

**L48 (T22: los mandos se numeran por posición y el hueco de un desconectado se cierra, 2026-12-06):**
el número que una persona lee deja de ser el identificador y pasa a ser la posición
en el roster, continua por construcción; `playerId` no se toca.

- **Dónde se calcula `number`.** `ClientSummary` y `PadView` estrenan `number: u8`, y
  `Session::summary(number)`/`Session::view(number)` lo reciben hecho: una sesión no
  sabe quién tiene delante. Lo calcula `SessionManager` en el único sitio donde el
  roster está ordenado: `summaries()` y `views()` recorren `entries` con `enumerate()`
  y pasan `display_number(index)` —índice más uno, saturado a `u8::MAX`, inalcanzable
  porque el roster no puede pasar de 255 identificadores—. No se guarda ni se
  persiste: una copia almacenada se quedaría con el número de cuando el cliente
  entró. Para las lecturas de un solo mando (`/ws/admin` incremental y el resumen de
  `update_settings`) hay tres derivados: `number_of(player_id)` cuenta las claves
  anteriores o iguales en el `BTreeMap`, y `view_of`/`summary_of` lo combinan con la
  sesión.
- **Qué lee el panel de `number`.** `paintNumber(badge, number)` pinta el texto del
  squircle, el slot de paleta (`squircle--${((number - 1) % 8) + 1}`) y su
  `aria-label` («Mando N»). La tarjeta sigue en `_pads` con clave `playerId`, que es
  la identidad que direccionan el stream y las llamadas de ajustes; los ids del
  tooltip (`device-info-${pad.playerId}`) también siguen en `playerId` porque son
  identidad, no número.
- **El repintado tras un desconectado.** En el bucle de `admin::serve`, tras enviar
  `gone` y borrar la entrada de `sent`, se llama a `resync`. Su comparación está
  indexada por `playerId` y compara el `PadView` entero, `number` incluido, así que
  emite un `pad` exactamente para los mandos que se movieron —todos los que estaban
  detrás del hueco— y ninguno para los que no. Se eligió eso en lugar de reenviar
  todos los restantes porque la comparación ya sabe cuáles cambiaron y así queda una
  sola regla de repintado; el panel acepta las dos. `applyPad` compara
  `entry.number !== pad.number` y repinta el squircle, de modo que el `pad` llega a
  la tarjeta ya dibujada sin recargar.
- **El saludo.** `Session::hello(number)` usa el número de ese instante —el que el
  roster da al entrar—, y el comentario deja escrito que un mando que después sube de
  5 a 4 conserva el saludo viejo y que eso se acepta: el teléfono no vuelve a mostrar
  su número y anunciarlo costaría un tipo de mensaje nuevo. En la práctica un mando
  nuevo toma el hueco más bajo con todos los anteriores ocupados, así que al entrar
  su número coincide con su id.
- **Tests.** Cuatro, cada uno con su entorno rojo escrito en el comentario: (1)
  unitario `the_roster_numbers_pads_by_position_and_keeps_their_ids`, con ids 1, 2, 3
  y 5 tras liberar el 4, exige números 1, 2, 3, 4 tanto en `summaries()` como en
  `views()`; (2) `a_disconnect_renumbers_the_roster_without_moving_identifiers`, cinco
  teléfonos reales, se cierra el cuarto y `/api/clients` devuelve ids 1, 2, 3, 5 con
  números 1, 2, 3, 4; (3)
  `a_disconnect_renumbers_the_open_panel_over_the_live_channel`, panel abierto, se
  cierra el segundo y llegan `gone` del 2 y `pad` para 3→2, 4→3 y 5→4; (4)
  `admin_card_numbers_by_roster_position_and_keys_cards_by_player_id`, el marcado
  sirve el número por posición y la clave `playerId`. Rojos observados contra `HEAD`
  en una copia temporal: los dos de integración fallan en «number» al no existir el
  campo en el JSON, el de marcado en «function paintNumber(badge, number) is
  missing», y el unitario no compila (`no field number on type PadView`, `no field
  number on type &PadView`). En el árbol con el cambio, 92 unitarios de `mando-server`
  (uno nuevo), 11 de admin (dos nuevos) y 21 de estáticos y QR (uno nuevo) verdes.
- **CSS y caché.** No se tocó ninguna clase, así que `web/styles.css` no se regenera
  (`git diff --stat web/styles.css` vacío). `CACHE_NAME` sube de `mando-v21` a
  `mando-v22`. `node --check` limpio en `web/sw.js` y en el script inline de
  `web/admin.html`, extraído a un temporal.
- **Discrepancia conocida.** El nombre automático (`PadView.label`, la línea
  secundaria de la tarjeta) sigue saliendo de `format!("Mando {player_id}")` en
  `Session::label()`: el encargo enumeraba squircle, paleta, `aria-label` y saludo, y
  `label` es el nombre del dispositivo, no la posición. Con un hueco cerrado, un
  mando con id 5 y número 4 se lee «4» en el squircle y «Mando 5» debajo. Queda
  anotado para que se decida pasarlo a `number` o dejarlo.
- **Verificación.** `cargo run -p xtask -- ci` verde con **284 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  24 `mando-input`, 9 de integración de `mando-input`, 92 unitarios de
  `mando-server`, 11 de admin, 21 de estáticos y QR, 8 de descubrimiento, 3 de
  `health`, 10 de layouts, 3 de logo, 2 de mando, 3 de rumble, 6 de status, 1 de
  avisos, 25 de WebSocket), con `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios y sin ningún `#[allow]`
  nuevo. El árbol se deja sin commitear por indicación del encargo.

**L49 (T23: un botón de cara pulsado se enciende en la vista previa con las dos
familias de nombres, 2026-12-06):** el fallo no estaba ni en el teléfono ni en el
servidor, sino en el último eslabón: la vista previa del panel.

- **La cadena, medida eslabón por eslabón.** `grid-engine.js:61` pone al
  `mando-button` el código de su celda como `name`, `mando-button.js` lo emite en
  el `button-down`, `mando-gamepad.js:133` lo manda tal cual en el `button_down`,
  `session.rs:371` lo guarda en `buttons`, `session.rs:477` lo publica en
  `PadView::buttons`, `admin.rs` lo envía en el mensaje `pad` y `admin.html:549` lo
  pasa a la vista previa. Todos los eslabones conservan `BA`: el test nuevo
  `a_face_button_sent_as_a_layout_code_reaches_the_panel_and_the_pad` está verde en
  el árbol sin el arreglo. El eslabón que lo tiraba es
  `web/components/mando-preview.js:193-196` (en el árbol anterior al cambio).
- **La causa, exacta.** `BUTTON_TARGETS` daba dos códigos al mismo elemento (`BA` y
  `A` ambos a `BBottom`, y los otros tres botones de cara igual), y `_paint` recorre
  la tabla en el orden de sus líneas decidiendo `on = pressed.has(code)` para cada
  entrada. Con `BA` pulsado, la entrada `BA` pintaba `BBottom` encendido y la
  entrada siguiente, `A`, que nadie pulsa, lo repintaba apagado
  (`_paintElement('BBottom', { fill: '' })`). El resultado dependía del orden de la
  tabla: `A`/`B`/`X`/`Y` funcionaban porque para esas el código pulsado es el último
  de su pareja, y `BA`/`BB`/`BX`/`BY` no encendían nada nunca. Cuatro botones
  muertos, y el mismo fallo latente para cualquier alias futuro.
- **El arreglo, en el panel.** La tabla se queda con un código por elemento (los
  dieciséis del catálogo) y el otro nombre se pliega al canónico antes de mirar:
  `CANONICAL_CODES = { A: 'BA', B: 'BB', X: 'BX', Y: 'BY' }` y `canonicalCode()`,
  aplicados en `_paint` sobre el conjunto de códigos pulsados. Un elemento se pinta
  exactamente una vez por fotograma, así que el orden de la tabla ya no puede
  decidir la imagen. **La familia canónica es la del catálogo** (`BA`/`BB`/`BX`/`BY`)
  porque es la única que un layout puede nombrar: `web/layouts/diccionario.js` los
  declara como entradas `button` con la etiqueta de la cara, y `grid-engine.js`
  entrega ese código al componente; `A`/`B`/`X`/`Y` son referencias internas que
  `mando-pad` dibuja y despacha, y no existen en el diccionario. Se descartó
  normalizar en el servidor porque el canal `/ws/admin` ya documenta —y el test
  `a_face_button_sent_as_a_pad_reference_reaches_the_panel_unchanged` fija desde
  T13— que el panel ve exactamente el código que emitió el teléfono.
- **La auditoría, en tabla y como test.** Código → elemento: `BA`→`BBottom`,
  `A`→`BBottom`, `BB`→`BRight`, `B`→`BRight`, `BX`→`BLeft`, `X`→`BLeft`,
  `BY`→`BTop`, `Y`→`BTop`, `LB`→`L1`, `RB`→`R1`, `LT`→`L2`, `RT`→`R2`,
  `SE`→`LMeta`, `ST`→`RMeta`, `UP`→`DUp`, `DOWN`→`DDown`, `LEFT`→`DLeft`,
  `RIGHT`→`DRight`, `L3`→`LStickOutline`, `R3`→`RStickOutline`. Veinte códigos, y
  los veinte tienen destino: los doce del catálogo (`diccionario.js`: `BA`, `BB`,
  `BX`, `BY`, `LB`, `RB`, `LT`, `RT`, `SE`, `ST`, `L3`, `R3`), las cuatro
  referencias que despachan los contenedores `ab`/`abx`/`abxy` y las cuatro
  direcciones en que la sesión convierte `dpadVert`/`dpadHorz`. Ningún código del
  catálogo se queda sin elemento, y ningún elemento se queda con dos códigos.
- **Tests.** (1) `every_button_code_the_layouts_can_emit_lights_an_element_of_the_preview`
  (estáticos) recorre el catálogo que sirve el árbol, expande cada entrada a los
  códigos que puede emitir, los resuelve con las dos tablas del componente y exige
  que el id exista en `preview/gamepad.svg`; además comprueba que los nueve layouts
  entregados sólo nombran tokens del catálogo. Rojo si un código del catálogo no
  tiene destino, si la tabla pinta un id que el dibujo no trae o si un layout nombra
  un token que el diccionario no declara. (2)
  `the_preview_names_one_element_per_code` (estáticos) es el guardián del fallo:
  falla en cuanto dos códigos de `BUTTON_TARGETS` reclaman el mismo elemento —en el
  árbol anterior fallaba con «`BBottom` lo encienden `A` y `BA`»— y comprueba además
  que un alias no sea clave de la tabla ni apunte a un elemento que la tabla no
  conozca. (3) `the_preview_lights_a_face_button_sent_as_a_pad_reference`
  (estáticos, reescrito) mantiene la intención de T13 —las dos familias encienden el
  mismo elemento— pero ahora por el pliegue: `aliases[A] == BA` y
  `mapping[BA] == BBottom`. (4)
  `a_face_button_sent_as_a_layout_code_reaches_the_panel_and_the_pad` (admin) abre
  un `/ws/admin` y un teléfono, pulsa `BA` y `BX` y exige que el mensaje `pad`
  llegue con `buttons: ["BA"]`/`["BX"]` y que el mando virtual reciba `A`/`X` y sus
  sueltas; es el test que el encargo pedía como mínimo, y en el árbol anterior ya
  estaba verde: es la prueba de que el servidor no era el eslabón.
- **Comprobación diferencial fuera de la suite.** No hay motor de JavaScript en CI,
  así que el comportamiento del panel se afirma sobre el fichero servido, como ya
  hacen los estáticos. Para no dejar sólo esa prueba, se aplicó la misma regla de
  pintado a las tablas reales del árbol anterior y del actual sobre los veinte
  códigos: `A`, `B`, `X`, `Y`, `LB`, `RB`, `LT`, `RT`, `SE`, `ST`, `UP`, `DOWN`,
  `LEFT`, `RIGHT`, `L3` y `R3` pintan lo mismo antes y después, y sólo cambian
  `BA`/`BB`/`BX`/`BY`, que antes no encendían nada y ahora encienden `BBottom`,
  `BRight`, `BLeft` y `BTop`. Ninguna otra diferencia.
- **CSS y caché.** El motor fijado (Tailwind `4.3.5`) produce byte a byte el mismo
  `web/styles.css` que está commiteado (mismo `sha256`), así que la hoja no se toca
  pese a las palabras nuevas de los comentarios. `CACHE_NAME` sube de `mando-v22` a
  `mando-v23`. `node --check` limpio en `web/components/mando-preview.js` y en
  `web/sw.js`.
- **Verificación.** `cargo run -p xtask -- ci` verde con **287 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  24 `mando-input`, 9 de integración de `mando-input`, 92 unitarios de
  `mando-server`, 12 de admin, 23 de estáticos y QR, 8 de descubrimiento, 3 de
  `health`, 10 de layouts, 3 de logo, 2 de mando, 3 de rumble, 6 de status, 1 de
  avisos, 25 de WebSocket), con `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios y sin ningún `#[allow]`
  nuevo. El árbol se deja sin commitear por indicación del encargo.

**L51 (T24: el editor de layouts se lee en cinco bandas y tres zonas, 2026-12-06):**
El editor era una sola columna: cabecera con el título, una fila para el nombre, la
paleta como barra encima de la rejilla y el pie. El selector de miniaturas era otra
superficie —`#layout-dialog`, una tarjeta por layout con `buildLayout` escalado— que
sólo servía para elegir. Ahora hay una sola superficie, leída de arriba abajo:

- **Las cinco bandas.** (1) Cabecera: el campo del nombre (con su `<label for>`), y
  a la derecha `Importar`, `Exportar` y `✕`. El título («Editar layout» / «Crear
  layout») desaparece: lo que se está editando lo dice la banda 2. (2) Barra lateral
  izquierda de `13rem`, con el título `Layouts`, `+ Nuevo layout` y la lista del
  catálogo; es la única que se desplaza con la lista. (3) Centro: la rejilla tal
  cual estaba —selección, arrastre, tiradores, código sobre el área seleccionada—,
  sólo que ahora el relleno lo pone la zona y no el modal. (4) Barra lateral derecha
  de `13rem`: arriba la vista del control y su pie de texto, debajo la paleta, que
  es lo que se desplaza. (5) Pie: `Cancelar`, `Guardar` y `Usar en este mando`.
  Las tres zonas del medio son una fila de la hoja, no estilos en línea:
  `.builder-body` es `grid-template-columns: 13rem minmax(0,1fr) 13rem`, y sólo
  `.builder-side-left` y `.builder-palette` llevan `overflow-y: auto`.
- **`En uso` y `Editando` no son lo mismo, y se dice con palabras.** La lista marca
  con el texto `En uso` el layout que el mando está usando (`device.layout`, el que
  la tarjeta pasó al abrir) y con `Editando` el que tiene el editor (`model.id`).
  Las dos marcas pueden convivir: editar el layout que el mando ya usa es el caso
  normal, y es exactamente cuando el pie tiene su acción deshabilitada. El borde de
  acento y el fondo sólo subrayan lo que las palabras ya dicen, porque un color
  solo no distingue nada.
- **La vista dibuja el control señalado o el seleccionado.** `renderStage()` toma
  `pointedCode || selCode || selRect.code` y lo dibuja con `createComponent(code)`,
  la misma fábrica que `buildLayout` usa por área: no hay un segundo dibujo de un
  botón que pueda separarse del que verá el móvil. Señalar una ficha de la paleta
  la enseña sin tocar el layout; al salir el puntero vuelve la selección. Sin nada
  señalado ni seleccionado la caja dice `Selecciona un control para verlo aquí.`,
  y un código sin dibujo lo dice en vez de dejar el hueco negro. El pie de la caja
  nombra el código (`BA · Botón A`), y la caja va `aria-hidden` para no anunciarlo
  dos veces.
- **El selector de miniaturas se va entero.** De `web/admin.html` salen
  `#layout-dialog`, `#layout-picker-grid`, `#layout-picker-close` y
  `#layout-picker-builder`, con su comentario. De `web/layout-builder.js` salen
  `openLayoutPicker`, `pickerCard`, `miniature`, `scaleMiniatures`,
  `MINIATURE_WIDTH`/`MINIATURE_HEIGHT` y `window.openLayoutPicker`. De la hoja
  salen `.layout-dialog`, `.layout-mini` y `.layout-mini-stage`; la lista de
  superficies con barra fina pasa a nombrar `#builder-layouts` y `#builder-palette`.
  Las entradas de la barra lateral no usan `data-layout-id` a propósito: ese
  atributo era la rejilla de tarjetas, y se lee `data-builder-layout`.
- **El botón de la tarjeta lleva al editor, con el mando dentro.**
  `openLayoutEditor(entry)` sustituye a `chooseLayout`/`createLayoutFor`: pide
  `/api/layouts/:id` del layout del mando —la misma ruta que carga el teléfono— y
  llama `window.openBuilder(body, { playerId, layout })`. Si el layout no se puede
  leer, abre el editor vacío pero con el mando, para que la lista siga diciendo qué
  layout está en uso. `openBuilder` gana ese segundo argumento y no cambia nada del
  primero.
- **Lo que el pie hace con el layout.** `Usar en este mando` hace `POST` a
  `/api/clients/:playerId/settings` con `{layout: model.id}` —la ruta que ya usa
  `updateSetting`— y cierra el modal sin repintar la tarjeta: la tarjeta se pinta
  con la emisión en vivo, como cualquier otro ajuste. Está deshabilitada cuando no
  hay mando, cuando el editor no tiene un id guardado o cuando el mando ya está en
  ese mismo layout. Elegir en la barra lateral carga el layout con
  `fetch('/api/layouts/:id')` y repinta las dos marcas; `+ Nuevo layout` deja el
  tablero vacío, sin id y sin nombre, para que `Guardar` lo cree por
  `POST /api/layouts`. Importar, exportar, arrastrar una ficha sobre un área y
  aplicar un código al área seleccionada siguen como estaban, incluido
  `window._refreshLayouts` después de guardar. El teléfono no cambia.
- **Tests.** `admin_layout_control_opens_the_editor_and_the_picker_is_gone` es rojo
  en el árbol anterior en el primer marcador (`async function openLayoutEditor(entry)`
  no existía) y otra vez en la lista de lo que debe faltar: `openLayoutPicker`,
  `layout-picker-grid`, `layout-picker-close`, `layout-picker-builder`,
  `layout-dialog`, `layout-choice`, `layout-mini` y `data-layout-id`, en `/admin` y
  en `/layout-builder.js`. `the_editor_is_five_bands_and_three_zones_between_them` es
  rojo en el árbol anterior en `builder-dialog` (no había zonas) y, con las zonas ya
  escritas, en cuanto `.builder-body` deje de ser `13rem minmax(0,1fr) 13rem`, en
  cuanto una de las dos barras laterales deje de desplazarse sola o en cuanto la
  fila de las tres zonas empiece a desplazarse como un todo. Nombra además el
  `import` de `createComponent` y `renderStage`, para que la vista no se pueda
  sustituir por un dibujo propio.
  `the_editor_lists_the_catalogue_and_gives_one_layout_to_the_device` es rojo en el
  árbol anterior en `fetch('/api/layouts')` (el editor no leía el catálogo) y
  después si desaparecen las dos marcas, `data-builder-layout`, `+ Nuevo layout`, la
  carga por `/api/layouts/:id`, el `POST` a la ruta de ajustes con `{layout: model.id}`
  o la condición que deshabilita el botón; conserva además importar, exportar,
  arrastrar, `applyCode`, el `POST /api/layouts` y `_refreshLayouts`. La lista de
  controles retirados que dejó T21 (`editName`, `<select`…) se mantiene en el primer
  test.
- **CSS y caché.** `./web/build-css.sh` regeneró la hoja con el motor fijado y
  `sha256=67ed8599a6c5c72f553276d2f36d5c0060e8dbde58831631e0bbdb3e406541a0`. Sólo
  se escribe CSS nuevo para las cinco bandas y las entradas de la barra lateral; las
  fichas, la rejilla y los tiradores conservan su estilo. `CACHE_NAME` sube de
  `mando-v23` a `mando-v24`. `node --check` limpio en `web/layout-builder.js` y en
  `web/sw.js`, y en el script en línea de `web/admin.html` extraído a un fichero
  temporal para pasarlo por la misma comprobación.
- **Verificación.** `cargo run -p xtask -- ci` verde con **289 tests** (25
  `mando-app`, 5 de AppImage, 11 de instalador, 1 de sonda real, 24 `mando-core`,
  24 `mando-input`, 9 de integración de `mando-input`, 92 unitarios de
  `mando-server`, 12 de admin, 25 de estáticos y QR, 8 de descubrimiento, 3 de
  `health`, 10 de layouts, 3 de logo, 2 de mando, 3 de rumble, 6 de status, 1 de
  avisos, 25 de WebSocket), con `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios y sin ningún `#[allow]`
  nuevo. El árbol se deja sin commitear por indicación del encargo.
- **Lo que no se pudo comprobar.** No hay navegador en esta máquina ni en CI: el
  reparto en pantalla (que las dos barras midan 13rem, que la paleta quepa en 13rem
  sin desbordar, que la vista no aplaste la rejilla en una ventana estrecha), el
  arrastre real de una ficha, el `pointerenter` que enseña el control en la vista y
  el cierre del modal tras `Usar en este mando` están afirmados sobre el fichero
  servido, no observados. El canal `/ws/admin` y la ruta de ajustes sí tienen test
  propio; el pegamento entre el editor y la tarjeta, no.

**L52 (T24, corrección: la rejilla vuelve a dibujarse como el editor de siempre,
2026-12-06):** El encargo fue concreto: la rejilla no se parecía a la del editor
anterior y había que mirarla, no leerla. Se miró con Chrome 159 headless
(`--headless=new`, `--remote-debugging-port=9342`), sirviendo el árbol con
`XDG_CONFIG_HOME` de usar y tirar, un teléfono falso por `/ws` que manda
`device_info` con `layout: default`, y `/admin` conducido por CDP
(`Runtime.evaluate` para pulsar, `Page.captureScreenshot` para mirar). El mismo
navegador y la misma ventana enseñaron las dos versiones: la de `HEAD`, servida
por intercepción (`Fetch.fulfillRequest` con el contenido de
`git show HEAD:web/layout-builder.js`), y la de este árbol.

- **Qué era la diferencia: tamaño, no dibujo.** El código de la rejilla es el
  mismo —`renderPreview`, las celdas, los tiradores, `applyCode` y el arrastre no
  cambiaron; el `diff` de la función sólo encuentra un comentario y la llamada a
  `renderStage()`—, y las dos versiones dibujan los mismos componentes con los
  mismos estilos calculados. Lo que cambia es el ancho: el editor de `HEAD` tenía
  la rejilla en **1056×507** (modal de 1100), y el de las cinco bandas la tenía en
  **922×443**, porque las dos barras laterales de 13rem se llevan 416 px del modal
  y el modal está topado a 88rem. Comparadas las dos capturas de la rejilla
  escaladas al mismo tamaño, la diferencia media por canal era **0,38/255** y sólo
  el 0,1 % de los canales pasaba de 24: la misma imagen, más pequeña.
- **Por qué eso se ve como otro dibujo.** Los componentes no son fluidos por
  dentro: el punto del joystick son 8 px fijos, las letras de cara salen de
  `clamp(20px, 5vw, 36px)`, las barras del D-pad son SVG de 50 px y los iconos de
  SELECT/START de 30. Al estrecharse la rejilla, las cajas menguaban y su interior
  no, así que el mismo código dejaba de guardar las proporciones del editor que el
  usuario aprobó. Medido: a 1024 px de ventana la rejilla pasaba de 932 a 527 px,
  un 43 % menos.
- **Qué se cambió.** La rejilla se dibuja a **1060×508**, el tamaño que tenía (doce
  columnas de 88,3 px), y se ajusta a la columna con **un** `transform: scale()`:
  `GRID_WIDTH = 1060`, `scale = Math.min(1, frame.clientWidth / GRID_WIDTH)`, el
  lienzo `#builder-grid` con `transform-origin: top left`, y `#builder-preview`
  queda como marco con la altura ya escalada. Todo lo demás (componentes, celdas,
  aro de selección, tiradores, overlay de redimensionado) vive dentro del lienzo,
  así que se escala con él y los componentes escalan con su área. La aritmética del
  puntero pasa a medir la caja pintada (`bbox.width / 12`, `bbox.height / 6`) en
  `computeNewRect`; `positionOverlay` y `renderHandles` siguen en píxeles del
  dibujo porque son hijos del lienzo transformado.
- **Comprobado tras el cambio.** La diferencia de píxel contra la rejilla de
  `HEAD` baja a **0,23/255** y **199** canales por encima de 24 (0,02 %); los
  sticks miden 305 y 228 px pintados, que con `matrix(0.869811, …)` son 349 y 262
  del dibujo, exactamente los de `HEAD`. Se condujo además un redimensionado real
  sobre el tirador derecho: arrastrado dos columnas a la izquierda el stick
  izquierdo pasa de 305 a 228 px (válido, aro azul); arrastrado hacia la columna
  del `SE`, el aro se pone rojo y el modelo no cambia. El clic en una celda
  atravesando la transformación selecciona el área correcta (clic en el centro del
  stick izquierdo → el escenario dibuja `LS`).
- **Las cuatro interacciones, conducidas y no leídas.** (1) Pulsar `Shooter` en la
  barra lateral carga su cuerpo en la rejilla (`Nombre: Shooter`) y las marcas
  quedan donde deben: `Xbox` conserva `En uso` y `Shooter` recibe `Editando`; al
  abrir, el layout del mando lleva las dos marcas a la vez. (2) `+ Nuevo layout`
  deja la rejilla sin componentes (`0` `mando-*`), el nombre vacío y `Usar en este
  mando` deshabilitado, con la marca `En uso` intacta en el layout del mando.
  (3) `Usar en este mando` está deshabilitado con el layout del mando cargado
  (`default`) y habilitado al elegir `Racing`. (4) Señalar `LS` en la paleta pone
  `LS · Joystick Izquierdo` en el pie del escenario y un `mando-joystick` dentro;
  señalar `PD` pone un `mando-pad`; al salir el puntero el escenario vuelve a la
  selección (vacío si no hay ninguna).
- **La captura de 1440×900.** El editor abierto: cabecera con `Nombre: Xbox`,
  `Importar`, `Exportar` y `✕`; barra lateral izquierda con `LAYOUTS`, `+ Nuevo
  layout` y trece entradas, `Xbox` con `En uso` y `Editando`; la rejilla en el
  centro con `LT`/`LB`/`RB`/`RT` arriba, los dos sticks, `SELECT`/`START` y `A`/`B`/
  `X`/`Y` en sus colores, con las proporciones del editor de siempre; barra derecha
  con el escenario vacío pidiendo un control y las dieciocho fichas más el
  borrador; pie con `Cancelar`, `Guardar` y `Usar en este mando` deshabilitado.
- **Lo que sigue viéndose mal, dicho tal cual.** (1) La columna central deja un
  hueco muerto bajo la rejilla (unos 145 px a esta altura): el modal crece hasta la
  lista del catálogo, que es más alta que la rejilla, y la zona de la rejilla no se
  centra. (2) `+ Nuevo layout` deja el nombre con su marcador de posición
  (`Mi Layout`), que se lee como si ya estuviera puesto aunque el valor esté vacío.
  (3) El borrador de la paleta cae solo en su última fila. (4) Con un control en el
  escenario se ven dos esquinas redondeadas concéntricas, la de la caja del
  escenario y la del propio componente. Nada de eso toca a la rejilla y no se
  arregló para no reestilizar lo que el encargo dio por bueno.
- **Verificación.** `cargo run -p xtask -- ci` verde con **290 tests** (26 de
  estáticos y QR: el nuevo
  `the_grid_drawing_is_scaled_to_the_column_it_sits_in`, rojo antes del cambio en
  `const GRID_WIDTH = 1060`), `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios, sin `#[allow]` nuevo.
  `./web/build-css.sh` deja la hoja en el mismo `sha256`
  (`67ed8599…541a0`): el cambio no añade ni quita clases. `CACHE_NAME` sube a
  `mando-v25`. `node --check` limpio en `web/layout-builder.js` y `web/sw.js`, y en
  el script en línea de `web/admin.html` extraído a un temporal. Servidor y
  navegador de la prueba se matan por PID exacto.

**L53 (T24: la paleta enseña el control de verdad, borrar es de la selección y la
caja de composición es 16:9, 2026-12-06):** Tres correcciones pedidas tras verlo en
el navegador. Se verificaron conduciendo Chrome 159 headless por CDP —
`XDG_CONFIG_HOME` de usar y tirar, teléfono falso por `/ws` con `layout: default`,
`/admin`, el botón de layout de la tarjeta — y con capturas a 1440×900, 1280×800 y
1024×700.

- **La paleta dibuja el control, no un código.** Cada fila se construye con
  `createComponent(code)`, la misma fábrica que la rejilla usa por área: `PD` es un
  `mando-pad` en modo `dpad`, `AY`/`AB`/`ABX` son `mando-pad` en `abxy`/`ab`/`abx`,
  `BA`/`BB`/`BX`/`BY`/`LT`/`LB`/`RB`/`RT`/`L3`/`R3`/`SE`/`ST` son `mando-button` y
  `LS`/`RS` son `mando-joystick`. El control se construye a 120×75 y la hoja lo
  escala a 72×45 (`transform: scale(.6)`, `transform-origin: 0 0`) dentro de
  `.builder-palette-drawing`, con el código y el nombre corto al lado
  (`.builder-palette-code` / `.builder-palette-name`). La fila es `draggable` y
  `setDragImage` recibe esa misma caja: la imagen que se arrastra es el dibujo real,
  no un chip. Comprobado en el navegador: la llamada registrada recibe
  `.builder-palette-drawing` y su hijo es el `mando-button` del código; el
  `text/plain` que viaja es el código.
- **El borrador sale de la paleta y borrar pasa a la selección.** El «chip» de
  borrar ya no existe; en su lugar están las tres vías, todas sobre la misma
  `clearRect(rect)`: el control rojo en la esquina del aro (`#builder-delete-area`,
  dentro del lienzo, así que se escala con el dibujo), el doble clic sobre un área
  con código y la tecla `Delete` con un área seleccionada. La tecla se ignora
  cuando el foco está en un `input`, y su escucha muere con el editor: el modal usa
  un `AbortController` (`lifecycle`) que se aborta al cerrar por `✕`, `Cancelar`,
  guardar o «Usar en este mando», y abrir un segundo editor cierra el primero para
  que no queden escuchas vivas.
- **La caja de composición es 16:9 y manda la altura.** `#builder-preview` lleva
  `.builder-frame` (`aspect-ratio: 16/9`, `margin: auto`) y el script le fija ancho
  y alto: 16:9 desde la columna, y si la ventana da menos altura de la que pide, se
  **estrecha** en vez de aplastarse. El dibujo (1060×509, dos cuadrados de ancho por
  uno de alto) se ajusta por ancho dentro de la caja y se centra en ella: lo que
  sobra es el letterbox, repartido a partes iguales. La fila del medio toma
  exactamente `alto + padding` de la caja (`bodyEl.style.height`), así que el modal
  se ajusta a la rejilla y no a la lista del catálogo.
- **Medido en el navegador, tres ventanas.** Caja y proporción: **924×520**
  (1,7769; |w − h·16/9| = **0,44 px**) a 1440×900; **771×434** (1,7765; **0,56 px**)
  a 1280×800; **525×295** (1,7797; **0,56 px**) a 1024×700. Centrado: 14 px de hueco
  arriba y 14 px abajo entre la caja y su fila en las tres ventanas (es el padding
  de la zona, simétrico). Letterbox dentro de la caja: **38 / 38,3**, **32 / 31,8**
  y **21 / 21,9** px. Altura: la fila mide 548 px a 1440 (= 520 de caja + 28 de
  padding) y el modal 658,6 px, frente a los 725 de la entrega anterior: **el hueco
  muerto de 145 px bajo la rejilla ya no existe**, el espacio que queda es el
  padding y el letterbox.
- **Lo que apareció al arrastrar.** Se arrastró `L3` (no está en el layout `default`)
  sobre la celda del `SE`: el `text/plain` fue `L3`, la imagen de arrastre el
  `mando-button` real, y en la rejilla el `SE` pasó a un `mando-button` con
  `gridArea: L3`. El resto de las áreas no se movió.
- **Las tres formas de borrar, conducidas una a una.** Con el layout `default`
  abierto: el control de la esquina quitó `LT`; el doble clic (dos
  `mousePressed`/`mouseReleased` con `clickCount` 1 y 2) quitó `RB`; la tecla
  `Delete` con `RT` seleccionada quitó `RT`. En los tres casos la diferencia entre
  los códigos de antes y los de después es exactamente ese código, y las demás
  áreas conservan su `gridArea` y su caja.
- **Tests nuevos y qué los pone rojos.**
  `the_palette_draws_the_control_it_offers` es rojo en el árbol anterior en
  `function paletteRow(code)` y en `const control = createComponent(code)` (la
  paleta sólo escribía `btn.textContent = code`), y vuelve a serlo si la fila
  pierde el nombre, la caja de 72×45 o el `setDragImage` con el dibujo.
  `deleting_belongs_to_the_selection_and_the_palette_has_no_eraser` es rojo antes en
  `function clearRect(rect)` y otra vez si vuelve el borrador (`'Borrar área'`,
  `eraser`, `applyCode('--')`) o si desaparece alguna de las tres vías o la guarda
  del `input`.
  `the_composition_frame_is_sixteen_by_nine_and_the_modal_hugs_it` es rojo antes en
  `const FRAME_RATIO = 16 / 9` y en `bodyEl.style.height`, y otra vez si la hoja
  pierde `aspect-ratio:16/9` o el `margin:auto` de la caja.
- **CSS y caché.** `./web/build-css.sh` regenera la hoja con las reglas nuevas
  (`.builder-frame`, `.builder-palette-entry/-drawing/-canvas/-text/-code/-name`,
  `.builder-delete`) y sale con
  `sha256=7a19cf4fe98bdf60cb1ef80ac743676c4ef6f2e6c344e77d096e61806496c6b8`.
  `CACHE_NAME` sube a `mando-v26`. `node --check` limpio en
  `web/layout-builder.js` y `web/sw.js`.
- **Verificación.** `cargo run -p xtask -- ci` verde con **293 tests** (29 de
  estáticos y QR), `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios, sin `#[allow]` nuevo.
  Servidor y navegador de la prueba se matan por PID exacto.
- **Lo que sigue viéndose mal, dicho tal cual.** (1) Las filas de `mando-button` de
  la paleta se leen muy apagadas: el botón en reposo del teléfono es tinta al 25 % y
  así se queda en el sidebar; es el control real, pero de cerca parece vacío.
  (2) El borde inferior de la paleta corta una fila a media altura (la columna
  desplaza; las barras están ocultas por `--hide-scrollbars`). (3) El letterbox de
  la caja es negro puro contra el `#151515` del modal, así que se lee como un paspartú
  oscuro arriba y abajo, no como el fondo del dibujo. (4) El escenario de la barra
  derecha sigue siendo una caja 3:2: un joystick real dentro se ve estirado respecto
  a la rejilla. Nada de esto se toca sin un encargo.

**L54 (T24, remate: fuera el escenario, el modal centrado con margen y la paleta en
tinta llena, 2026-12-06):** Tres cosas que seguían sin ser lo pedido, vistas en una
captura real de 1440×900 y corregidas mirando otra vez con Chrome 159 headless por
CDP (`XDG_CONFIG_HOME` de usar y tirar, teléfono falso por `/ws`, `/admin`, el botón
de layout de la tarjeta).

- **El escenario ya no existe.** La barra derecha es la paleta de arriba abajo: se
  fueron el `div#builder-stage`, su pie `#builder-stage-label`, la ayuda
  `Selecciona un control para verlo aquí.`, la función `renderStage`, la variable
  `pointedCode` y los `pointerenter`/`pointerleave` de las filas que la movían. Los
  estados que la rejilla sí necesita (`selCode`, `selRect`, `dragFromRect`) se
  quedan donde estaban. Comprobado en el DOM servido: `#builder-stage`,
  `.builder-stage`, `.builder-stage-label` y `.builder-stage-hint` no existen (la
  sonda devuelve `stageExists: false`), el primer hijo de `.builder-side-right` es
  `#builder-palette`, la primera fila es `PD` y el texto de la ayuda no aparece en
  ninguna parte de la barra (`hintAnywhere: false`).
- **El modal flota centrado, con margen de verdad.** La capa pasa de
  `align-items:center` sin relleno a `padding: 24px; overflow: auto`, y el panel se
  centra con `margin:auto` y `max-height:100%`: nunca toca el borde y, si la ventana
  es más baja que el panel, el borde superior sigue alcanzable porque la capa
  desplaza. El alto que pide el script también respeta ese margen:
  `room = innerHeight − 2·24 − cabecera − pie − padding`, así que la fila del medio
  nunca pide más de lo que queda. Medido: **top 120,7 px** a 1440×900 (fondo
  120,7), **113,7** a 1280×800 (fondo 113,7) y **135,2** a 1024×700 (fondo 135,2), y
  la cabecera del panel (y 24, alto 34) queda **entera y visible** en las tres.
- **La paleta se lee.** Los componentes conservan su tinta de reposo —un botón del
  teléfono en reposo va al 25 %, y así debe seguir en la rejilla— pero la fila de la
  paleta la levanta con dos reglas acotadas, sin tocar los componentes:
  `.builder-palette-drawing .mando-btn { color: var(--color-text) }` y
  `.builder-palette-drawing .face-btn-ref { opacity: 1 }`. Medido en el navegador:
  las etiquetas de los `mando-button` pasan de `rgba(229,229,229,0.25)` a
  `rgb(229,229,229)` y las letras de cara de `opacity 0,25` a `opacity 1`; en la
  captura a 2× se leen `PD` (D-pad), `AY` (Y/X/A/B en color), `AB` (A+B), `ABX`
  (B/X/A), `BA`, `BB`… ya sin marcas de agua. La hoja sigue llevando
  `color:#e5e5e540` para `.mando-btn`, que es la prueba de que la rejilla no cambió.
- **Lo que no se tocó sigue midiendo igual.** La caja de composición conserva
  16:9: **924×520** (1,7769; error 0,44 px) a 1440×900, **771×434** (1,7765;
  0,56 px) a 1280×800 y **518×291** (1,7801; 0,67 px) a 1024×700, con letterbox
  simétrico (38/38,3, 32/31,8 y 21/21,3 px). Las tres formas de borrar se
  condujeron otra vez sobre el layout `default`: el control de la esquina quitó
  `LT`, el doble clic quitó `RB` y la tecla `Delete` quitó `RT`, dejando el resto
  de los códigos intactos.
- **Tests nuevos y qué los pone rojos.**
  `the_editor_is_five_bands_and_three_zones_between_them` gana los marcadores de lo
  que ya no está (`builder-stage`, `builder-stage-label`, `builder-stage-hint`,
  `function renderStage`, `pointedCode`, la ayuda) y exige `right.append(palette)`:
  rojo en cuanto vuelva a montarse una caja encima de la paleta.
  `the_editor_floats_centred_with_a_margin_around_it` (nuevo) es rojo antes en
  `const OUTER_MARGIN = 24` y otra vez si la capa pierde `padding`/`overflow:auto`,
  si el panel pierde `margin:auto` o `max-height:100%`, o si la cuenta del alto deja
  de restar el margen dos veces.
  `the_palette_draws_its_controls_at_full_ink` (nuevo) es rojo antes en
  `.builder-palette-drawing .mando-btn` y `.builder-palette-drawing .face-btn-ref`,
  y también si la tinta de reposo del componente desaparece de la hoja (la regla no
  puede haberse aplicado a la rejilla).
- **CSS y caché.** `./web/build-css.sh` deja la hoja en
  `sha256=699d53de3403265931a104380353852c0c916079d3f7ed8d6b4fce65d1adb758`.
  `CACHE_NAME` sube a `mando-v27`. `node --check` limpio en
  `web/layout-builder.js` y `web/sw.js`.
- **Verificación.** `cargo run -p xtask -- ci` verde con **295 tests** (31 de
  estáticos y QR), `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios, sin `#[allow]` nuevo.
  Servidor y navegador de la prueba se matan por PID exacto.
- **Lo que sigue viéndose mal, dicho tal cual.** (1) El letterbox de la caja sigue
  siendo negro puro contra el `#151515` del modal, así que se lee como paspartú
  oscuro arriba y abajo del dibujo. (2) La columna de la paleta corta una fila a
  media altura en su borde inferior (desplaza, con las barras ocultas por
  `--hide-scrollbars`). (3) Con menos altura de ventana el margen se mantiene pero la
  cabecera del panel deja de verse: medido a 1440×500 (lo que da
  `--window-size=1440,700` en headless) el panel mide 452, sus márgenes son 24/24 y
  la caja se estrecha a 560×315 (1,7778; 16:9 intacto), con la cabecera detrás del
  panel porque no hay sitio. En 700, 800 y 900 de alto sí se ve entera. (4) Las etiquetas de los `mando-button` se leen
  en gris claro (la opacidad 0,9 del propio componente), no en blanco.

**L55 (T25: ajustes globales, idioma del panel y el pie del modal, 2026-12-07):**

- **Un diccionario, dos columnas iguales.** `web/i18n.js` es el único módulo de
  textos del panel: `LOCALES = ['es-ES', 'en']`, `DEFAULT_LOCALE = 'es-ES'`,
  `setLocale()`, `t(key, values)` y `applyTranslations(root)`. El diccionario lleva
  **81 claves en cada columna** y las dos listas son idénticas (lo comprueba un
  test), con `es-ES` como respaldo cuando a una columna le falta una clave:
  `t()` cae a `DICTIONARY[DEFAULT_LOCALE][key]` antes que devolver el identificador.
  El español es exactamente el que estaba escrito; el inglés es su traducción, frase
  por frase. `setLocale` escribe además `<html lang>`, que es lo que pronuncia un
  lector de pantalla.
- **Qué está traducido y qué no.** Traducido entero: `web/admin.html` (cabecera,
  estado, estado vacío, diálogo de conectar, modal de ajustes), `web/layout-builder.js`
  (editor, paleta con los 18 nombres de control, marcas `En uso`/`Editando`, pie y sus
  avisos) y `web/components/mando-preview.js`. El marcado no guarda ni una frase: cada
  nodo lleva `data-i18n`/`data-i18n-title`/`data-i18n-aria-label`/`data-i18n-html`, y
  el script pide todo por `t()`. **No** está traducida la app del teléfono
  (`web/index.html`, `mando-gamepad.js` y el resto del frontend táctil): se queda en
  español, entera, y así se dice aquí en vez de dejarla a medias. Tampoco se traducen
  las frases que manda el servidor (avisos de tarjeta, errores de las rutas: son la
  voz del producto y llegan verbatim, en español), ni los nombres del catálogo de
  layouts (`Xbox`, `Mario Kart`…), que son datos, ni `mDNS`, que es el nombre de un
  protocolo. Los dos endónimos del selector —`Español (España)` y `English`— sí están
  en el diccionario, con el mismo valor en ambas columnas: un idioma se nombra a sí
  mismo.
- **La ruta de ajustes y su forma.** Una sola ruta, `/api/settings`, con `GET` y
  `POST` en el mismo camino (como `/api/layouts`), porque el modal necesita leer y
  escribir **el mismo** objeto y así no hay dos formas que puedan divergir:
  `{"language":"es-ES","soundEnabled":true,"vibrationEnabled":true,"defaultLayout":"default"}`.
  `GET` devuelve los cuatro; `POST` acepta cualquier subconjunto y contesta con los
  cuatro ya aplicados, de modo que el panel pinta lo que el servidor guardó y nunca lo
  que esperaba. Se eligió `POST` sobre `PUT` porque el cuerpo es un parche: un campo
  omitido conserva su valor, igual que en `/api/clients/:id/settings`. La validación
  es la misma que la de la ruta por dispositivo y ocurre **antes** de tocar nada: un
  layout que el catálogo no sirve es un `400` con `El layout no-existe no existe`, y
  un idioma fuera de `LANGUAGES` otro `400` con `El idioma fr no está disponible`. La
  escritura es todo o nada: si el archivo falla, la memoria vuelve a los valores
  anteriores y la respuesta es un `500` con su frase en español.
- **Cómo recibe los valores un mando nuevo.** `Session::with_pad` ya no arranca con
  `true, true` ni con el layout integrado: recibe un `config::Defaults`
  (`layout`, `sound_enabled`, `vibration_enabled`) que `SessionManager::assign` toma
  del estado **en el instante de la conexión**. Un mando que ya eligió layout lo
  conserva: al llegar su `device_info` sigue mandando `remembered_layout`, que se
  aplica después y por encima del valor por defecto. Y cambiar un valor por defecto
  **no** toca a nadie que ya esté conectado: la ruta no recorre sesiones ni empuja
  `settings`; lo que viene se aplica al siguiente, que es lo que el test
  `changing_a_default_does_not_alter_a_connected_device` mide esperando 200 ms de
  silencio en el socket abierto.
- **Compatibilidad del archivo.** `language`, `sound_enabled` y `vibration_enabled`
  son opcionales (`#[serde(default)]`): un `config.toml` que solo tenía
  `default_layout` y `[devices]` carga tal cual, con `es-ES`, sonido y vibración en
  marcha y el layout que el archivo ya nombraba, y **no se reescribe al arrancar**
  (aserción byte a byte). Un idioma que el diccionario no habla se normaliza a
  `es-ES` al leer, igual que un `default_layout` vacío. Los cuatro valores se
  serializan por encima de `[devices]`, o el archivo dejaría de ser TOML. Sigue
  intacta la escritura atómica con renombrado.
- **El modal, visto en el navegador.** Chromium headless por el protocolo DevTools,
  a 1440×900, contra un `serve` propio en el puerto 7399 y un `XDG_CONFIG_HOME`
  temporal. La cabecera ya no lleva versión: mide 41 px de texto —`Mando` y nada
  más—. El modal abre centrado, con `Idioma` (`Español (España)`), `Sonido al pulsar
  los botones`, `Vibración al pulsar los botones` y `Disposición por defecto` (el
  selector muestra `Xbox`, que es el nombre de catálogo de `default`), y al pie la
  marca de `/logo.svg` y `Versión v0.1.0`, separados por una línea. Medido en vivo:
  cambiar el layout a `racing` deja `defaultLayout:"racing"` en `GET /api/settings`;
  pulsar el sonido lo deja en `aria-pressed="false"` y `soundEnabled:false`; cambiar
  el idioma a `English` repinta el panel entero en el sitio —`Settings`, `Language`,
  `Sound when pressing the buttons`, `Default layout`, `+ Add`, `Online`,
  `Version v0.1.0`— sin recargar. Un `POST` con `no-existe` contesta `400` con
  `El layout no-existe no existe`. Las capturas están en `/tmp/mando-modal-es.png`
  y `/tmp/mando-modal-en.png`. La versión que la cabecera soltaba es la que iba
  escrita al lado de `Mando`; la que sigue dentro del panel de la píldora de estado
  (T18) se queda, porque ese panel es la ficha del servidor y su contrato está
  pinchado por un test anterior.
- **Tests nuevos y qué los pone rojos.**
  `the_global_defaults_round_trip_through_the_file` (config): rojo si se olvida
  escribir una clave o si se serializa debajo de `[devices]`.
  `a_file_without_the_new_keys_loads_with_spanish_and_both_feedback_on`: rojo si las
  claves pasan a obligatorias o su valor por defecto no es `es-ES`/`true`/`true`.
  `a_language_the_dictionary_cannot_speak_falls_back_to_spanish` y
  `a_failed_write_of_the_global_defaults_keeps_the_previous_values`: rojo si se
  acepta cualquier idioma o si no se restaura la memoria al fallar la escritura.
  `a_change_that_asks_for_what_is_already_there_does_not_touch_the_file`: rojo si
  cada lectura de la ruta escribe el archivo. `tests/settings.rs` (nueve):
  `the_global_defaults_round_trip_through_one_settings_route`,
  `a_new_device_receives_the_global_defaults` (rojo, comprobado, al volver a
  `sound_enabled: true` en `Session::with_pad`),
  `a_device_with_a_remembered_layout_keeps_it_over_the_global_default`,
  `changing_a_default_does_not_alter_a_connected_device` (rojo si la ruta empuja los
  valores a las sesiones vivas),
  `a_default_layout_the_catalogue_cannot_serve_is_a_400_and_the_file_keeps_its_bytes`
  (rojo, comprobado, al quitar la comprobación del catálogo: contestaba `200`),
  `a_language_outside_the_dictionary_is_a_400`,
  `the_chosen_language_is_served_to_the_panel_and_survives_a_restart`,
  `a_file_written_before_these_keys_existed_still_serves_the_defaults` y
  `a_device_still_gets_the_global_defaults_when_the_catalogue_holds_the_layout`.
  En `tests/assets.rs`: `the_panel_is_translated_by_one_dictionary_with_two_matching
  _locales` es rojo mientras falte `/i18n.js` (`404`) y, ya con el módulo, si una
  columna pierde una clave, si desaparece el respaldo a `es-ES` o si una frase se
  queda en el marcado; `the_settings_modal_carries_the_three_controls` y
  `the_settings_modal_carries_the_mark_and_the_version_at_its_foot` son rojos en el
  árbol anterior (no había `settings-language`, ni toggles, ni pie) y
  `admin_header_carries_the_source_pill_and_never_the_version` es rojo mientras
  `app-version` siga en la cabecera. Las aserciones que miraban literales españoles
  (`'Cancelar'`, `'En uso'`, `aria-label="Añadir un dispositivo"`…) ahora exigen la
  clave del diccionario, que es más estricto: la frase y la clave tienen que existir
  en las dos columnas.
- **Comprobación diferencial.** El árbol base (`git archive HEAD`) y este cambio
  compilados por separado y servidos en paralelo: `/health`, `/api/status`,
  `/api/clients`, `/api/layouts` y el `hello` del teléfono salen **byte a byte
  iguales** (normalizando puerto y hora); la única diferencia es `/api/settings`, que
  antes era `404` y ahora es `200`. El protocolo del móvil no cambió.
- **CSS y caché.** `./web/build-css.sh` deja la hoja en
  `sha256=fae1b939f9a1325ee7c9ec9e720de526ed16c6c8987c81dabfda25097a552172` y añade solo las cuatro utilidades que el modal y su pie
  piden —el icono del pie, el ancho mínimo de los dos selectores y el aire del borde
  superior— sin perder ninguna de las anteriores (252 → 256 reglas, 28206 → 28383
  bytes). No se
  nombran aquí a propósito: escribir una clase en este documento la mete en la hoja,
  porque Tailwind barre el repositorio entero. `CACHE_NAME` sube a `mando-v32`.
  `node --check` limpio en `web/i18n.js`, `web/layout-builder.js`,
  `web/components/mando-preview.js`, `web/sw.js` y en el módulo en línea de
  `admin.html` (extraído a un `.mjs` temporal). Nada de `#[allow]` nuevo, nada de
  `unsafe`.
- **Verificación.** `cargo run -p xtask -- ci` verde con **312 tests** (97 de
  `mando-server` en unidad, 213 entre sus doce binarios de integración —34 de
  estáticos, 25 de WebSocket, 12 de panel, 9 de ajustes globales—, 24 de
  `mando-core`, 33 de `mando-input` y 42 de `mando-app`), `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios. Servidor, navegador y
  servidores de la diferencial se matan por PID exacto.
- **Lo que sigue sin traducir, dicho tal cual.** (1) La app del teléfono. (2) Las
  frases que el servidor devuelve en los `error` y en los `notice` de tarjeta llegan
  en español aunque el panel esté en inglés: traducirlas exige un idioma por
  petición o un código de error en el protocolo, y no se ha inventado aquí. (3) Los
  nombres del catálogo de layouts son datos del usuario y no se traducen nunca.

**L56 (T26: guardar un layout abierto reescribe su entrada, 2026-12-07):** el
guardado del editor deja de inventarse la identidad del layout a partir del nombre.

- **Reproducción, antes de tocar nada.** Servidor `serve --port 7399` con
  `XDG_DATA_HOME` y `XDG_CONFIG_HOME` temporales, Chromium headless por el protocolo
  DevTools a 1440×900 y un mando real por `/ws` (un `device_info` con
  `layout: "racing"`) para que el panel tuviera tarjeta. Caso `default`, el que se
  llama `Xbox`: la tarjeta abre el editor en `Xbox` con la marca `Editando` en
  `default`, un clic en una celda, un clic en la fila `PD` de la paleta y `Guardar`.
  Lo que salía: `POST /api/layouts` con `{"id":"xbox","name":"Xbox","areas":[…]}` y
  `201`; `GET /api/layouts` después con **diez** entradas, la nueva `xbox|Xbox` al
  lado de `default|Xbox`; `GET /api/layouts/default` con las áreas de serie —la
  edición no había llegado ahí— y `GET /api/layouts/xbox` con la edición. `racing`
  fue la excepción que engaña: su nombre en minúsculas es exactamente su propio
  identificador, así que el mismo defecto escribía `racing` y no se notaba. Cuatro de
  los nueve integrados sí se duplicaban: `default` → `xbox`, `arcade-dpad` →
  `arcade-d-pad`, `fighter-dpad` → `fighter-d-pad` y `gameboy-dpad` →
  `gameboy-d-pad`; los otros cinco tienen un nombre cuyo derivado coincide con su id.
- **Causa.** `web/layout-builder.js:809` en el árbol anterior: el manejador de
  `Guardar` hacía `const id = name.toLowerCase().replace(…, '-')…` e ignoraba el
  `model.id` que el editor llevaba desde que se abrió. El nombre que entraba ahí
  venía de `nameInput.value.trim() || t('builder.namePlaceholder')`, así que vaciar
  el campo empujaba un identificador sacado de un texto traducido —`mi-layout` en
  es-ES y `my-layout` en en—, que es la misma derivación con otro disfraz.
- **Dos sitios más de la misma familia.** `selectLayout` hacía
  `model.id = data.id || id` y `openLayoutEditor` (`web/admin.html`) entregaba el
  cuerpo del fichero tal cual. El catálogo se indexa por el nombre de fichero (T10)
  y un fichero de usuario cuyo `id` interno no coincida con su nombre está admitido a
  propósito, así que ese layout se habría guardado en un identificador que la propia
  ruta del layout contesta `404`.
- **Qué es la identidad de un guardado.** Un layout abierto del catálogo guarda con
  `PUT /api/layouts/{id}`: la identidad viaja en la ruta y el cuerpo es
  `{name, areas}`, sin id. Crear sigue siendo `POST /api/layouts` con
  `{id, name, areas}`, y el único layout que deriva un identificador del nombre es el
  que no se ha guardado nunca, una vez. Un `PUT` de un id que el catálogo no puede
  servir es un `404`: una edición no crea entradas, que sería el mismo accidente con
  otra forma. Un fichero importado es fuente, no identidad: conserva su id sólo si el
  catálogo ya lo sirve y, si no, se guarda como layout nuevo.
- **El nombre es dato; renombrar no mueve la identidad.** Cambiar el campo reescribe
  el mismo fichero con el nombre nuevo, sin crear nada al lado y sin tocar ninguna
  otra entrada. En un layout que creó el usuario, el catálogo enseña el nombre nuevo;
  en un identificador integrado sigue enseñando el de serie —la regla de T10 no se
  toca—, mientras que `GET /api/layouts/{id}`, que es lo que leen el editor y el
  móvil, sirve el nombre nuevo. Un nombre en blanco se rechaza (`400 El nombre del
  layout no puede estar vacío`) en vez de sustituirse por el marcador del campo: con
  el nombre como dato, esa sustitución sería renombrar por la espalda al vaciar una
  caja.
- **Servidor.** `layouts::is_valid_name` (el nombre no puede estar vacío, comprobado
  también dentro de `save`, como ya se hacía con el id), `LayoutEdit` (el cuerpo de
  una edición, sin id), la ruta `PUT` con su comprobación de catálogo, el aviso de
  que el guardado tapa un integrado compartido con el `POST` y dos ayudantes
  (`layout_refused`, `layout_not_saved`) para que las dos rutas de escritura
  contesten con la misma forma y el mismo español.
- **Tests nuevos y qué los pone rojos.** El rojo se observó en el árbol de `HEAD`
  (`git archive` a un directorio temporal) con estos mismos ficheros de test y el
  código anterior, compilado aparte: los cinco de `tests/layouts.rs` fallaban en
  `405` frente a `200`/`400`, y los dos de `tests/assets.rs` en el marcador que
  falta.
  - `editing_a_catalogue_layout_rewrites_it_and_leaves_one_entry`: rojo con el árbol
    anterior, `left: 405`, `right: 200` (la ruta de edición no existía) y rojo de
    fondo mientras el guardado derive el id del nombre, porque la lista entera de
    identificadores cambia al aparecer la copia.
  - `a_new_layout_is_created_once_and_saved_again_into_the_same_entry`: rojo
    (`405`), y rojo si el segundo guardado escribe otra entrada en vez de reescribir
    la primera.
  - `a_rename_keeps_the_identity_and_stores_the_new_name`: rojo (`405`) y rojo si un
    renombrado crea `mi-racing` o si el nombre no se guarda; fija además que el
    catálogo conserva el nombre de serie de un id integrado.
  - `a_rename_of_a_created_layout_is_what_the_catalogue_shows`: rojo (`405`), rojo si
    el renombrado escribe `otro-nombre`, y es el que fija que un layout creado sí
    enseña el nombre nuevo en la lista.
  - `a_rejected_save_leaves_the_catalogue_byte_identical`: rojo (`405`) en la ruta de
    edición y rojo en el árbol anterior por el nombre en blanco, que allí contestaba
    `201 Created` y dejaba el fichero escrito con `"name": "   "` (observado con un
    test de una sola vez en el árbol base); compara los bytes de todos los ficheros y
    el cuerpo del catálogo antes y después.
  - `the_editor_saves_an_opened_layout_under_its_own_identity` (estáticos): rojo
    mientras falte `const creating = !model.id`, la ruta con el id, el `PUT`, o
    mientras el guardado derive el id del nombre; y rojo si la tarjeta deja de
    entregar al editor el id de la entrada del catálogo.
  - `the_editor_lists_the_catalogue_and_gives_one_layout_to_the_device` (existente):
    sus marcadores del guardado pasan a la forma nueva (`JSON.stringify(draft)`) sin
    perder ninguno de los que ya exigía.
  - `admin_layout_control_opens_the_editor_and_the_picker_is_gone` (existente): el
    marcador del traspaso pasa a `window.openBuilder({ ...data, id: entry.layout },
    device)`. Ningún otro test se debilitó ni se borró.
- **Comprobación diferencial.** El árbol base y este cambio, cada uno con su
  binario, su `XDG_DATA_HOME` temporal y su puerto (7401 y 7399), recibieron las
  mismas 16 peticiones de `POST`, `GET` y `DELETE` sobre layouts —creación válida,
  id que recorre, id con mayúsculas, cuerpo sin campo, cuerpo que no es JSON, tapar
  un integrado, lectura por id, borrado de un integrado, borrado inexistente,
  borrado que recorre y tres listados—: estado y cuerpo **idénticos** una vez
  normalizado el puerto, y el mismo fichero en disco. Lo único nuevo es la ruta de
  edición.
- **El editor, visto en el navegador.** Chromium headless por DevTools contra un
  `serve` propio con `XDG_DATA_HOME` limpio y un mando real por `/ws`:
  - (A) `default`/`Xbox` editado y guardado: el guardado sale como `PUT
    /api/layouts/default` con `{"name":"Xbox","areas":[…]}` y sin id en el cuerpo; el
    catálogo tiene las mismas nueve entradas que antes; `GET /api/layouts/default`
    sirve la edición; en disco queda `default.json` y **no** hay `xbox.json`.
  - (B) `racing` editado y guardado: `PUT /api/layouts/racing`, el catálogo no se
    mueve y `GET /api/layouts/racing` trae el área cambiada.
  - (C) `+ Nuevo layout` llamado `Arcade (D-Pad)`: `POST` con `id`
    `arcade-d-pad`, una entrada más; al reabrirlo desde la barra lateral ofrece
    `arcade-d-pad|Arcade (D-Pad)` y el segundo guardado, con un control más colocado,
    sale como `PUT /api/layouts/arcade-d-pad` y el catálogo sigue con las mismas
    entradas. Repetido con `Nuevo (Juego)`: `POST` una vez, `PUT` la segunda, y
    `GET /api/layouts/nuevo-juego` con los dos controles colocados.
  - (D) renombrar `arcade-d-pad` a `Mi Arcade`: `PUT` del mismo id y la lista pasa a
    `arcade-d-pad|Mi Arcade`, sin entradas nuevas.
  - (E) renombrar `racing` a `Mi Racing`: `PUT`, `GET /api/layouts/racing` contesta
    `racing|Mi Racing` con las áreas que tenía, y la lista sigue diciendo
    `racing|Racing`.
  - (F) nombre en blanco en `shooter`: el `PUT` va con `"name":""`, el servidor
    contesta `400` y el panel avisa `Error: El nombre del layout no puede estar
    vacío`; el catálogo y `GET /api/layouts/shooter` quedan como estaban y el editor
    sigue abierto.
- **CSS y caché.** `./web/build-css.sh` deja la hoja en el mismo
  `sha256=fae1b939f9a1325ee7c9ec9e720de526ed16c6c8987c81dabfda25097a552172`: este
  cambio no añade ni quita ninguna utilidad y `git diff --stat web/styles.css` sale
  vacío también después de escribir este registro. `CACHE_NAME` sube a `mando-v33`
  porque cambian `layout-builder.js` y `admin.html`. `node --check` limpio en
  `web/layout-builder.js`, `web/sw.js` y en el módulo en línea de `admin.html`
  (extraído a un `.mjs` temporal). Nada de `#[allow]` nuevo, nada de `unsafe`.
- **Verificación.** `cargo run -p xtask -- ci` en verde con **318 tests** (97
  unitarios de `mando-server`; 12 de panel, 35 de estáticos, 8 de descubrimiento, 3
  de `health`, 15 de layouts, 3 de logo, 2 de mandos, 3 de rumble, 9 de ajustes
  globales, 6 de estado, 1 de avisos y 25 de WebSocket entre sus binarios de
  integración; 24 de `mando-core`, 33 de `mando-input` y 42 de `mando-app`), con
  `fmt --all --check` y `clippy --workspace --all-targets -- -D warnings` limpios.
  Los 6 tests nuevos son los de arriba; los 312 anteriores siguen verdes. Servidor,
  navegador y servidores de la diferencial se matan por PID exacto.
- **Lo que queda dicho, no arreglado.** (1) Renombrar un layout integrado guarda el
  nombre y lo sirve `GET /api/layouts/{id}`, pero la lista sigue enseñando el nombre
  con el que se compiló, que es la regla de T10 y no se ha tocado aquí: cambiarla
  mueve lo que el catálogo significa. (2) `POST` con el id de un integrado sigue
  tapándolo a propósito —así se clona uno de serie—; lo que ya no ocurre es que el
  editor llegue ahí por accidente. (3) Las áreas se guardan literales: no se valida
  que un código de control exista, porque el servidor no tiene esa lista y
  duplicarla sería una segunda fuente de verdad; lo que se rechaza es el nombre
  vacío, el id imposible y el cuerpo que falta, y todo rechazo deja el catálogo byte
  a byte igual.

**L57 (T27: el cortafuegos deja de mentir en silencio, 2026-12-07):** el panel
decía «En línea», el móvil cargaba la página y no abría el socket, y la causa era
`ufw` tirando 7355 sin ninguna regla. ADR 0004 ya prometía abrir el puerto; esto lo
cumple en los tres sitios donde el usuario puede tropezarse, y por eso lleva tres
piezas y no una.

- **La prueba de que el defecto era real, en este equipo.** `ufw` está activo, y su
  `/etc/ufw/user.rules` lleva hoy la regla que alguien puso a mano después de vivir
  el problema: `### tuple ### allow tcp 7355 0.0.0.0/0 any 0.0.0.0/0 in
  comment=6d616e646f` (`mando`, en hexadecimal). Un `mando serve` de la sesión del
  usuario escucha en 7355. El árbol anterior no decía nada de esto: su `doctor`
  imprimía cinco comprobaciones y ninguna era el cortafuegos (observado con el
  binario del árbol base, que no imprime ninguna línea `cortafuegos`).
- **Los tres resultados, y cómo se detecta cada uno.** El sondeo vive en
  `mando-server::firewall` y lo comparten el `doctor` y la ruta; no hay una segunda
  implementación en el panel. Nunca usa una `shell` ni escala privilegios.
  - `ufw`: si `ufw status` funciona (root), se lee ahí; `Status: inactive` es *sin
    cortafuegos*, y una fila `7355/tcp … ALLOW` (o `LIMIT`, o un rango que lo
    cubra) es *permitido*. Sin root `ufw status` contesta `ERROR: You need to be
    root to run this script`, así que se leen los dos ficheros que lo dicen:
    `/etc/ufw/ufw.conf` (`ENABLED=yes` o es *sin cortafuegos*) y
    `/etc/ufw/user.rules` (las líneas `### tuple ###`). Una regla `udp`, otro
    puerto, o `ALLOW FWD` no permiten el puerto.
  - `firewalld`: `firewall-cmd --state` tiene que decir `running` (si no, no hay
    cortafuegos activo) y `--query-port=7355/tcp` contesta `yes` / `no`. Una
    respuesta vacía —polkit negando la lectura— no es un «no».
  - Sin ninguno de los dos instalados: *sin cortafuegos*, y la comprobación no
    falla.
  - El cuarto estado, `unknown`, existe porque un `ufw` activo con
    `/etc/ufw/user.rules` a 0640 no se puede leer sin privilegios y **ninguna** de
    las dos respuestas sería verdad: decir «permitido» promete un puerto que nadie
    miró, y decir «bloqueado» empuja un comando que quizá no hace falta. Se dice
    «no se pudo comprobar» y se ofrece el comando igual, porque `ufw allow` de una
    regla que ya está es una no-op.
  - El comando que se ofrece es el que el usuario teclea: `sudo ufw allow
    7355/tcp`, y `sudo firewall-cmd --permanent --add-port=7355/tcp && sudo
    firewall-cmd --reload` (las dos mitades en una línea, porque una sin la otra no
    sirve).
- **El instalador.** `open_firewall` añade un bloque al **mismo** `sh -c` con
  privilegios que ya pedía la contraseña una sola vez: la decisión («¿hay uno
  activo?») solo la puede tomar root, que es quien puede leer la configuración de
  ufw. Si no hay `ufw` ni `firewall-cmd` instalados lo dice en una línea y **no
  pide contraseña**. Nunca instala un cortafuegos, nunca desactiva uno y nunca toca
  una regla que no sea suya: la única escritura es `ufw allow <puerto>/tcp` o
  `firewall-cmd --permanent --add-port=<puerto>/tcp` + `--reload`, y solo después
  de comprobar que la regla no está. Reejecutar el instalador no añade una segunda
  regla. Un fallo del cortafuegos no tumba la instalación —el servidor y el panel
  siguen funcionando en localhost—: se informa con su comando y se sigue. El
  resumen final enseña lo que el bloque escribió —no lo que se planeó— y
  nombra el puerto; el resultado viaja por un fichero del directorio temporal
  porque lo escribe root en otro proceso. El puerto es `SERVE_PORT`, que es 7355 y
  lo compara un test con `DEFAULT_PORT` de `mando-server`. El script **no tiene**
  modo `--uninstall`, así que no hay nada que revertir; si algún día lo tiene, la
  regla a quitar es exactamente esa y solo esa.
- **`mando doctor`.** Sexta comprobación, `cortafuegos`, con la forma y la voz de
  siempre: `[OK  ]` para «permitido» y para «sin cortafuegos activo», `[FAIL]` para
  «no permitido» (el móvil no puede conectar: es el defecto que esta tarea cierra),
  `[WARN]` para «no se pudo comprobar». El detalle nombra el puerto y el comando
  exacto. `--fix-firewall` abre el puerto reutilizando el camino elevado que ya
  existía: `udev::Escalation`, `Invocation`, `Step`, `apply_steps` (extraído de
  `apply`), `SystemExecutor` y `find_wrapper`, con `pkexec` antes que `sudo`.
  `--dry-run` imprime el plan y no toca nada; `--fix-udev` y `--fix-firewall`
  conviven en una sola pasada y se informa el primer fallo. `doctor` acepta
  `--port` (y `MANDO_PORT`) para informar del puerto que sirve de verdad.
- **La ruta, y por qué una ruta pequeña y no un campo más.** `GET /api/firewall`
  contesta `{port, state, firewall, command}` con `state` en `none` / `allowed` /
  `blocked` / `unknown`. Va aparte de `/api/settings` por tres razones: ese
  documento son los cuatro valores que el modal lee **y escribe**, y esto es estado
  de la máquina por el que no se escribe nada; contestar esta ruta ejecuta dos
  programas locales, y ese coste no tiene por qué estar en la lectura de ajustes; y
  el modal solo la pide al abrirse, así que ve la verdad de ese momento y no una
  copia cacheada de cuando arrancó el servidor. El sondeo corre en
  `spawn_blocking` con un plazo de tres segundos: si no contesta, la respuesta es
  `unknown` y no una invención.
- **El panel.** El modal de ajustes gana una sección entre la disposición por
  defecto y el pie: la palabra del estado (`Permitido` en verde, `Bloqueado` en
  rojo, `Sin cortafuegos`, `Sin comprobar`), una frase que nombra el puerto, y
  —solo cuando hay algo que ejecutar— el comando en una caja con su botón
  `Copiar`. **El panel no escala privilegios y no puede**: no hay `pkexec`, ni
  `sudo`, ni ejecución de nada; el botón escribe el comando en el portapapeles y el
  usuario lo pega en su terminal, o corre `mando doctor --fix-firewall`. Está dicho
  en un comentario del propio módulo, porque una página capaz de correr una orden de
  root es justo lo que este producto no puede tener. Todas las cadenas van por
  `web/i18n.js` en los dos idiomas (14 claves nuevas por columna).
- **Visto en el navegador.** Chromium headless por el protocolo DevTools a
  1440×900, contra un `serve --port 7399` con `XDG_DATA_HOME` y `XDG_CONFIG_HOME`
  temporales:
  - (A) máquina real, `ufw` activo sin regla para 7399: la ruta contesta
    `{"port":7399,"state":"blocked","firewall":"ufw","command":"sudo ufw allow
    7399/tcp"}` y el modal enseña «Cortafuegos — Bloqueado» en rojo
    (`#dc2626`), «Los móviles no pueden llegar al puerto 7399 hasta que lo
    permitas.», el comando y `Copiar`. Un clic de verdad (por `Input.dispatchMouseEvent`,
    que es lo que da activación de usuario) deja el botón en «Copied».
  - (B) `ufw` simulado activo con la regla puesta: «Allowed» en verde, la frase del
    puerto y **sin** fila de comando —nada que copiar cuando no hay nada que hacer.
  - (C) `ufw` simulado inactivo: «Sin cortafuegos», «Este equipo no tiene un
    cortafuegos activo: el puerto 7399 no necesita permiso.», sin comando.
  - (D) el mismo bloqueo en inglés (`language = "en"` en `config.toml`): «Firewall
    — Blocked», «Phones cannot reach port 7399 until you allow it.», «Copy».
  - En este equipo, con el puerto real: `mando doctor` dice `[OK  ] cortafuegos: ufw
    permite el puerto 7355/tcp` (la regla que el usuario ya tenía) y, con
    `--port 7399`, `[FAIL] cortafuegos: ufw no permite el puerto 7399/tcp … ejecuta
    «sudo ufw allow 7399/tcp» o «mando doctor --fix-firewall»`, con salida 1.
    `mando doctor --fix-firewall --dry-run --port 7399` imprime el plan
    (`pkexec ufw allow 7399/tcp`) y no toca nada.
- **Tests nuevos y qué los pone rojos.** El rojo se observó en el árbol de `HEAD`
  (`git archive` a un directorio temporal) con estos mismos ficheros de test y el
  código anterior.
  - `a_machine_with_no_firewall_installed_is_never_asked_for_a_password`,
    `the_dry_run_plan_names_the_port_and_the_commands_that_open_it`,
    `the_firewall_rule_is_added_once_and_only_when_a_firewall_is_active` y
    `the_installer_opens_the_port_the_server_serves_on` (instalador): rojos en el
    árbol anterior, 4 de 15, con los otros 11 en verde. El segundo y el tercero
    cargan `install.sh` con `source` (el `main` va guardado por `BASH_SOURCE`) y
    ejecutan **solo** el bloque del cortafuegos con stubs de `ufw` en `PATH`: el
    stub recuerda en un fichero si la regla está puesta, así que la segunda pasada
    ve la de la primera y se puede contar que `allow` se llamó **una** vez.
  - `a_rule_the_firewall_refuses_is_reported_and_does_not_fail_the_install`
    (instalador): se escribió después, ya en verde; fija que un `ufw` que contesta
    «no puedo» se cuenta en el resumen con su comando y no tumba la instalación ni
    se disfraza de regla puesta.
  - `the_settings_modal_reports_the_firewall_and_never_escalates` (estáticos): rojo
    en el árbol anterior con `the modal must carry the firewall section:
    id="settings-firewall" is missing`; rojo también si el panel pierde la lectura
    de `/api/firewall`, si una de las claves falta en el diccionario, o si alguien
    mete `pkexec`, `sudo`, `eval(` o una ejecución de proceso en la página.
  - `the_route_carries_the_port_and_the_three_states_a_machine_can_be_in`,
    `the_route_answers_the_state_the_probe_reports` y
    `the_panel_path_only_ever_runs_a_read_only_query`
    (`crates/mando-server/tests/firewall.rs`): en el árbol anterior el fichero no
    compila (`unresolved import mando_server::firewall`). El tercero graba cada
    programa y argumento que provoca la petición del panel y exige que sea
    exactamente `ufw status`.
  - `the_firewall_allow_command_is_the_one_the_user_copies` y los ocho del sondeo
    (unitarios de `mando-server/src/firewall.rs`): rojos por construcción en el
    árbol anterior, que no tenía sondeo; fijan el parseo de `ufw status`, del
    fichero de reglas, el rango, el protocolo, `ALLOW FWD`, el `unknown` y que un
    `ufw` desactivado **no** es un puerto abierto.
  - `a_firewall_that_allows_the_port_is_reported_as_allowed`,
    `a_firewall_that_blocks_the_port_is_reported_as_not_allowed_and_fails`,
    `a_machine_with_no_firewall_is_ok_and_never_claims_the_port_is_open` y
    `a_firewall_whose_rules_cannot_be_read_is_a_warning_not_a_verdict` (`doctor`,
    con `Machine` simulado): los tres resultados y el cuarto, cada uno con su
    comando stubbeado; rojos en el árbol anterior, donde `doctor` no tenía la
    comprobación.
  - Cinco del plan de `--fix-firewall` (`crates/mando-app/src/firewall.rs`): una
    sola regla para ufw, las dos mitades para firewalld, nada que hacer cuando no
    hay cortafuegos o ya está permitido, error sin envoltorio de privilegios, y que
    el plan del `--dry-run` no diga que ha abierto nada.
- **CSS y caché.** `./web/build-css.sh` deja la hoja en el mismo
  `sha256=fae1b939f9a1325ee7c9ec9e720de526ed16c6c8987c81dabfda25097a552172`: las
  utilidades de la sección nueva (`min-w-0`, `flex-1`, `truncate`, `text-success`,
  `text-danger`) ya existían. `CACHE_NAME` sube a `mando-v34` porque cambian
  `admin.html`, `i18n.js` y `sw.js`. `bash -n install.sh` limpio y `node --check`
  limpio en `web/sw.js`, `web/i18n.js` y en el módulo en línea de `admin.html`
  (extraído a un `.mjs` temporal).
- **Verificación.** `cargo run -p xtask -- ci` en verde con **345 tests** (25
  binarios de test): 34 unitarios de `mando-app`, 5 de AppImage, 16 del instalador,
  1 de `probe_pad`, 24 de `mando-core`, 24 unitarios de `mando-input`, 9 de
  `uinput`, 106 unitarios de `mando-server`, 12 de panel, 36 de estáticos, 8 de
  descubrimiento, 3 de la ruta del cortafuegos, 3 de `health`, 15 de layouts, 3 de
  logo, 2 de mandos, 3 de rumble, 9 de ajustes globales, 6 de estado, 1 de avisos y
  25 de WebSocket; `fmt --all --check` y `clippy --workspace --all-targets -- -D
  warnings` limpios, sin ningún `#[allow]` nuevo y sin `unsafe`. Los 27 nuevos son
  los de arriba; los 318 anteriores siguen verdes. Servidor del navegador y
  Chromium se matan por PID exacto. El cambio toca además `udev::apply` (ahora
  delega en `apply_steps`), así que se comparó `mando doctor --fix-udev --dry-run`
  entre el árbol base y este: el plan sale idéntico, línea a línea.
- **Lo que no se ha podido verificar aquí.** (1) `firewalld` no está instalado en
  este equipo: su rama está probada con `Machine` simulado (unitarios), con el stub
  del instalador en el plan del `--dry-run`, y nada más — no se ha abierto un
  puerto con `firewall-cmd` de verdad. (2) `--fix-firewall` de verdad (con
  `pkexec`) no se ha ejecutado: habría cambiado el cortafuegos de esta máquina, así
  que solo se ha observado su plan con `--dry-run`. (3) El caso `unknown` está
  probado con dobles; en este equipo `/etc/ufw/user.rules` es legible (0644), así
  que el camino real que lo produce (0640, el modo de serie de Ubuntu) no se ha
  visto en vivo. (4) El instalador completo con `pkexec` tampoco: sus tests usan
  stubs, y el bloque real se ejecuta como root en la máquina del usuario.

**L58 (T28: el camino de release, auditado contra el árbol y probado en local,
2026-12-07):** `.github/workflows/release-rust.yml` era el único fichero del
producto que nadie había ejecutado, y el producto es precisamente lo que ese
fichero publica. Se ha leído entero contra los ficheros reales: los cuatro pasos
que nombran activos (construcción, sumas, attestation, subida), el destino musl,
la versión y los comandos. Aparecieron un defecto que habría publicado un
instalador que se niega a instalar, tres huecos de verificación y ninguna forma de
ejecutar el camino sin etiquetar.

- **El defecto, reproducido con el mecanismo que había.** El paso «Build the
  installer with its version baked in» hacía `sed "s|@MANDO_VERSION@|${GITHUB_REF_NAME}|g"`
  sobre `install.sh` entero. Ese marcador aparecía dos veces: en
  `readonly BAKED_VERSION="@MANDO_VERSION@"` y en la comparación de
  `resolve_version` (`if [ "$BAKED_VERSION" != "@MANDO_VERSION@" ]`). La
  sustitución global reescribía las dos, así que el instalador publicado quedaba
  con `BAKED_VERSION="v0.2.0"` comparándose contra `"v0.2.0"`: la condición era
  falsa y caía en el `die`. Observado en este equipo con la orden exacta del
  workflow sobre el árbol base:
  `sed "s|@MANDO_VERSION@|v0.2.0|g" install.sh > baked.sh; bash baked.sh --dry-run`
  → `mando-installer: error: no sé qué versión instalar: usa el instalador
  publicado en el release o pasa «--version vX.Y.Z»`, salida 1, sin descargar
  nada. Los otros tres activos estaban perfectos: el release habría publicado un
  binario correcto, un `SHA256SUMS` correcto, una attestation correcta y un
  instalador inservible, y el único `grep '@MANDO_VERSION@'` del workflow habría
  dicho que todo estaba bien. Un tag real habría sido el primer aviso.
- **El arreglo, en un solo sitio y comprobado.** La sustitución vive ahora en
  `scripts/bake-installer.sh`: reescribe **solo** la línea
  `readonly BAKED_VERSION=` (`sed "s|^readonly BAKED_VERSION=.*|…|"`), exige que
  la etiqueta tenga forma `v<major>.<minor>.<patch>` (con pre-release o build),
  falla si el resultado conserva el marcador o no lleva la etiqueta, y comprueba
  `bash -n` antes de escribir. `install.sh` deja de comparar contra el marcador y
  lo reconoce por su prefijo: sin sustituir empieza por `@`, una etiqueta
  publicada empieza por `v`, así que el marcador aparece una sola vez en el
  archivo y una sustitución futura que lo tocara también fallaría en vez de
  publicar el defecto otra vez.
- **Los huecos de verificación, cerrados.** (1) *Nadie comparaba la etiqueta con
  la versión del binario.* La etiqueta es la que va en la ruta de descarga y en
  `X-AppImage-Version`, y la versión sale de `[workspace.package] version`
  (`env!("CARGO_PKG_VERSION")`, lo que enseñan el panel y `mando --version`): hoy
  el workspace dice `0.1.0` y el repositorio tiene `v0.1.0-beta` y `v0.2.0-beta`,
  así que un tag habría publicado un `v0.2.0` cuyo binario dice `0.1.0`.
  `scripts/check-release-version.sh` ejecuta el binario recién construido y para
  el release nombrando las dos versiones y el fichero que hay que cambiar; corre
  antes de la AppImage, sobre el activo que se publica. (2) *La attestation no
  cubría `SHA256SUMS`*, que es justo lo que el instalador compara con el binario;
  ahora cubre los cuatro ficheros publicados, y un test exige que la lista de la
  attestation y la de la subida sean la misma. (3) *Nadie comprobaba las sumas
  generadas*: se añade `sha256sum --check --strict SHA256SUMS`, y
  `fail_on_unmatched_files: true` para que un activo renombrado no publique el
  resto del release en silencio.
- **A mano antes que en un tag.** `workflow_dispatch` con la etiqueta como
  entrada obligatoria; `MANDO_TAG: ${{ inputs.tag || github.ref_name }}` deja que
  un tag empujado use su propia referencia. Una ejecución manual hace lo mismo
  —toolchain, `/dev/uinput`, `xtask ci`, binario estático, comprobación de
  versión, AppImage, instalador horneado, sumas— y se para antes de la
  attestation y de la subida (`if: github.event_name == 'push'`), dejando los
  cuatro ficheros como artefacto de la ejecución (`actions/upload-artifact@v4`).
- **Auditoría: lo que ya estaba bien.** `bash -n install.sh scripts/*.sh
  scripts/appimage/AppRun` pasa con los dos scripts nuevos (el glob del workflow
  los recoge solo). `cargo run -p xtask -- ci` es el gate y existe. El destino es
  `x86_64-unknown-linux-musl` con `musl-gcc` como CC y linker, `install -m 0755
  target/$TARGET/release/mando dist/mando-x86_64`, y `file … | grep -q 'statically
  linked'` lo exige; `scripts/build-appimage.sh` sin `--allow-dynamic` se niega
  además a envolver un binario dinámico (ADR 0004). Los nombres coinciden uno a
  uno: `dist/mando-x86_64` (el `ASSET` que descarga `install.sh`),
  `dist/SHA256SUMS`, `dist/mando.AppImage`, `dist/mando-installer.sh`. La URL de
  `appimagetool` del workflow responde (descargada aquí con el mismo `curl`).
  El `chmod +x dist/mando-installer.sh` es cosmético y así está documentado: el
  activo publicado se invoca con `bash`.
- **La prueba local, con un binario debug y sin toolchain musl.** Todo en
  directorios `mktemp -d` fuera del árbol.
  - *AppImage de verdad.* `appimagetool` (continuous) descargado y extraído como
    hace CI, y `scripts/build-appimage.sh --allow-dynamic --binary
    target/debug/mando --version v0.1.0 --output …` produce un AppImage de 29 MB.
    El propio AppImage (FUSE, sin extraer) ejecuta `doctor` y da las seis
    comprobaciones en verde. El `AppRun` que lleva dentro reenvía un subcomando
    tal cual: `AppRun doctor --port 7400` ejecuta `doctor` (si hubiera insertado
    `serve`, clap habría contestado con código 2), y `AppRun --port 7401` y el
    AppImage con `--port 7402` arrancan el servidor («Mando 0.1.0 —
    http://localhost:7401/»); los dos procesos se mataron por PID exacto y los
    puertos quedaron libres.
  - *Instalador horneado.* `scripts/bake-installer.sh --version v0.1.0` y el
    resultado, sin `--version` y sin `MANDO_VERSION`, imprime «Mando v0.1.0 —
    instalador para Linux x86_64» y descarga de
    `…/releases/download/v0.1.0/mando-x86_64`. Antes del arreglo ese mismo
    comando moría con «no sé qué versión instalar».
  - *`--dry-run`.* Con `--prefix`, trece pasos: plataforma, descarga (las dos
    URLs con la etiqueta), verificación SHA-256 antes de instalar, binario, regla
    udev, módulo, `modprobe`/`udevadm` omitidos, cortafuegos omitido, unidad,
    recarga omitida, `doctor --probe-pad`, autostart y resumen. No escribió nada
    fuera de `TMPDIR` y no ejecutó nada.
  - *Instalación escalonada sin red.* `--prefix` + `--binary` + `--sums` contra
    el artefacto local, con un `PATH` sin `curl` ni `wget` (solo
    coreutils/awk/bash), para que una descarga ni siquiera fuera posible.
    SHA-256 correcto, y escribió cinco ficheros bajo el prefijo: `bin/mando`
    (127 MB, 0755), `etc/udev/rules.d/60-mando-uinput.rules`,
    `etc/modules-load.d/mando-uinput.conf`, `etc/systemd/user/mando.service`
    (`ExecStart="<prefijo>/bin/mando" serve`) y
    `etc/xdg/autostart/mando.desktop`. La prueba funcional pasó de verdad, con
    mando real: `[OK  ] mando de prueba creado: Microsoft X-Box 360 pad
    (045e:028e:0114 …)`, el kernel aceptó botón y eje, y el mando se destruyó.
    Nada se escribió en `HOME` ni en `~/.config`.
  - *Suma incorrecta.* Un byte añadido al binario contra el `SHA256SUMS` bueno:
    `error: el SHA-256 de mando-x86_64 no coincide con SHA256SUMS (esperado
    241d44…, obtenido 977cd0…): el archivo está corrupto o manipulado y la
    instalación se cancela`, salida 1 y el prefijo **no existe**. Un
    `SHA256SUMS` sin la línea del binario se rechaza igual (`no contiene la suma
    SHA-256 de mando-x86_64`), y tampoco escribió nada.
- **Tests nuevos y qué los pone rojos.** Nueve en
  `crates/mando-app/tests/release.rs`, con el rojo observado antes de los
  arreglos. `the_baked_installer_resolves_the_tag_it_was_baked_with` llama al
  script real de horneado y ejecuta el resultado sin `--version`: con el `sed -g`
  anterior el test falla con «the baked installer must resolve its own tag: … no
  sé qué versión instalar». `the_bake_refuses_anything_that_is_not_a_release_tag`
  (cuatro etiquetas imposibles y una vacía, sin dejar fichero),
  `the_version_gate_matches_the_tag_against_the_binary` (coincide, discrepa,
  pre-release contra estable, y un binario que no contesta),
  `the_unbaked_installer_refuses_to_guess_its_version` (lo preservado: el script
  del árbol sigue parándose), `the_release_publishes_the_files_the_installer_downloads`
  (el nombre sale de `install.sh`, no se teclea dos veces),
  `the_attestation_covers_exactly_the_files_the_release_publishes`,
  `the_workflow_can_be_run_by_hand_without_publishing`,
  `the_release_never_allows_a_dynamic_binary` y
  `the_installer_is_baked_through_the_script_that_is_tested`. Los 16 del
  instalador y los 5 de la AppImage siguen verdes sin tocarlos.
- **Verificación.** `cargo run -p xtask -- ci` en verde con **354 tests** (26
  binarios): 34 unitarios de `mando-app`, 9 de release, 5 de AppImage, 16 del
  instalador, 1 de `probe_pad`, 24 de `mando-core`, 24 unitarios de
  `mando-input`, 9 de `uinput`, 106 unitarios de `mando-server`, 12 de panel, 36
  de estáticos, 8 de descubrimiento, 3 de la ruta del cortafuegos, 3 de `health`,
  15 de layouts, 3 de logo, 2 de mandos, 3 de rumble, 9 de ajustes globales, 6 de
  estado, 1 de avisos y 25 de WebSocket; `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios, sin `#[allow]` nuevo
  y sin `unsafe`. Los 9 nuevos son los de arriba; los 345 anteriores siguen
  verdes. El YAML del workflow parsea (PyYAML: dos disparadores, dieciséis pasos)
  y `bash -n` pasa en los tres scripts de release. La hoja
  `web/styles.css` no se mueve por las palabras nuevas de los documentos:
  regenerada con el motor fijado a un fichero temporal da el mismo
  `sha256=fae1b939f9a1325ee7c9ec9e720de526ed16c6c8987c81dabfda25097a552172`.
- **Lo que no se ha podido verificar aquí, y qué haría falta.** (1) El workflow
  en sí: no hay rustup ni toolchain musl en este equipo y no se instalan, así que
  el binario estático, el `--locked` del target musl, `Swatinem/rust-cache`,
  `modprobe uinput` + `chmod 0666 /dev/uinput` en el runner,
  `attest-build-provenance` y `softprops/action-gh-release` siguen sin
  ejecutarse. Se verifica con una ejecución de `workflow_dispatch` en GitHub
  (construye todo y no publica) y después con un tag de prueba. (2) La carrera
  entre `release.yml` (Bun) y este workflow sobre el mismo release: los dos
  adjuntan ficheros al release de la etiqueta y no se puede observar sin
  publicar. (3) La etiqueta de verdad: hoy `[workspace.package] version` es
  `0.1.0`, así que el primer tag debe ser `v0.1.0` o subir el workspace con él;
  la comprobación nueva lo para en vez de publicar la discrepancia. (4) El
  AppImage publicado será estático; el que se ha probado aquí lleva el binario
  debug y por eso se pasó `--allow-dynamic`, que el workflow no usa (un test lo
  exige).

**L59 (T29: bandeja, un solo arranque automático y una segunda instancia que se
explica, 2026-12-07):** Mando ya tiene presencia en el escritorio, pero la
presencia no puede costar el servidor. Tres piezas pequeñas, y las tres con la
misma regla: si el escritorio no las puede sostener, se escribe una línea de
registro y `serve` sigue sirviendo.

- **El icono.** `ksni 0.3.8` con sus rasgos por defecto (Tokio) y `zbus`, que ya
  estaba en el árbol por el descubrimiento: la bandeja es un `StatusNotifierItem`
  por D-Bus, sin GTK, sin Qt y sin biblioteca C que enlace, que es lo que permite
  que el binario musl siga siendo estático. Sus dependencias normales son
  `zbus`, `serde`, `futures-util`, `arc-swap`, `crossbeam-queue` y `pastey`; `gtk4`,
  `image`, `chrono`, `ashpd` y `smol` son `dev-dependencies` de `ksni` y no entran
  en nuestro binario. El menú tiene tres entradas: `Abrir el panel`
  (`xdg-open http://localhost:<puerto>/admin`, y si no hay abridor, una línea
  `DEBUG` y nada más), `Estado` («ningún mando conectado», «1 mando conectado»,
  «N mandos conectados», leído de `activeControllers` en `/api/status`, que es el
  mismo documento que lee el panel, refrescado cada 2 s y solo actualizado cuando
  el número cambia) y `Salir`.
- **Cómo se detecta que no hay bandeja, y las dos formas que tiene.** Con bus de
  sesión pero sin `org.kde.StatusNotifierWatcher` (un WM pelado, un GNOME sin la
  extensión) el item se crea con `assume_sni_available(true)` y la ausencia llega
  por el callback `watcher_offline` del propio `ksni`: una línea `INFO` y el item
  se queda esperando a que el vigilante aparezca, que es exactamente lo que pasa
  cuando el shell arranca un segundo después que la sesión. Sin bus de sesión
  (ejecución sin escritorio, `ssh`) `spawn()` devuelve error: una línea `WARN` con
  el error de D-Bus y el servidor sigue. Ninguna de las dos es un fallo.
- **`Salir` y el defecto que encontró el test.** El primer diseño pasaba un
  `oneshot::Sender` a la bandeja para que `Salir` parase el servidor. El test de
  «sesión sin bandeja» falló con `Connection refused` en las 200 peticiones a
  `/health`: al no poder arrancar la bandeja, el `Sender` se destruía, el
  `Receiver` se resolvía con `Err`, el `select!` del apagado ordenado se daba por
  terminado y el servidor moría a los 10 ms de arrancar. La solución es un
  `tokio::sync::Notify` del que `main` guarda su propio `Arc`: una notificación
  sin receptor no resuelve nada, y `notify_one` deja el permiso para el
  `notified()` que llega después. `serve_until` espera `SIGTERM`, `SIGINT` o esa
  notificación —un solo apagado ordenado, el que retira `mando.local` de Avahi— y
  `Salir` sale con 0.
- **Un solo arranque automático, y gana la entrada XDG.** El instalador escribía
  la unidad `systemd --user` **y** la entrada XDG. No activaba la unidad, así que
  la máquina que parecía armada dos veces estaba armada una; pero el resumen
  invitaba a `systemctl --user enable --now mando.service`, y quien lo hiciera
  arrancaba dos servidores al entrar. Ahora se escribe solo
  `~/.config/autostart/mando.desktop`: lo honra cualquier escritorio y existe en
  cualquier distro (S7 no habla de systemd), no tiene paso de `enable` con el que
  quedarse a medias, y hereda el entorno de la sesión, que es justo lo que
  necesita el icono. Se pierde `Restart=on-failure`; se gana que no puede arrancar
  dos veces. La unidad que dejó el instalador anterior **no se borra**: `doctor`
  la reporta y dice cómo quitarla.
- **`doctor` dice la verdad del arranque automático.** Séptima comprobación,
  `autostart`, con cuatro estados observables: una entrada XDG (`OK`), nada
  (`WARN`, con el instalador como arreglo), la entrada y la unidad (`WARN`,
  «instalada dos veces» y el comando exacto que retira el arranque de más), y una
  unidad que nada activa (`WARN`, «instalada, pero sin activar»). Sin `HOME` ni
  `XDG_CONFIG_HOME` no adivina: `WARN` «no se pudo comprobar». No borra ficheros
  del usuario.
- **La segunda instancia.** Antes de imprimir nada, `serve` pregunta por el bind
  que va a usar, a la misma dirección comodín que `serve` (loopback y LAN se
  comportan igual). Solo un `AddrInUse` lleva a preguntar `/health` en
  `127.0.0.1:<puerto>` con deadline de 900 ms y sin crate de cliente HTTP: una
  petición `Connection: close`, una lectura hasta el final y `serde_json` sobre el
  cuerpo. La respuesta tiene que decir `status: ok` **y** esta versión de
  protocolo. Entonces imprime, y solo esto, y sale con 0:

  ```
  Mando ya está en marcha en http://localhost:7355/: no hace falta arrancarlo otra vez.
  ```

  Cualquier otra cosa —otro programa, otra versión de protocolo, un `404`, ninguna
  respuesta— deja el error de siempre, que ahí sí es correcto:
  `Error: no se pudo servir en 0.0.0.0:7355: Address already in use (os error 98)`,
  salida 1.
- **Tests nuevos y qué los pone rojos.** Veintitrés.
  `crates/mando-app/tests/second_instance.rs` (3, contra el binario real en una
  sesión de mentira: `HOME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME` y
  `XDG_RUNTIME_DIR` en un directorio temporal y sin bus):
  `a_second_instance_says_where_the_first_one_is_and_exits_zero` (rojo observado:
  «a second instance must exit 0: … Error: no se pudo servir en 0.0.0.0:41603:
  Address already in use»),
  `a_port_taken_by_another_program_keeps_the_error_it_always_printed` (verde
  desde el principio: es el comportamiento preservado) y
  `the_server_serves_on_a_session_that_has_no_tray` (rojo observado: «the server
  must serve without a tray», porque el `Sender` destruido apagaba el servidor; es
  también el caso «puerto libre → arranca»).
  En `crates/mando-app/tests/installer.rs`,
  `exactly_one_autostart_mechanism_is_installed` (rojo: «the systemd --user unit
  must be gone: …/etc/systemd/user/mando.service still exists») y el árbol
  instalado, que ahora exige la entrada y la ausencia de la unidad (rojo en
  `a_prefix_install_writes_the_expected_tree_and_runs_the_gate` y en el plan de
  `--dry-run`). En `doctor.rs`, cinco sobre el estado del arranque automático
  (una entrada, nada, dos mecanismos, unidad sin activar, home ilegible): los
  cinco rojos con un `autostart_check` que devolvía un `Ok` de relleno. En
  `instance.rs`, cinco de clasificación (libre, Mando de este protocolo, otro
  protocolo, otro programa, puerto mudo) y la frase; en `local.rs`, cuatro del
  cliente sin crate (cuerpo de `/health`, `activeControllers`, respuesta que no es
  200, puerto sin nadie) —estos dos módulos son nuevos, así que su rojo es el
  fallo que el test del binario ya enseña, y cada uno lleva escrito qué entorno lo
  pone rojo—; y en `tray.rs`, cuatro (la línea de `Estado` en sus tres formas, que
  dos clics en `Salir` no rompan nada, el búfer ARGB del icono de reserva y las
  tres entradas del menú).
- **El binario estático, ahora sí construido.** L58 dejó escrito que en este
  equipo «no hay rustup ni toolchain musl». Lo hay: `~/.cargo/bin/rustup` con
  `stable` y el destino `x86_64-unknown-linux-musl` instalado. Con la dependencia
  nueva,
  `PATH="$HOME/.cargo/bin:$PATH" cargo build --release --target x86_64-unknown-linux-musl -p mando-app`
  termina en 19,8 s y produce
  `target/x86_64-unknown-linux-musl/release/mando`: **11 593 384 bytes**,
  `file` dice `ELF 64-bit LSB pie executable, x86-64, … static-pie linked`, `ldd`
  dice `statically linked`, y `--version` contesta `mando 0.1.0`. Ese mismo
  binario ejecuta `doctor --probe-pad` de verdad (`[OK  ] mando de prueba creado:
  Microsoft X-Box 360 pad (045e:028e:0114 bus 03) en /sys/devices/virtual/input/input107`,
  botón A y eje X aceptados, mando destruido) y `serve --port 7492`: `/health`
  contesta `{"status":"ok","version":"0.1.0","port":7492,"protocol":1}`, la
  segunda instancia imprime la frase y sale con 0, y sin bus de sesión la bandeja
  deja `sin bandeja del escritorio: el servidor sigue sirviendo sin icono
  error=D-Bus connection error: I/O error: No such file or directory`. Los dos
  procesos se mataron por PID exacto.
- **El icono, observado en una sesión de verdad.** Con el bus de sesión de este
  escritorio, el binario musl registra el item:
  `gdbus call --session --dest org.kde.StatusNotifierWatcher …RegisteredStatusNotifierItems`
  devuelve `org.kde.StatusNotifierItem-54183-1/StatusNotifierItem` junto a los dos
  del escritorio, y el registro dice `bandeja del escritorio disponible`. El
  proceso se paró con `SIGTERM` por PID exacto.
- **Verificación.** `cargo run -p xtask -- ci` en verde con **379 tests en 27
  suites** (4 de ellas sin tests: `xtask` y los doc-tests), 0 fallos. Reparto
  observado: 53 unitarios de `mando-app` (los 34 anteriores más local, instancia,
  bandeja y los cinco del arranque automático), 7 de AppImage, 17 del instalador,
  1 de `probe_pad`, 9 de release, 3 de la segunda instancia, 24 de `mando-core`,
  24 unitarios de `mando-input`, 9 de `uinput`, 106 unitarios de `mando-server`,
  12 de panel, 36 de estáticos, 8 de descubrimiento, 3 de la ruta del cortafuegos,
  3 de `health`, 15 de layouts, 3 de logo, 2 de mandos, 3 de rumble, 9 de ajustes
  globales, 6 de estado, 1 de avisos y 25 de WebSocket. L58 anotó 354 con 5 de
  AppImage: los 23 nuevos son los de arriba y los 2 de AppImage que hoy cuentan
  siete no son de este cambio. `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios, sin `#[allow]` nuevo
  y sin `unsafe`. La hoja `web/styles.css` no se mueve: las palabras nuevas de los
  documentos (`fixed`, `static`) ya generaban sus utilidades en la hoja
  comprometida y `git diff --stat web/` queda vacío.
- **Lo que no se ha podido verificar aquí.** (1) Un escritorio real dibujando el
  icono y un clic de verdad en `Abrir el panel`/`Salir`: se ha comprobado el
  registro en `StatusNotifierWatcher`, no el píxel. (2) La ausencia de vigilante
  con bus de sesión (WM pelado, GNOME sin extensión) está implementada y su
  camino es el callback de `ksni`, pero este equipo tiene vigilante. (3) Una
  máquina que llegue con la unidad del instalador anterior instalada: el estado
  «dos veces» está cubierto por test con ficheros de mentira, no con una máquina
  real actualizada. (4) `README.md` sigue describiendo las dos unidades de
  arranque (líneas 94-95 y 104) y no estaba entre las rutas que este trabajo podía
  tocar: queda para el siguiente cambio.

**L60 (T30: la bandeja es el casco y su menú son los mandos, 2026-12-07):** la
bandeja de L59 era un cuadrado de color con tres entradas. Ahora es la marca y el
producto: un casco que se pinta con el color de la barra y un menú que dice qué
mandos hay conectados y los cambia.

- **Lo que la barra de este equipo honra de verdad, medido, no supuesto.** La
  barra de Omarchy es Quickshell:
  `/usr/share/omarchy/shell/plugins/bar/widgets/Tray.qml` dibuja cada item con
  `Image { source: item.icon }` y, si el nombre acaba en `-symbolic`, no lo pinta
  tal cual: lo usa como **máscara** (`MultiEffect` con `maskSource`) y le pasa por
  encima `bar.foreground`. Todo lo demás se dibuja como llega. Y para saber qué
  elige Quickshell entre `IconName` e `IconPixmap` se arrancó una segunda instancia
  de `qs` con una config propia de sondeo (`qs -p`, sin ventanas, matada por PID)
  contra el bus de la sesión: con el binario anterior el item llegaba como
  `icon=image://icon/input-gaming` aunque también publicaba `IconPixmap`, es decir
  **gana el nombre**; el `Sunshine` del escritorio, que solo da mapa de bits, llega
  como `image://qspixmap/2/1`. Tercer hallazgo, y el que decidió el diseño:
  `IconThemePath` y su `?path=` **no** funcionan en este Quickshell — pide
  `image://icon/mando-symbolic?path=/tmp/…` y el registro dice
  `Could not load icon "mando-symbolic?path=/tmp/…"`, con lo que el icono no se
  dibuja. Con el fichero en `$XDG_DATA_HOME/icons/hicolor/scalable/apps/`, el
  mismo `image://icon/mando-symbolic` carga (`Image.status = Ready`, 22×22) y no
  hay ningún `Could not load icon`.
- **Por eso hay dos mecanismos, y este es el orden.** (1) `IconName =
  mando-symbolic`: el casco monocromo se publica en el directorio del tema
  `hicolor` del usuario (el que todo tema hereda) y la barra lo tiñe con su propio
  `foreground`, que es el único mecanismo que sigue el color exacto de una barra y
  sobrevive a un cambio de tema sin que el servidor haga nada. (2) `IconPixmap`,
  siempre presente: 16, 22, 24, 32, 48 y 64 px en ARGB32, blancos para barra oscura
  y negros para barra clara. Un host que ignora los nombres, o al que le falla la
  búsqueda en el tema, dibuja uno de esos; y si el fichero no se puede escribir,
  `IconName` se apaga (`""`) para que ningún host se quede pidiendo un nombre que
  no existe. Ese es el escalón de degradación, y está probado.
- **Los mapas de bits se generan una vez y se commitean.**
  `scripts/generate-tray-icons.sh` (necesita `rsvg-convert` y `python3`, ninguno
  entra en el binario) centra el `viewBox` de `web/logo.svg` en un cuadrado con un
  12 % de margen, escribe `crates/mando-app/assets/mando-symbolic.svg` con un
  relleno plano y rasteriza los doce `.argb` (6 tamaños × 2 tonos) decodificando el
  PNG que emite librsvg con `zlib` de la biblioteca estándar. `include_bytes!` en
  el binario: sin rasterizador en tiempo de ejecución, sin decoder de imágenes y
  sin descarga en el build. Los tamaños son los del slot de la barra (16, 22), el
  panel de GNOME y Plasma (24) y esos mismos slots a 2x (32, 48, 64); el host elige
  el más cercano.
- **De dónde sale el color de la barra.** Del fichero que la propia barra lee:
  `~/.local/state/omarchy/current/theme/colors.toml` (`Commons/Color.qml` toma de
  ahí su `foreground`). Manda `mode`; si no está, decide el brillo de `foreground`
  (un `foreground` claro es una barra oscura). Se relee en cada refresco, así que
  cambiar de tema mueve el icono. Sin ese fichero —cualquier otro escritorio— la
  respuesta por defecto es «barra oscura», que es el caso normal, y las barras que
  tiñen el nombre cubren el resto. La costura está detrás de un trait (`Hint`) para
  que el test le dé la respuesta de una barra que no existe en vez de escribir un
  tema en `$HOME`.
- **El menú, tal como se lee.** Cabecera `Mando 0.1.0` + `Servidor en línea` (o
  `Servidor sin conexión`), y por cada mando del servidor una fila de título
  `Mando N · <color>` (más ` — <nombre>` si el panel guardó uno), `Sonido` y
  `Vibración` como casillas y un submenú `Layout` con el catálogo y el del mando
  marcado. Sin mandos, una fila `Ningún mando conectado`. Pie: `Abrir el panel`,
  `Añadir un mando`, `Salir`. Los colores son los ocho tonos del panel
  (`--color-pad-1..8` de `web/styles-input.css`) por el número que da el servidor,
  en palabras porque una fila de menú no se pinta; un test lee la hoja y compara la
  tabla para que no se separen. Con un mando son once filas; con tres, veinte.
- **Añadir un mando: cómo se llega.** El diálogo de conexión es un `<dialog>` del
  panel, sin dirección propia (su contenido se pide al abrirlo), así que la fila
  abre `http://localhost:<puerto>/admin`, que es la página cuyo botón `Añadir` lo
  abre. Se dice aquí porque la fila y `Abrir el panel` acaban en la misma
  dirección: la diferencia está en el nombre de la acción, no en el destino.
- **El clic izquierdo.** `ksni 0.3.8` expone `Tray::MENU_ON_ACTIVATE`, que publica
  `ItemIsMenu` y retira `Activate` de la interfaz. Es lo que Quickshell lee como
  `onlyMenu` para abrir el menú con el botón izquierdo: en el sondeo, el item nuevo
  llega con `onlyMenu=true` y el viejo (binario anterior) con `onlyMenu=false`, y
  el método `Activate` ya no aparece en la introspección. El botón derecho abre el
  mismo menú, que es lo que hacía antes; lo que cambia es lo que hay dentro.
- **Una casilla no se cree a sí misma.** El callback de una fila no puede esperar
  (es síncrono y bloquea el menú), así que manda un `Command` por un canal sin
  límite y una tarea hace `POST /api/clients/{playerId}/settings` con **solo** el
  campo tocado (el servidor trata una clave ausente como «no lo toques»: apagar el
  sonido no puede borrar el layout), relee `/api/clients` y `/api/layouts` y
  repinta con esa respuesta. Si el servidor rechaza el cambio, la fila sigue como
  estaba. El refresco de dos segundos es lo que hace que un cambio hecho en el
  panel aparezca en el menú.
- **Verificado en el bus de la sesión, con un mando de verdad.** Un cliente
  WebSocket mínimo en `python3` (`/tmp/mando-verify/wsclient.py`) se conecta a
  `/ws` y manda `device_info`; `/api/clients` pasa a listar un mando. Con el
  binario debug en el puerto 7494, `gdbus`/`Gio` sobre el bus real dicen:
  `IconName = 'mando-symbolic'`, `ItemIsMenu = True`, `IconThemePath = ''`,
  `ToolTip = Mando 0.1.0 / Estado: 1 mando conectado`, `IconPixmap` con los seis
  tamaños y `has Activate = False`. El volcado de `com.canonical.dbusmenu`
  (`GetLayout`) devuelve el menú entero, con `Mando 1 · verde`, `Sonido
  [checkmark=1]`, `Vibración [checkmark=1]`, el submenú `Layout` con el catálogo
  del equipo y `Xbox [checkmark=1]` marcado. Un `POST {"soundEnabled":false}` a la
  misma ruta que usa la bandeja devuelve 200, `/api/clients` lo refleja y **tres
  segundos después el menú del item dice `Sonido [checkmark=0]`** sin que nadie
  tocara la bandeja: el refresco trae la verdad del servidor. Un segundo `POST
  {"layout":"racing"}` mueve la marca del submenú a `Racing`. Todos los procesos se
  mataron por PID exacto (95589 el servidor, 83853/83851 el sondeo anterior). El
  fichero `~/.local/share/icons/hicolor/scalable/apps/mando-symbolic.svg` que
  escribe ese arranque se queda donde está: es lo que hace el producto.
- **El binario estático, otra vez.** `PATH=$HOME/.cargo/bin:$PATH cargo build
  --release --target x86_64-unknown-linux-musl -p mando-app` termina en 10,2 s y
  produce `target/x86_64-unknown-linux-musl/release/mando`: **11 791 624 bytes**
  (L59: 11 593 384; los ~69 KB de mapas de bits y el código nuevo), `file` dice
  `ELF 64-bit LSB pie executable, x86-64, … static-pie linked`, `ldd` dice
  `statically linked`, `--version` contesta `mando 0.1.0`, `doctor` da los siete
  chequeos y un `serve` suyo en el puerto 7496 se registró en el vigilante con
  `IconName = 'mando-symbolic'` e `ItemIsMenu = True`. Matado por PID exacto.
- **Tests nuevos y qué los pone rojos.** Veintidós. En `crates/mando-app/src/tray.rs`
  (veinte, cada uno con su entorno escrito en el comentario): los dos mapas de bits
  de cada tamaño (`both_variants_are_embedded_at_every_size_a_bar_can_ask_for`,
  rojo observado al mover un tamaño de la tabla: «left: 17, right: 16»), el tono
  correcto por barra (`a_dark_bar_gets_the_white_helmet_and_a_light_bar_the_black_one`,
  rojo al cruzar los dos ficheros: «a dark bar needs a light icon: left: Some(0),
  right: Some(255)»), el nombre publicado en el tema
  (`the_symbolic_icon_is_published_into_the_icon_theme_and_is_left_alone_after`,
  rojo al no escribir el fichero), el nombre apagado cuando no se puede publicar
  (`a_drawing_that_cannot_be_published_turns_the_name_off`, rojo al devolverlo
  siempre: «left: "mando-symbolic", right: ""»), el nombre solo cuando está en
  disco y con mapas de bits al lado (`the_name_is_advertised_only_when_it_is_on_disk`,
  rojo con la publicación rota), la pista que elige variante con una barra de
  mentira (`the_hint_decides_which_variant_the_item_draws`, rojo al ignorar la
  pista: «the tint changed, so the item must be updated»), la lectura del tema de
  Omarchy (`omarchy_state_says_which_tint_the_bar_uses`), el color y el nombre por
  mando (`a_pad_named_in_the_panel_reaches_the_heading_with_its_colour`,
  `the_palette_words_are_the_tones_the_panel_paints`, rojo al cambiar un tono de la
  tabla), la forma del menú con uno, tres y ningún mando
  (`one_pad_reads_as_a_heading_its_two_switches_and_its_layout_picker`,
  `three_pads_read_as_three_headings_with_their_controls_under_them`,
  `an_empty_menu_says_so_instead_of_listing_nothing`, rojos los tres al perder el
  color del título), las tres acciones de siempre
  (`the_menu_keeps_the_actions_the_desktop_needed`), que cada fila hable de su
  mando (`every_row_asks_the_server_to_change_the_pad_it_belongs_to`, rojo si el
  título pierde el color), el ida y vuelta de una casilla
  (`a_toggle_is_sent_and_the_row_is_repainted_from_the_servers_answer`, rojo sin el
  POST: «one click is one write: left: 0, right: 1», y rojo con el estado invertido
  al llegar: «a refused change leaves the switch where the server says it is»), el
  servidor que no contesta (`a_server_that_does_not_answer_keeps_the_pads_and_says_it_is_offline`,
  rojo si se vacía la lista), el clic izquierdo
  (`a_left_click_opens_the_menu_that_lists_the_pads`, rojo con la constante a
  `false`), las dos frases de estado y el recuento del tooltip, y el cierre de
  siempre. En `crates/mando-app/src/local.rs` dos más: la lista de
  `/api/clients` (`the_pad_list_is_read_from_the_clients_document`, rojo si dejan
  de leerse los campos `camelCase`) y el catálogo (`the_catalogue_is_read_as_identifiers_and_names`),
  más `one_toggle_posts_a_patch_with_only_the_field_it_touches`, rojo si el cuerpo
  lleva los cuatro campos en vez de uno. Total: **397 tests en 27 suites** (L59:
  379), 0 fallos, 71 unitarios de `mando-app` (eran 53). `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios, sin `#[allow]` y sin
  `unsafe`.
- **Lo que no se ha podido verificar aquí.** (1) El píxel en la barra: se ha
  comprobado por D-Bus lo que recibe (`image://icon/mando-symbolic`,
  `onlyMenu=true`) y que Quickshell carga la imagen, no que el casco esté pintado
  en la pantalla en ese color. (2) Que la barra del escritorio ya en marcha vuelva
  a mirar el tema de iconos: el fichero se escribió con la sesión empezada y no se
  ha reiniciado Quickshell, así que el icono puede aparecer al siguiente arranque.
  (3) Un clic de verdad sobre `Abrir el panel`/`Añadir un mando`/`Salir`: el menú
  se ha leído por D-Bus y sus callbacks están probados, no pulsados. (4) Un tema
  claro de Omarchy: la lectura está probada con ficheros de mentira, este equipo
  está en oscuro.

**L61 (T30, remate: la fila dice la verdad, el icono se publica cuando hay bandeja,
y el diseño queda escrito, 2026-12-07):** tres cosas que L60 dejó a medias.

- **`ARCHITECTURE.md`, § «Desktop presence».** Aprobado como superficie extra y
  reescrito solo ahí: la sección «The tray icon.» deja las tres entradas y pasa a
  describir el menú tal como es (cabecera con marca, versión y estado del servidor;
  un bloque por mando con su número y color, sonido, vibración y el submenú de
  layouts; pie con abrir el panel, añadir un mando y salir), por qué las dos
  acciones del pie ya no son la misma dirección, y `MENU_ON_ACTIVATE`; y un párrafo
  nuevo, «The icon is the helmet, and it follows the bar.», con los dos mecanismos
  (`IconName` simbólico publicado en el tema frente a `IconPixmap` embebido), la
  precedencia medida y la evidencia de esta máquina (Quickshell prefiere el nombre;
  `IconThemePath` y `?path=` no los honra), los tamaños, el script que los genera y
  de dónde sale el tinte. Nada más de ese fichero se tocó.
- **`Añadir un mando` deja de ser un segundo nombre de `Abrir el panel`.** El panel
  abre su diálogo de conexión cuando se le pide con `?connect=1`, y la fila de la
  bandeja apunta a `http://localhost:<puerto>/admin?connect=1` (`panel_url(port,
  true)`), mientras `Abrir el panel` sigue yendo a `/admin`. En `web/admin.html` es
  una sola función nueva, `openConnectFromAddress`, llamada desde `boot() después
  de `wireConnectDialog()`: lee el parámetro, lo quita de la dirección con
  `history.replaceState` y abre el `<dialog>` que ya existe. No hay ruta nueva ni
  ningún otro cambio de comportamiento: el «una vez» es exactamente el
  `replaceState`, así que un recargado, un marcador o un ida y vuelta a `/admin` no
  vuelven a abrir nada. `web/sw.js` sube `CACHE_NAME` de `mando-v34` a
  `mando-v35` porque el panel es un fichero servido y cacheado; `web/styles.css` no
  se mueve (sha256 `fae1b939…a552172` antes y después de `web/build-css.sh`, la
  hoja regenerada es idéntica byte a byte).
- **El test de la fila, y qué lo pone rojo.** Dos en
  `crates/mando-app/tests/admin_connect.rs`, que leen el panel **servido** (las
  mismas `mando_server::assets::get("admin.html")` con las que responde el router,
  sin runtime de JavaScript que este árbol no tiene): el parámetro se lee con su
  único valor (`searchParams.get('connect') !== '1'`), se consume
  (`delete` + `history.replaceState`), la reescritura va **antes** de
  `openConnectDialog()`, y el panel sigue teniendo **un** `id="connect-dialog"`,
  el que abre el `+` de la cabecera, sin marcado nuevo dentro del manejador
  (`!handler.contains('<')`). Rojos observados: al borrar el `delete`+`replaceState`
  («the parameter is consumed, not left in the address»), al quitar el
  `addEventListener` del `+` («the `+` of the header keeps opening that dialog by
  hand»). El otro lado del contrato —la dirección que la fila entrega al
  navegador— es un unitario en `src/tray.rs`,
  `the_add_a_device_row_points_at_the_panels_connect_dialog`, rojo al volver a
  `/admin`: `left: "http://localhost:7355/admin", right:
  "http://localhost:7355/admin?connect=1"`.
- **El icono se publica solo si la bandeja existe, y una casa que no lo acepta no
  rompe nada.** `start()` ya no escribe antes de `spawn()`: el `Tray` nace con
  `named` a `false` (`Arc<AtomicBool>`) y la publicación pasa por `announce(spawned,
  data_home)`, que exige las dos cosas —item aceptado por la sesión y un
  `XDG_DATA_HOME` que admita el fichero— antes de escribir y de encender el nombre
  con un `handle.update`. Comprobado con el binario real: con
  `XDG_RUNTIME_DIR`/`XDG_DATA_HOME` en un directorio temporal y sin bus, el
  registro dice `sin bandeja del escritorio: el servidor sigue sirviendo sin icono`
  y `/health` contesta, y `find` sobre ese `XDG_DATA_HOME` no encuentra **nada** (ni
  el directorio `icons/`); con el bus de la sesión y un `XDG_DATA_HOME` en modo
  500, el item arranca, deja un `WARN sin icono con nombre: la bandeja usará el
  mapa de bits error=Permission denied … path=…/icons/hicolor/scalable/apps`, el
  proceso sigue sirviendo, el directorio queda intacto y por D-Bus el item publica
  `IconName = ''` con los seis `IconPixmap` (los dos procesos, PIDs 106611 y
  106748, matados por PID exacto).
- **Los iconos se regeneran idénticos.** `sha256sum` de los 13 activos antes y
  `sha256sum -c` después de volver a ejecutar `scripts/generate-tray-icons.sh`:
  13 de 13 «la suma coincide». Los dos de referencia:
  `mando-symbolic.svg` `7318e61995c1f7248208354fa8686bc4cbb9881a0162b1c44da2bb44598882b4`
  y `22-on-dark.argb`
  `94b7156db5b08cc2b6ae23ad94945d521bd12187aa7ebf9db5361c2c0d75d822`.
- **El binario estático, tras estos cambios.** `cargo build --release --target
  x86_64-unknown-linux-musl -p mando-app` termina en 19,1 s y da
  `target/x86_64-unknown-linux-musl/release/mando`: **11 797 296 bytes**, `file`
  dice `ELF 64-bit LSB pie executable, x86-64, … static-pie linked`, `ldd` dice
  `statically linked`, `--version` contesta `mando 0.1.0`. Un `serve` suyo en el
  puerto 7501 con `XDG_DATA_HOME` temporal se registró en el vigilante con
  `IconName = 'mando-symbolic'`, `ItemIsMenu = True` y los seis mapas, y escribió
  el icono en ese `XDG_DATA_HOME`, no en el real. Matado por PID exacto.
- **Verificación.** `cargo run -p xtask -- ci` en verde con **401 tests en 28
  suites** (L60: 397 en 27), 0 fallos: 73 unitarios de `mando-app` (eran 71) y 2 de
  `admin_connect` son los cuatro nuevos; el resto, igual. `fmt --all --check` y
  `clippy --workspace --all-targets -- -D warnings` limpios, sin `#[allow]` nuevo
  y sin `unsafe`. `web/styles.css` no cambia de hash; solo `web/admin.html` y
  `web/sw.js` se mueven en `web/`.
- **Lo que no se puede ver aquí.** Que la barra ya en marcha vuelva a mirar el tema
  de iconos: se ha comprobado lo que recibe por D-Bus (`image://icon/mando-symbolic`,
  `onlyMenu=true`) y que Quickshell carga la imagen, no que el casco esté pintado en
  la pantalla, en el color de la barra, ahora mismo. Puede hacer falta reiniciar el
  shell para que su caché de tema vea el fichero nuevo.


**L62 (T31: deshacer la instalación y una configuración que se migra sola, 2026-12-07):** las dos deudas que el ADR 0004 arrastraba desde su primera versión.

- **Lo que el ADR prometía, citado.** Decisión 5, verbatim: «**Idempotencia y reversibilidad:** el instalador detecta instalaciones previas y migra la configuración sin sobrescribirla; `mando uninstall` deshace todo y conserva `~/.config/mando/` salvo `--purge`.» Esa es la promesa, y la nota de T11 la dejaba fuera de alcance («deshacer toca configuración de usuario y `--purge`, que merecen su propia tarea»). T31 es esa tarea.
- **`mando uninstall` vive en el binario, que es donde se prometió.** Subcomando nuevo (`crates/mando-app/src/uninstall.rs`), no un modo del instalador. Borra **exactamente** las cuatro rutas que escribe la nota de T11 y nada más: `/usr/local/bin/mando`, `/etc/udev/rules.d/60-mando-uinput.rules`, `/etc/modules-load.d/mando-uinput.conf` y `~/.config/autostart/mando.desktop`. Las dos de `/etc` salen de `crate::udev::RULES_PATH`/`MODULE_PATH` —las mismas que leen las comprobaciones de `doctor`— y no de un literal paralelo. `--prefix DIR` toma las cuatro de `DIR` (`DIR/bin/mando`, `DIR/etc/…`), así que deshace una instalación escalonada y es la única forma de probarlo sin tocar `/etc` ni `/usr/local`.
- **Lo que se niega a tocar.** Una ruta que es un directorio se reporta y se deja; un error que no sea de permisos se reporta y hace salir con 1. Nada de `remove_dir_all` sobre un objetivo, ni comodines, ni rutas recordadas. Los ficheros vecinos que el instalador no escribió (`99-otro.rules`, `uinput.conf`, `otro.desktop`, `bin/otro-programa`) siguen ahí, byte a byte.
- **Un Mando en marcha se detiene primero, y con educación.** Se buscan los procesos cuyo `/proc/<pid>/exe` es ese binario exacto —el propio `mando uninstall` excluido, porque puede estar corriendo desde el fichero que va a borrar— y se les manda `SIGTERM` con el `kill` del sistema (`kill -TERM <pid>`), que es la ruta que `serve` ya maneja: retira `mando.local` y sale con 0. Nunca `SIGKILL`; si no atiende la petición en 5 s se nombra en el resumen y se continúa (desenlazar un binario en ejecución no rompe nada en Linux). Comparar por `exe` y no por nombre evita tocar un proceso que solo lleva «mando» en los argumentos.
- **Privilegios: una sola vez, y solo donde hacen falta.** Primero se borra directamente, así que un `uninstall` como root no pide nada y una instalación escalonada en un árbol del usuario tampoco. Solo las rutas que contestan `EACCES` se acumulan en **una** invocación de `pkexec` (preferido) o `sudo` con `rm -f --`, el mismo envoltorio que elige `find_wrapper` para `install.sh`, y la misma petición única. La señal va por el `kill` del sistema y no por una llamada propia: el workspace prohíbe `unsafe`, así que un `kill(2)` exigiría una dependencia nueva (la feature `signal` de `nix`) y eso sale de las superficies de esta tarea —raíz `Cargo.toml` y `Cargo.lock`—, además de ser más de lo que cuesta un programa que llevan todas las distros del ADR. Si no hay `kill`, el resumen lo dice y los ficheros se borran igual.
- **La configuración no es del instalador.** `~/.config/mando` y `$XDG_DATA_HOME/mando/layouts` se conservan y se listan como conservados, con la frase que dice cómo borrarlas. `--purge` las borra, junto al icono que publica la bandeja (`…/icons/hicolor/scalable/apps/mando-symbolic.svg`), **después** de imprimir lo que se pierde: nombres de dispositivos, layouts recordados, idioma, sonido, vibración, layout por defecto y los layouts creados en el panel.
- **Idempotente y sincero.** Una ruta que no está no es un error; una ejecución en la que no había nada dice «Mando no está instalado en este equipo» y sale con 0; la segunda ejecución sobre una instalación ya deshecha dice lo mismo. `--dry-run` imprime el mismo plan (con «con autorización» en las rutas del sistema) y no toca nada. El resumen separa lo borrado, lo que ya no estaba, lo borrado por `--purge` y lo que quedó sin borrar, y dice que la regla de udev deja de aplicarse al recargar o al reiniciar: no se ejecuta `udevadm`, porque el contrato son los ficheros del instalador.
- **El instalador ahora dice cómo se deshace.** `install.sh` gana tres frases (cabecera, `--help` y resumen): en una instalación del sistema `mando uninstall`, en una escalonada `mando uninstall --prefix DIR`, y el `--purge` con lo que pierde. El resumen escalonado dice el prefijo, no las rutas del sistema.
- **La configuración dice en qué forma está.** `CURRENT_VERSION = 2`; un fichero sin `version` es `LEGACY_VERSION = 1`, que es la forma de las dos etapas históricas (layout suelto por dispositivo, y después la tabla con `name` más los cuatro valores por defecto globales). Al cargar, `read` migra: (1) copia el fichero anterior a `config.toml.v<versión>.bak` con el mismo renombrado atómico; **la primera copia de una versión no se sobrescribe nunca**, así que `config.toml.v1.bak` es lo que la máquina tenía antes de que Mando reescribiera nada; si la copia no se puede escribir, no se migra; (2) serializa la forma actual y la escribe por el `ConfigWriter`, que es el renombrado de siempre, así que un corte deja el fichero viejo o el nuevo y el siguiente arranque vuelve a migrar; (3) deja un `INFO` que nombra la copia. La normalización que ya existía al leer (un `default_layout` vacío, un idioma que el diccionario no habla) queda escrita, que es justo lo que la versión permite saber. Un fichero de un Mando **más nuevo** se lee y no se reescribe: el guardado se rechaza con un aviso en vez de degradarlo y perder las claves que esta versión no conoce. Un fichero ilegible o corrupto sigue siendo un aviso en español, los valores por defecto y el servidor arrancando.
- **Una fixture por forma histórica, y qué prueba cada una.** `crates/mando-server/tests/config_migration.rs`, cinco tests sobre las únicas dos formas que existieron y una tercera que puede llegar:
  - `the_first_shape_migrates_and_keeps_every_value`: el fichero de la primera etapa (`default_layout = "racing"` + `[devices]` con `3f2a91c0d4e5b607 = "shooter"`, sin claves globales). Prueba que acaba equivalente (layout por defecto y layout recordado intactos, `es-ES`, sonido y vibración activos), que empieza por `version = 2`, que el dispositivo sin nombre conserva la forma corta, que la copia es el original byte a byte y que el directorio contiene exactamente `config.toml` y `config.toml.v1.bak`.
  - `the_second_shape_migrates_and_keeps_names_layouts_language_and_switches`: el de la segunda etapa (idioma `en`, los dos interruptores en `false`, un dispositivo con forma corta, uno con `layout` + `name = "Salón"` y uno que solo tiene nombre). Prueba que no se pierde ninguno de los seis valores y que la entrada que solo tiene nombre no inventa un layout.
  - `a_migrated_file_is_not_migrated_again`: las dos fixtures, cargadas dos veces, con un `ConfigWriter` que cuenta escrituras: la segunda carga escribe cero veces, el fichero no se mueve y la copia sigue siendo el original, no el resultado de la migración anterior.
  - `a_file_from_a_newer_mando_is_read_and_never_rewritten`: `version = 9` con una clave desconocida. Se lee, no se reescribe, no se toma copia y un `update_defaults` falla sin tocar el disco.
  - `a_crash_mid_write_leaves_a_readable_file`: un `ConfigWriter` que escribe el temporal a medias y falla el `rename` (el corte entre los dos pasos). Prueba que el fichero original sigue entero y legible, que esta carga ya tiene en memoria los valores migrados, que la copia se tomó **antes** del intento y que el siguiente arranque completa la migración.
  - Además: `tests/warnings.rs` gana una cuarta fixture en `broken_config_files_warn_once` (un fichero corrupto **con** `version = 2` sigue dando un aviso y los valores por defecto, no «forma desconocida»), y dos tests que afirmaban «la carga no reescribe el fichero» (`src/config.rs` y `tests/settings.rs`) pasan a afirmar lo que ahora es cierto: migrado una vez, con la copia al lado.
- **Los tests de desinstalación.** `crates/mando-app/tests/uninstall.rs` (cinco) y cinco unitarios en el módulo. `removes_exactly_the_installers_paths_and_keeps_the_configuration` instala con el `install.sh` real y escalonado, comprueba el plan de `--dry-run` sin cambios, desinstala y exige las cuatro rutas borradas y **seis** ficheros ajenos intactos (incluidos `~/.config/mando/config.toml` y un layout del usuario). `a_second_uninstall_is_not_an_error_and_says_there_was_nothing_left` cubre una máquina sin nada instalado y la segunda pasada. `the_configuration_is_kept_unless_purged_and_the_purge_says_what_it_loses` exige la frase de lo que se pierde, que el `--dry-run` no borre y que `--purge` se lleve ajustes, copia y layouts. `a_running_server_is_stopped_before_its_binary_is_removed` arranca el binario de verdad en una copia bajo el prefijo, espera `/health`, desinstala, exige que el resumen nombre el PID, que el binario desaparezca, que el proceso salga con **0** (la salida educada, no `SIGKILL`) y que el puerto deje de contestar. `an_uninstall_asks_for_privileges_once_and_only_for_the_path_that_needs_it` deja una de las rutas en un directorio sin permiso de escritura: el registro del `pkexec` falso tiene **una** línea y empieza por `rm -f --` y esa ruta, y las otras tres se borran sin preguntar.
- **Qué pone rojo a cada uno (observado, revirtiendo el mecanismo y restaurando a mano).** Quitar la llamada a `migrate`: rojos `the_first_shape…`, `the_second_shape…` y `a_crash_mid_write…` («the migrated file must lead with its version»). Quitar `config.version = CURRENT_VERSION`: rojos esos tres más `a_migrated_file_is_not_migrated_again` (la segunda carga escribe). Quitar el guardián de la versión más nueva: rojo `a_file_from_a_newer_mando…`. Sacar la entrada de autostart de `Paths::targets`: rojos el test de las rutas exactas y el de privilegios. Hacer que `servers()` devuelva vacío: rojo el del servidor en marcha. Purgar siempre: rojos el de la configuración y el de las rutas. Limpiar los directorios de los objetivos: rojos el de las rutas exactas y el de privilegios (se lleva los ficheros vecinos). Convertir «no estaba» en fallo: rojos el de idempotencia y el de la purga. Todos ellos verdes después de restaurar (`diff` limpio contra la copia).
- **Verificación.** `cargo run -p xtask -- ci` en verde con **417 tests** en 30 líneas `test result` (L61: 401 en 28), 0 fallos: 78 unitarios de `mando-app` (eran 73: +5 de `uninstall`), 106 unitarios de `mando-server`, 5 de `config_migration`, 5 de `uninstall`, 18 de instalador (eran 17: +1 del resumen que dice cómo deshacerse) y el resto igual. `fmt --all --check` y `clippy --workspace --all-targets -- -D warnings` limpios, sin `#[allow]` nuevo y sin `unsafe`.
- **El binario estático sigue siendo estático y sigue sirviendo.** `PATH=$HOME/.cargo/bin:$PATH cargo build --release --target x86_64-unknown-linux-musl -p mando-app` termina en 22,1 s y da 11 860 576 bytes; `file` dice `ELF 64-bit LSB pie executable, x86-64, … static-pie linked`, `ldd` dice `statically linked`, `--version` contesta `mando 0.1.0` y `uninstall --help` lista `--prefix`, `--purge` y `--dry-run`. Con `XDG_CONFIG_HOME`/`XDG_DATA_HOME`/`XDG_RUNTIME_DIR` temporales y un `config.toml` de la primera etapa, un `serve` suyo en el puerto 7611 contestó `/health`, registró `configuración migrada: la copia de la versión anterior queda en ese archivo path=…/config.toml.v1.bak from=1 to=2`, dejó el fichero con `version = 2` y la copia con el original, y se detuvo con `SIGTERM` por PID exacto (24384); el puerto quedó cerrado y no quedó ningún proceso.
- **Lo que sigue faltando, y una discrepancia que no se toca.** El ADR sigue prometiendo que `mando doctor` informa de la versión instalada frente a la última publicada: no existe, y ahora lo dice él mismo en T31. El camino de release sigue sin ejecutarse en GitHub y sin publicar nada. Y `ARCHITECTURE.md`, «Known friction», afirma que Tailwind va con `source(none)` y una lista explícita de fuentes: es falso en este árbol (`AGENTS.md` documenta lo contrario y `web/build-css.sh` escanea el repositorio entero). No se toca aquí porque no tiene relación con esta tarea; queda anotado.


**L63 (T32: una prueba de humo del panel en un navegador real, 2026-12-08):** el panel deja de tener comportamientos que solo se hayan visto a mano.

- **Lo que faltaba.** Todo lo que hace `/admin` —la tarjeta, la vista en vivo repintando un squircle, el marco 16:9 del editor, arrastrar un control, borrar una selección, la paleta dibujando los componentes reales, el cambio de idioma, `?connect=1`— se había comprobado con un Chromium headless a mano y con aserciones sobre el **texto servido**. Esas aserciones no ven una rejilla que se colapsa ni un arrastre que ya no empieza: no había rojo en CI para eso.
- **La forma del arnés.** `crates/mando-app/tests/panel_browser.rs` (solo Linux) arranca tres veces el binario real con el patrón de `second_instance.rs` —`HOME`/`XDG_*` en un directorio temporal, sin bus, matado por el `Child` que lo posee—, lanza un Chromium headless con `--remote-debugging-port=0`, perfil temporal y **grupo de procesos propio**, y habla con él por el protocolo DevTools con un cliente pequeño y bloqueante sobre `tungstenite`.
- **Sin Node.** `tungstenite = "0.30"` entra como *dev-dependency* del workspace y de `mando-app`; la versión ya estaba en `Cargo.lock` por axum. El arnés no instala npm ni ejecuta Node: el producto conserva su regla de cero Node y la prueba no la rompe. El teléfono es otro WebSocket a `/ws` que manda `device_info` y las pulsaciones del protocolo de siempre.
- **Descubrimiento del navegador.** Primero `MANDO_CHROMIUM` (si apunta a algo que no es un fichero, falla nombrando la ruta); después `chromium`, `chromium-browser`, `google-chrome`, `google-chrome-stable` y `chrome` en `PATH`; después `~/.cache/ms-playwright/chromium-*/chrome-linux64/chrome` (y `chrome-linux/chrome`). Sin ninguno, el test falla con la frase que dice cómo darlo. `MANDO_SKIP_BROWSER_TESTS=1` lo omite en local y lo dice por stderr; con `CI` puesto, el opt-out es un fallo deliberado, porque CI no omite esta prueba. Observado en las tres formas: sin caché y sin `MANDO_CHROMIUM`, rojo con el mensaje (también con `CI=true`); con el opt-out, verde y la línea «panel smoke test skipped»; con el opt-out y `CI=true`, rojo.
- **Qué afirma, y qué lo pone rojo.** (1) Una tarjeta por mando conectado y un `button_down` de `BA` por `/ws` que enciende el dibujo en menos de un segundo: rojo si falta la ruta del dibujo (`/preview/gamepad.svg`), si el canal admin no reenvía la pulsación o si el componente recibe el estado y no repinta —`PREVIEW_READY` o `PREVIEW_BA_LIT` agotan el plazo—. (2) Con un mando la rejilla resuelve a una columna y una fila y la tarjeta ocupa el ancho; con dos, dos columnas, una fila y los dos `top` iguales: rojo si `shapeGrid()` deja de escribir `--cols`/`--rows` o lo hace al revés. (3) El marco del editor mide 16:9 con delta ≤ 1 px y dentro hay 72 celdas y al menos cinco componentes reales (`mando-button`/`mando-pad`/`mando-joystick`): rojo si se pierde la proporción, si `renderPreview` deja de fijar el tamaño o si la capa de dibujo deja de construir componentes. (4) Elegir un layout en la barra izquierda lo carga (`data-editing`, nombre en el campo) y la marca «En uso» y `aria-current` se quedan en el layout del **dispositivo**, no en el elegido: rojo si `layoutEntry()` marca `model.id` en vez de `host.layout`. (5) Borrar una selección quita exactamente su código: se compara la lista ordenada de `mando-button` antes y después (un nombre menos) y se exigen intactos `mando-pad` y `mando-joystick`, con las 72 celdas: rojo si `clearRect` vacía de más o de menos. (6) `/admin?connect=1` abre el diálogo y deja `location.pathname + search + hash` en `/admin`: rojo si el panel ignora el parámetro o si no lo consume antes de abrir.
- **Robustez.** Puertos siempre del kernel (servidor y DevTools), cada proceso matado por el handle que lo posee (Chromium con `kill -KILL -<pgid>`, que se lleva renderer, GPU y zygote) y cada espera con plazo, así que una página colgada falla en vez de colgar la suite. Chromium corre con `HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME` y `XDG_RUNTIME_DIR` dentro del directorio temporal: no escribe en la configuración real. El primer fallo del arnés fue real y se vio: `Chromium never exposed a page target`, porque `/json/list` ignora `Connection: close` y hay que leer el cuerpo por `Content-Length` en vez de esperar EOF; corregido eso, los tres tests pasan.
- **El workflow.** `.github/workflows/ci.yml` nuevo, en cada push a cualquier rama y en cada pull request: instala el toolchain, deja `/dev/uinput` usable como ya hacía el de release, instala **Google Chrome por su `.deb`** y ejecuta `cargo run -p xtask -- ci`. No se usa `chromium-browser` de Ubuntu: es un envoltorio de snap y los snaps dentro de contenedores de CI son una trampa conocida; el `.deb` de Google es un paquete real, resuelve sus dependencias desde el archivo de Ubuntu y arranca headless con `--no-sandbox`, que la prueba pasa. El paso termina con `test -x "$MANDO_CHROMIUM"` y `--version`, así que un fallo de instalación es ruidoso y no un test omitido. `release-rust.yml` recibe el mismo paso y la misma variable, porque su «Run the checks» también ejecuta `xtask ci` y, con `CI` puesto, ya no puede omitir la prueba.
- **Verificación.** `cargo run -p xtask -- ci` en verde con **420 tests en 31 líneas `test result`** (L62: 417 en 30), 0 fallos: los 3 nuevos de `panel_browser` y el resto igual. `fmt --all --check` y `clippy --workspace --all-targets -- -D warnings` limpios, sin `#[allow]` nuevo y sin `unsafe`. La suite con navegador tarda **1,08 s** en el fichero `panel_browser` (los tres tests en paralelo) y la puerta completa **4,8 s** con todo compilado (23 s desde un árbol con cambios que recompilar).
- **Lo que no se puede verificar aquí.** El `ci.yml` nuevo no se ha ejecutado en los runners de GitHub: no está probado que el `.deb` de Google se instale allí sin intervención, que `/usr/bin/google-chrome-stable` sea la ruta que deja el paquete, ni que Chrome arranque headless con el sandbox del runner. La ruta de Playwright que se usa en local es de esta máquina, no de CI; el workflow va por `MANDO_CHROMIUM`. Tampoco se ha revertido una funcionalidad de `web/` para ver rojo: esa superficie queda fuera de esta tarea, así que el rojo de cada aserción se declara por su mecanismo, no observado contra una regresión del producto.

**L64 (T33: diagnóstico y restablecimiento en los ajustes, sin dos versiones de la verdad, 2026-12-09):** el panel deja de ser el único sitio donde no se puede saber por qué Mando no arranca, y la memoria de los dispositivos deja de necesitar un terminal para borrarse.

- **Dónde acabaron las comprobaciones, y qué se movió.** Las siete comprobaciones ya no viven en `crates/mando-app/src/doctor.rs`: son `crates/mando-server/src/diagnostics.rs`, porque el panel lo sirve el servidor y una segunda implementación detrás de la ruta habría divergido la primera vez que cambiara una frase o un veredicto. Se movieron `Outcome` (con su marcador `OK  `/`WARN`/`FAIL`), `Check`, los siete veredictos (`check_kernel_module`, `check_device_node`, `check_device_writable`, `discovery_check`, `check_port`, `firewall_check`, `autostart_check`), las sondas (`probe_discovery` con su plazo de dos segundos, `autostart_state`/`autostart_at`, y `check_firewall` con su `Machine` inyectable) y el bucle de impresión. Lo que se queda en `mando-app`: el parseo de la petición (`Request`, `Fix`), el despacho de los dos arreglos y `--probe-pad`. `udev::probe_device` pasa a ser una línea sobre `diagnostics::device_writable`, y `udev::DEVICE` se define desde `diagnostics::UINPUT_DEVICE`: un solo literal para el nodo en todo el programa.
- **Una sola función de veredicto, dos renderizadores.** `observe(PortProbe) -> Facts` ejecuta las sondas y no escribe nada; `report(&Facts) -> Vec<Check>` es el único sitio donde existe un veredicto; `render_lines`/`render_text` lo imprimen como lo imprime el terminal, y `GET /api/diagnostics` sirve las mismas `checks` **y ese mismo texto**. Lo que el panel copia es, byte a byte, lo que imprime `mando doctor`, así que el informe que se pega en una consulta no puede contradecir al terminal. `READY` y `BLOCKING` son constantes compartidas: la última línea del informe copiado y el error con el que `doctor` sale son la misma frase.
- **El puerto es el único hecho que difiere, y tiene que diferir.** Fuera del servidor la pregunta es si se puede hacer `bind` (`WARN` si lo ocupa otro, que casi siempre es un Mando ya instalado corriendo); dentro, el proceso es el que lo ocupa. `PortProbe::Free` y `PortProbe::Served` dicen cuál de las dos se pregunta, y el veredicto sigue siendo uno: `«{puerto} libre»`, `«{puerto} no disponible (…); ¿hay otra instancia en marcha?»` o `«{puerto} en uso por este servidor»`. Cualquier otra cosa habría sido un segundo veredicto o una mentira.
- **La ruta no hace esperar a nadie.** Las comprobaciones tardan segundos —Avahi solo tiene dos de plazo, el cortafuegos tres—, así que `GET /api/diagnostics` no las ejecuta dentro de la petición: `diagnostics::Book` arranca una ejecución en el *blocking pool* y contesta `{"state":"running"}` al instante, una petición que llega mientras corre se une a ella, y el panel pinta «Comprobando el equipo...» y vuelve a preguntar cada 400 ms hasta que la respuesta es `ready`. Un informe de menos de cinco segundos contesta sin tocar la máquina, que es lo que evita que el sondeo arranque una ejecución por sondeo; un modal reabierto más tarde recibe uno nuevo. La sección se rinde a los quince segundos y lo dice, así que una sonda atascada no deja el diálogo girando. `GET` es lo único que acepta la ruta: `POST`/`PUT`/`DELETE`/`PATCH` contestan `405`, y el test lo exige.
- **El privilegio no se movió, y se puede comprobar.** `--fix-udev` y `--fix-firewall` siguen en la línea de órdenes de `mando-app`. `diagnostics.rs` no abre un proceso: solo llama a las consultas de solo lectura de `crate::firewall` (`ufw status`, `firewall-cmd --state`/`--query-port`), y un test lo fija por dos vías: sobre una máquina con `ufw` que graba cada llamada, la petición del panel produce exactamente `ufw status` y ningún argumento de escritura ni escalada; y sobre el propio fichero, la parte de producción no contiene `std::process`, `Command::new`, `pkexec`, `std::fs::write`, `remove_file` ni `remove_dir`. Cuando una comprobación necesita un comando, lo dice en su frase (`«sudo modprobe uinput»`, `«mando doctor --fix-udev»`) y el panel lo enseña —y lo copia— como texto.
- **Los dos reinicios, separados porque no son el mismo acto.** `POST /api/devices/forget` llama a `ConfigStore::forget_devices`: vacía `[devices]` —el nombre propio y el layout recordado de cada dispositivo, y nada más— y deja el idioma, el sonido, la vibración, el layout por defecto y la copia de la migración como estaban. `POST /api/settings/reset` llama a `ConfigStore::reset_to_factory`: además pone `Config::default()` —`es-ES`, sonido y vibración activos, `default`— y refresca `SharedState::defaults`, así que el **siguiente** dispositivo recibe los valores de fábrica. Las dos respuestas son `{"success":true,"forgottenDevices":n,…}` con los cuatro valores y `rememberedDevices`, y el panel pinta lo que el servidor guardó.
- **Qué no tocan.** Los layouts que crea el usuario son ficheros del directorio de layouts, no entradas de `config.toml`: `tests/reset.rs` deja un `mio.json` y exige que siga idéntico después de los dos reinicios. Un mando conectado tampoco se toca: su nombre, su layout, su sonido y su vibración son suyos durante la sesión, y lo que se destruye es la memoria detrás de él, así que la próxima conexión llega como un dispositivo que nadie conoce. El test pone el sonido del mando en `false`, reinicia, y exige que el mando siga conectado con `soundEnabled: false`, con su layout, y **sin** haber recibido ningún mensaje por `/ws` a causa del reinicio.
- **Irreversible, atómico, y dicho antes y después.** Las dos rutas escriben por el mismo `save()` de siempre (temporal + renombrado) y restauran el estado anterior en memoria si el `save` falla: un `500` deja el fichero byte a byte como estaba y el servidor corriendo sobre lo que el fichero dice, y un fichero escrito por un Mando más nuevo **no se puede** reiniciar (se rechaza igual que cualquier otra escritura, para no perder sus claves). En el panel, cada botón pregunta primero en `window.confirm` nombrando la cuenta que el servidor acaba de dar —`rememberedDevices`, releído al pulsar, no el que el modal cargó al abrirse, porque una tarjeta que acaba de recordar un layout no puede quedar fuera de la cuenta— y lo que se pierde, y después escribe lo que pasó (`Olvidados n dispositivos…` / `Valores de fábrica restaurados y n dispositivos olvidados…`).
- **Los textos.** La sección traduce su armazón —título, «Comprobando el equipo...», el veredicto, los botones, las dos confirmaciones, los dos «hecho», `Correcto`/`Aviso`/`Fallo`— por `web/i18n.js` en `es-ES` y `en`. La **frase** de cada comprobación no se traduce en el panel: es la del servidor, la misma que imprime el terminal y la que se copia, y tener dos versiones de ella es justo lo que esta tarea prohíbe. Queda anotado aquí porque es la única frase del panel que no pasa por el diccionario.
- **Los tests, y qué pone rojo a cada uno (observado revirtiendo el mecanismo y restaurando a mano).** `tests/diagnostics.rs` (5): la ruta sirve exactamente `report(&facts)` y `render_text` (rojo con un segundo veredicto detrás de la ruta); un cambio en las sondas llega al panel sin reiniciar (rojo con el informe cacheado para siempre — observado quitando la ventana de frescura: «left: ok, right: fail»); el panel solo pregunta `ufw status` y no escala; la ruta es `GET` y nada más; y el módulo de las comprobaciones no puede arrancar un proceso. `tests/reset.rs` (7): olvidar deja el resto de la configuración y el layout del usuario (rojo si el botón reinicia todo); el de fábrica restaura el idioma, los dos interruptores, el layout y los dispositivos (rojo si perdona uno); el siguiente dispositivo recibe los valores de fábrica (rojo quitando `state.defaults = state.config.defaults()` — observado: el saludo llegó con `racing`, sonido y vibración apagados); un mando conectado conserva lo suyo y no recibe nada (rojo si el reinicio empuja ajustes); un fichero de un Mando más nuevo no se puede reiniciar, con el fichero byte a byte (rojo si se reescribe y pierde `[experimental]`); los dos son `POST` (rojo si un `GET` reinicia); y sin nada que hacer contestan `0` sin escribir (rojo si siempre escriben). En `config.rs`, cuatro unitarios más: olvidar conserva el resto, el de fábrica devuelve lo de una instalación nueva, un `save` que falla deja fichero y memoria intactos, y sin nada que hacer no se toca el disco. En `assets.rs`, dos tests sobre el texto servido (sección entre el cortafuegos y el pie, lee `/api/diagnostics`, sondea, copia `report.text`, dos botones con su `window.confirm`, nada de `sudo`/`pkexec`/`eval(` en la página, y las diecinueve claves nuevas en las dos columnas). En `panel_browser.rs`, `the_settings_dialog_diagnoses_the_machine_and_forgets_the_devices`: abre los ajustes, espera a que la sección esté `ready`, exige **siete** filas pintadas idénticas a las que sirve la ruta —frase por frase, así que un segundo juego de textos en la página falla—, que el botón de copiar esté disponible, que recordar un layout para el mando haga `rememberedDevices` 1, que el clic pregunte **una** vez con la cuenta en la frase y que el servidor pase a 0 sin desconectar la tarjeta.
- **Verificación.** `cargo run -p xtask -- ci` en verde con **442 tests en 33 líneas `test result`** (L63: 420 en 31), 0 fallos: 124 unitarios de `mando-server` (eran 106), 5 nuevos de `diagnostics`, 7 de `reset`, 38 de `assets` (eran 37), 67 unitarios de `mando-app` (eran 73: los diez de firewall/descubrimiento/autostart se mudaron a `mando-server`) y el resto igual. `fmt --all --check` y `clippy --workspace --all-targets -- -D warnings` limpios, sin `#[allow]` nuevo y sin `unsafe`.
- **El binario estático sigue siendo estático y sigue sirviendo.** `PATH=$HOME/.cargo/bin:$PATH cargo build --release --target x86_64-unknown-linux-musl -p mando-app` termina en 11,8 s y da 12 070 064 bytes; `file` dice `static-pie linked` y `ldd` dice `statically linked`. Con `HOME`/`XDG_*` temporales, `doctor --port 7611` imprime las siete líneas —una por línea, con el `Error` de las bloqueantes en la suya— y sale con 1 porque esta máquina tiene `ufw` y no permite el puerto; y un `serve --port 7612` suyo contestó `/health`, `GET /api/diagnostics` devolvió primero `{"state":"running","port":7612,"checks":[],"text":""}`, después `ready` con **siete** comprobaciones, `«7612 en uso por este servidor»` y el texto del terminal (`[OK  ] módulo uinput: cargado`), y se detuvo con `SIGTERM` por PID exacto (102810) dejando el puerto cerrado.
- **CSS y caché.** Las clases nuevas (`flex-wrap`, `border-danger`, `text-brand`, `min-w-0`) van regeneradas con `web/build-css.sh` (Tailwind 4.3.5, `sha256 c2d4859…`) y `CACHE_NAME` sube a `mando-v36`, porque el panel y `styles.css` cambiaron. `node --check` limpio en `web/i18n.js` y en el módulo de `admin.html`.
- **Lo que no se prueba aquí.** Que `ufw` bloquee el puerto de esta máquina es lo que hace rojo el `doctor` del binario estático, y no un fallo de la tarea: el arreglo está en el terminal (`--fix-firewall`) y no se ejecutó. El `.github/workflows/ci.yml` sigue sin correr en GitHub, así que el smoke test nuevo solo se ha visto en esta máquina, con el Chromium de la caché de Playwright. Y el reloj de cinco segundos del informe es una ventana temporal: un test que la usa (`a_check_that_changes_reaches_the_panel_without_a_restart`) duerme 5,1 s, así que ese fichero tarda lo suyo aunque no haya nada que compilar.
**L65 (T34: el servidor y el móvil hablan el idioma elegido, y la versión sale de la hoja de estado, 2026-12-09):** el panel ya estaba traducido y las palabras del servidor no: con el panel en inglés, un `error` de ruta, el `notice` de una tarjeta y el saludo de un mando llegaban en español. Ahora salen de una sola tabla, en el idioma que el panel guardó, y el móvil habla ese mismo idioma.

- **Dónde acaban las frases.** `crates/mando-server/src/messages.rs`: `Locale` (`Spanish`, `English`), `Message` con dieciocho variantes —cuerpo inválido, identificador y nombre de layout, layout ausente o que no existe, layout no guardado, layout no borrado, aviso de layout que no sobrevive, ajustes que no sobreviven, reinicio no guardado, cliente no encontrado, idioma no disponible, los tres rechazos de nombre, nombre no guardado, nombre sin dispositivo y el saludo—, y dos columnas privadas, `spanish()`/`english()`, una línea por variante en cada una. El panel pinta lo que recibe tal cual: no hay una segunda copia de estas frases en `web/i18n.js`, que es lo que el panel no puede permitirse. Desaparecieron las seis constantes que las guardaban dispersas (`LAYOUT_NOT_SAVED`, `SETTINGS_NOT_SAVED`, `RESET_NOT_SAVED`, `BLANK_LAYOUT_NAME`, `NAME_NOT_SAVED`, `NAME_WITHOUT_DEVICE`), los literales de las rutas de layouts y la frase que `Session::hello` formateaba a mano.
- **Cómo viaja el idioma, y por qué así.** No viaja: el servidor lo lee de `config.toml`, que es el sitio donde el panel ya lo escribe y donde el móvil lo lee. `SharedState::locale()` lo consulta en el momento de componer cada frase, con `Locale::from_setting`, así que un cambio en el modal llega a la siguiente respuesta sin reiniciar. Se descartaron las otras dos opciones por el mismo motivo: `Accept-Language` lo pone el navegador e informa del idioma del sistema, no del que el usuario eligió —un panel en español con el sistema en inglés recibiría frases en inglés, que es exactamente «un idioma que nadie pidió»—, y un parámetro en la petición o en el socket sería un segundo sitio que validar en cada ruta y que un navegador puede reclamar a su gusto. Con el valor guardado no hay nada que creer: ya se rechazó al escribirlo (`400`) y se normaliza al leerlo, así que «ausente o desconocido → español» es estructura y no una comprobación repetida.
- **El respaldo, en un solo sitio.** `Locale::from_setting` responde `English` solo para `"en"` y `DEFAULT` (`Spanish`) para todo lo demás, incluido `es-ES`, la cadena vacía y cualquier valor editado a mano. Las rutas no deciden nada: `message_response(StatusCode, Locale, Message)` es el único sitio donde se construye el cuerpo `{"error": …}` y de él salen `layout_not_found`, `layout_refused`, `layout_not_saved` y `reset_refused`; `settings_response` recibe el `Locale` para los dos avisos de tarjeta; `NameError::notice()` traduce un rechazo a su `Message`; y `Session::hello(number, locale)` compone el saludo con la misma tabla. `axum`'s frame type pasa a llamarse `WsMessage` en `lib.rs`, para que `Message` signifique «frase» y no «mensaje del socket».
- **La app táctil.** `web/index.html` importa `/i18n.js` y hace `await loadStoredLocale()` en un módulo **antes** de los componentes: como los scripts de módulo se ejecutan en orden, el pad se pinta en el idioma correcto desde el primer fotograma en vez de corregirse al primer evento del socket. `loadStoredLocale()` lee `GET /api/settings` —la misma ruta que el panel escribe— y, si falla, deja la página en `es-ES` en lugar de dejarla sin palabras. `mando-gamepad.js` ya no guarda ni un literal: pide `t('phone.connecting')`, `t('phone.disconnected')`, `t('phone.error')` y `t(CONNECTED)`, y `setStatus(key)` decide la visibilidad por la clave y no por el texto, así que traducir no puede ocultar el aviso. Las cuatro claves nuevas están en las dos columnas del diccionario: `Conectando...`/`Connecting...`, `Conectado`/`Connected`, `Desconectado. Reconectando...`/`Disconnected. Reconnecting...`, `Error de conexión`/`Connection error`. Lo que el móvil enseña en inglés es, por tanto, su estado de conexión y nada más: la ficha del dispositivo, el número de mando y los ajustes se leen en el panel. Se deja como estaba lo que no es una frase traducible: las letras de los botones (`A`/`B`/`X`/`Y`, `LB`/`RB`/`LT`/`RT`, `L3`/`R3`, `SELECT`/`START`) de `web/layouts/diccionario.js`, que son la etiqueta del mando y no una palabra; y el `text/plain` de `GET /api/qr` cuando falla, que es el cuerpo de un `<img>` roto y no lo lee ninguna persona.
- **La versión, fuera de la hoja de datos.** La cabecera ya no la llevaba; la hoja de la píldora de estado la seguía enseñando junto a la dirección, el nombre mDNS y el número de mandos. Sale de `renderStatusTooltip` —y de su firma de repintado, para que no quede un valor que reconstruya la hoja sin cambiar nada— y también del diccionario (`status.version` en las dos columnas). `_status.version` tiene un solo lector, `paintVersion`, que escribe el pie del modal de ajustes con `t('settings.version', { version })`: un número, un sitio.
- **Los tests, y qué pone rojo a cada uno (observado: mutación temporal del mecanismo y restauración a mano).** `crates/mando-server/tests/messages.rs` (4, nuevo): un `error` de ruta en el idioma guardado —un layout inexistente, un idioma no disponible, un layout por defecto inexistente— (rojo con `SharedState::locale()` devolviendo `es-ES`: «left: String("Layout no encontrado"), right: "Layout not found"»); ausente o desconocido cae en español, con el fichero sin `language` y con `language = "fr"`, y con las tres respuestas de `Locale::from_setting` (rojo con un `from_setting` que manda lo desconocido a inglés: «left: English, right: Spanish»); el saludo que recibe un mando (rojo con el saludo formateado en la sesión: «left: String("Conectado como Mando 1")»); y el aviso de tarjeta de un nombre sin dispositivo, más el caso de nombre vacío que no lleva aviso. En la librería, tres unitarios de la tabla —cada variante dice algo distinto en las dos columnas, y los valores se interpolan— y uno de sesión, `hello_speaks_the_language_it_is_given`. En `assets.rs` (40, dos nuevos): la hoja de estado ya no lleva la versión —se extrae el cuerpo de `renderStatusTooltip` y se exige que diga la dirección, el mDNS y los mandos y que no contenga la palabra `version`, que el pie del modal siga imprimiéndola y que el diccionario no guarde ya `status.version`—, y la app táctil habla el idioma guardado —la página importa `/i18n.js` y llama a `loadStoredLocale()` antes del componente, el componente no guarda ni un literal en español, y las cuatro claves `phone.*` están en las dos columnas con las frases traducidas—. Se actualizan dos aserciones que fijaban lo contrario: la lista de marcadores de la hoja y `admin_header_carries_the_source_pill_and_never_the_version`, que exigía `status.version` en la página y ahora exige `_status.version` en el pie y **prohíbe** `t('status.version')`. Rojo observado devolviendo la fila de la versión a la hoja (los dos tests de la hoja y el de la cabecera), quitando el módulo de `index.html` (el de la app táctil, que además agota el plazo en el navegador) y devolviendo un literal en español al componente (el de la app táctil y el del diccionario completo). En `panel_browser.rs` (5, uno nuevo), `the_phone_speaks_the_language_the_panel_chose`: escribe `language = "en"` en el `config.toml` del directorio temporal antes de arrancar el servidor, abre `/` en el Chromium headless y exige que el chip diga `Connected`, que `<html lang>` sea `en`, que el dibujo se construya —una traducción que no termina de pintar es una pantalla en blanco— y que el saludo del socket empiece por `Connected as Mando `, con el número leído del roster porque la propia página ya ocupa un mando; rojo observado quitando el módulo de `index.html`: «timed out after 15s waiting for the pad to greet in English». Y `tests/reset.rs` cambia una aserción: el fichero de ese test guarda `language = "en"`, así que el reinicio rechazado contesta ahora `The change could not be saved: nothing was forgotten` — es la regla nueva, no una cesión.
- **CSS y caché.** No se añadió ninguna clase: la hoja se regeneró con el motor fijado (`4.3.5`) en un fichero fuera del árbol y `cmp` la dio idéntica byte a byte, así que `web/styles.css` no cambia y no hay nada que commitear por ese lado. `CACHE_NAME` sube a `mando-v37` porque `index.html`, los componentes y `i18n.js` cambian y un cliente con la PWA instalada no puede quedarse con el módulo viejo. `node --check` limpio en `web/i18n.js`, `web/components/mando-gamepad.js` y `web/sw.js`.
- **Verificación.** `cargo run -p xtask -- ci` en verde con **453 tests en 34 líneas `test result`** (L64: 442 en 33), 0 fallos: 128 unitarios de `mando-server` (eran 124), 4 nuevos de `messages`, 40 de `assets` (eran 38), 5 de `panel_browser` (eran 4) y el resto igual. `fmt --all --check` y `clippy --workspace --all-targets -- -D warnings` limpios, sin `#[allow]` nuevo y sin `unsafe`.
- **El binario estático sigue siendo estático.** `cargo build --release --target x86_64-unknown-linux-musl -p mando-app` con el toolchain de `~/.rustup` (el `cargo` del sistema no trae el `std` de musl) y un `CARGO_TARGET_DIR` fuera del árbol: 12 072 432 bytes, `file` dice `static-pie linked` y `ldd` dice `statically linked`.
- **Lo que no se prueba aquí, y lo que se deja a propósito.** No se ha abierto el pad en un iPhone real ni se ha mirado un panel inglés con los ojos de un usuario: lo que hay es el Chromium headless de la suite sobre `/` y `/admin`. Las frases de `diagnostics.rs` y las de `mando doctor` **siguen en español a propósito**: son el texto del terminal, el panel las copia tal cual y partirlo en dos idiomas sería la segunda versión de la verdad que la tarea T33 prohíbe. El temporal de esta tarea vive en `/tmp/mando-L65-*` y se deja en su sitio, como pedía el encargo.

### L66 — pulido

- El letterbox de la ficha del editor pasa de `#000` al gris del panel: negro sobre
  `#151515` se leía como un paspartú dentro de otro paspartú.
- `Cargo.toml` pierde `[workspace.package] authors`, que nadie usaba y hacía que cada
  `cargo build` avisara. La compilación queda sin avisos.
- `+ Nuevo layout` deja el campo vacío con su marcador: el `Mi Layout` que se veía era
  el `placeholder`, no un nombre puesto. Se confirmó que el guardado ya rechaza un
  nombre en blanco.
- La rama analógica de los gatillos sigue inalcanzable: los layouts envían `LT`/`RT`
  como botones, no como eje. Queda anotado como deuda, no tocado.
- `mando doctor` comparando la versión instalada con la última publicada sigue sin
  existir; ADR 0004 lo declara pendiente y no se ha inventado aquí.


**L67 (T35: `mando doctor` dice si hay un Mando más nuevo, 2026-12-10):** la última
frase que el ADR 0004 prometía y no tenía, en sus propias palabras: «el propio
`install.sh` actúa como actualizador al reejecutarse; `mando doctor` informa de la
versión instalada frente a la última publicada». Ahora es la octava comprobación.

- **Dónde pregunta.** `https://api.github.com/repos/verdulife/mando/releases/latest`,
  sin autenticar y de solo lectura: un `GET`, un `tag_name`. El repositorio es una
  constante (`update::RELEASE_REPOSITORY`) y `crates/mando-server/tests/update.rs`
  la compara con el `UPSTREAM_REPOSITORY` de `install.sh`: avisar de una release que
  el instalador no puede descargar sería peor que callarse. `MANDO_RELEASE_URL`
  permite apuntar la comprobación a otro sitio —un test, un espejo— y solo se acepta
  con `http://` o `https://`; un valor inútil se descarta con un aviso y se usa el
  repositorio.
- **Cómo pregunta, y por qué con un proceso.** Nada en este workspace habla TLS, y un
  binario estático que llevara su propia pila TLS y su almacén de certificados raíz
  sería otro producto, con la obligación de mantenerlo al día. Se pregunta con
  `curl` y, solo si no está instalado, con `wget`: los dos programas que `install.sh`
  ya necesita para descargar Mando. Un sistema sin ninguno contesta «no se pudo
  comprobar», que no es un fallo. El proceso vive en
  `crates/mando-server/src/update.rs` **precisamente** para que `diagnostics.rs`
  siga siendo el módulo que no arranca ninguno, y un test lo fija por los dos lados:
  `diagnostics.rs` no contiene `Command::new`, y `update.rs` tiene exactamente un
  `Command::new`, dos únicos nombres de programa (`curl`, `wget`), una URL que
  empieza por `https://` y ningún argumento de escritura (`-o`, `--data`, `-X`,
  `--upload-file`…).
- **Las tres respuestas, y ningún rojo.** «Al día: la última versión publicada es
  X (esta es Y)» (`OK`), «hay una versión más nueva publicada (X); esta es Y, y se
  actualiza volviendo a ejecutar el instalador o bajando el AppImage nuevo» (`WARN`,
  porque Mando funciona y la actualización la decide el usuario) y «no se pudo
  comprobar si hay una versión más nueva (motivo); esta es Y y Mando funciona sin
  conexión, así que no hay nada que arreglar» (`WARN`). Ninguna es `FAIL`, así que
  `is_blocking` no cambia y `doctor` no puede salir distinto de cero por esto: sin
  red, con un DNS roto, con el plazo agotado, con un proxy que se come la petición o
  con una respuesta que no es la esperada, la máquina no está rota. El cuarto camino
  —un `tag_name` que no es una versión, como `nightly`— cae en la misma respuesta en
  vez de inventar una versión a la que actualizarse. Las versiones se comparan por
  números, no como texto: `0.10.0` es más nueva que `0.9.0`.
- **El plazo, y quién espera.** Dos segundos para el intento entero: un solo cliente,
  sin reintentos —reintentar con `wget` tras un `curl` fallido gastaría el
  presupuesto dos veces y convertiría dos segundos en cuatro en la máquina que
  importa, la que no tiene ruta—, `--max-time`/`--timeout` en el programa y un plazo
  propio en `update.rs` que hace `kill` al hijo aunque su bandera no cubriera el
  atasco (los dos flujos se drenan en su propio hilo, con tope de 64 KiB, para que un
  cliente charlatán no bloquee la espera). Así `doctor` sigue siendo un comando que
  se espera, y la ruta del panel no espera nada: las comprobaciones siguen yendo al
  *blocking pool* y la petición contesta `running`.
- **La caché, y por qué un programa que arranca al entrar la necesita.** Mando
  arranca con la sesión, así que sin caché preguntaría a GitHub una vez por sesión y
  una máquina aislada pagaría el plazo entero en cada entrada para que le dijeran lo
  que ya sabía. La etiqueta publicada se cree **seis horas** (cuatro preguntas al día
  como mucho; una respuesta con horas de retraso en el peor caso, y un Mando recién
  actualizado no se cree nada raro porque su propia versión ya es la publicada) y
  vive en una línea de `$XDG_CACHE_HOME/mando/latest-release`, o bajo
  `~/.cache/mando` si la variable no está. Es un fichero que se puede borrar sin
  romper nada: la siguiente comprobación vuelve a preguntar. Solo se guarda el
  acierto, nunca el fallo, porque un portátil que estaba sin red hace un minuto es
  justo el caso que no puede quedarse equivocado durante horas. La escritura es
  temporal + renombrado con el pid en el nombre temporal, y si falla solo deja una
  línea de registro: la caché es una economía, nunca un requisito.
- **Una sola implementación para los dos.** El veredicto se decide en
  `diagnostics::check_update` a partir de `update::compare`, y `Facts` gana el campo
  `published: Result<String, String>` (lo observado, como `discovery`), así que el
  terminal y el panel dicen lo mismo porque es la misma función. La versión de
  referencia es `mando_server::VERSION` (`[workspace.package] version`), que es
  también la que imprimen `mando --version` y `/health`: `mando-app` deja de tener su
  propio `env!("CARGO_PKG_VERSION")` y usa esa constante. La comprobación va la
  última, después de `autostart`: es la única que es noticia y no requisito, y el
  orden de las siete anteriores no se mueve.
- **Los tests, y qué pone rojo a cada uno (observado revirtiendo el mecanismo y
  restaurando a mano).** En `update.rs`, diez unitarios: el endpoint es el del
  instalador (rojo si la constante cambia y el test del instalador no); un
  `MANDO_RELEASE_URL` inútil no sustituye al repositorio (rojo aceptando
  `api.github.com` o `ftp://`); los clientes no llevan ningún argumento de escritura
  (rojo añadiendo `-o`); las versiones se comparan por números (rojo comparando
  texto: «left: Some((1, 0, 0)), right: None» fue justo el fallo del primer borrador
  con `v1.x.0`); las tres respuestas salen de una sola comparación; un cuerpo sin
  `tag_name` no es una versión; la caché se resuelve por XDG; una etiqueta guardada
  se sirve sin preguntar (rojo si la caché se escribe y no se lee); una ventana de
  cero no reutiliza nada (rojo con la ventana decorativa); y sin caché se pregunta y
  el fallo no se guarda. En `diagnostics.rs`, tres unitarios: al día es `OK` y nombra
  la versión; una más nueva es `WARN` y nombra la publicada; un plazo agotado, un
  `404` y un portal cautivo son el mismo `WARN` con su motivo y ninguno bloquea.
  `tests/update.rs` (5): el repositorio coincide con `install.sh` (rojo en un fork),
  una respuesta real por el cliente real se guarda (rojo sin caché), una respuesta
  mal formada no se guarda (rojo guardando el fallo), un endpoint atascado se corta
  en el plazo —medido con `Instant`, presupuesto de 200 ms, tope de 2 s— (rojo sin
  plazo propio: el test se colgaría) y la comparación por números. `tests/diagnostics.rs`
  (8, tres nuevos): la octava fila en el panel y en el texto que se copia, idéntica a
  `report(&facts)` y terminando en `READY` aunque haya versión nueva (rojo con un
  segundo veredicto detrás de la ruta, o con la comprobación añadida solo al panel);
  un sondeo de versión atascado (1500 ms) no retrasa la petición —contesta `running`
  en menos de 500 ms y el informe llega después— (rojo con la comprobación dentro de
  la petición); y la sonda solo ejecuta dos clientes de solo lectura sobre una URL
  `https` (rojo con un tercer programa, con un `Command::new` de más o con un
  endpoint en claro). `panel_browser.rs` sube de siete a **ocho** filas pintadas.
  `crates/mando-app/tests/update_check.rs` (3, nuevo) usa el binario de verdad con
  `MANDO_RELEASE_URL` en un stub de loopback: una versión nueva es la última línea,
  es `[WARN]` y no hay ningún `[FAIL] versión` (rojo si la actualización bloquea);
  sin red la línea dice «no se pudo comprobar» y no se guarda nada (rojo cacheando el
  fallo); y la segunda ejecución se contesta desde la caché con el stub contando sus
  conexiones (rojo preguntando en cada arranque).
- **Verificación.** `cargo run -p xtask -- ci` en verde con **477 tests en 36 líneas
  `test result`** (L66: 453 en 34), 0 fallos: 141 unitarios de `mando-server` (eran
  128: diez de `update`, tres de `diagnostics`), 8 de `tests/diagnostics.rs` (eran 5),
  5 del `tests/update.rs` nuevo, 3 del `update_check.rs` nuevo y `panel_browser` con
  sus 5 igual. `fmt --all --check` y `clippy --workspace --all-targets -- -D
  warnings` limpios, sin `#[allow]` nuevo y sin `unsafe`.
- **La suite no sale a la red, y se comprobó de dos maneras.** Primero con dos
  envoltorios de `curl` y `wget` en el `PATH` que registran la URL de cada llamada y
  luego ejecutan el cliente real: `cargo test --workspace --no-fail-fast` en verde
  (477/0) y el registro entero apunta a `127.0.0.1` —los stubs de `tests/update.rs`,
  de `update_check.rs` y el puerto cerrado del panel—; ni una sola petición a
  `api.github.com`, que es lo que el panel usaría si nadie lo apuntara a otro sitio.
  Después, la suite entera dentro de `unshare -rn` (sin red, solo loopback):
  457 pasan y 20 fallan, y los veinte son por ser **root** dentro del espacio de
  nombres —el instalador se niega a ejecutarse como root, `uninstall` espera pedir
  privilegios, y dos tests de guardado se apoyan en que un directorio de solo lectura
  no se puede escribir, cosa que root ignora—, ninguno por red. Es un artefacto de
  la prueba, no del cambio: fuera del espacio de nombres pasan.
- **El binario estático sigue siendo estático.** `cargo build --release --target
  x86_64-unknown-linux-musl -p mando-app` con el toolchain de `~/.rustup` y
  `CARGO_TARGET_DIR` fuera del árbol: 12 116 376 bytes, `file` dice `static-pie
  linked` y `ldd` dice `statically linked`. Con `HOME`/`XDG_*` temporales y
  `MANDO_RELEASE_URL` en un puerto cerrado, `doctor --port 7613` imprime las **ocho**
  líneas y la última es `[WARN] versión: no se pudo comprobar … «curl» terminó con
  exit status: 7: curl: (7) Failed to connect …`; sale con 1 por el `FAIL` de
  cortafuegos que ya existía (L64), no por la versión. Contra un stub de loopback que
  publica `v0.9.9`, la línea es `[WARN] versión: hay una versión más nueva publicada
  (v0.9.9); esta es 0.1.0 …`, el fichero `latest-release` aparece con `v0.9.9`, y una
  segunda ejecución con el stub ya parado sigue contestando `v0.9.9` desde la caché.
- **CSS y caché.** `web/styles.css` no cambia: regenerado con el motor fijado
  (`4.3.5`) en un fichero fuera del árbol y `cmp` lo dio idéntico byte a byte, así
  que no hay nada que commitear por ese lado. `CACHE_NAME` no sube porque ningún
  fichero servido cambia: el panel pinta una fila más sin tocar `admin.html` ni
  `i18n.js`, y el test del navegador lo comprueba sobre las ocho pintadas.
- **Lo que no se prueba aquí.** La respuesta real de GitHub: forma exacta del cuerpo,
  límite de peticiones sin autenticar y comportamiento a través de un proxy de
  verdad. Nada se ha publicado nunca —no hay tag ni release—, así que «hay una
  versión más nueva» solo se ha visto contra un stub y «al día» solo con la versión
  del binario contra sí misma; la primera release real será la primera vez que la
  comprobación lea un `tag_name` publicado de verdad. El temporal de esta tarea vive
  en `/tmp/mando-L67-*` (incluido el `CARGO_TARGET_DIR` musl) y se deja en su sitio,
  como pedía el encargo.

### L68 — actas sin firma, y por qué se quedan así

Dos actas de revisión siguen sin firmar y no se van a firmar en este clon:

- **T5.2** (`review-eae32f3c666c079a`): la revisión terminó en `escalated` por
  `downgraded_causal_findings: R3-001 / unverified_location`. El defecto era real y se
  corrigió en T5.3; lo que faltó fue la localización verificable que la revisión pedía.
- **T7**: `review start` falló tres veces con `provider-unavailable`,
  `lineage_created: false`, sin mutación y **sin diagnósticos**. No hay nada que firmar.

El usuario decidió no reportar el defecto al proveedor, y RDD quedó desactivado para
este clon (`clone-local: off`, global sigue activo). Se deja constancia en lugar de
inventar una firma: una revisión sin acta es una revisión que no ocurrió, y fingirla
sería peor que admitirlo.


**L69 (T36: la prueba del panel corre en un runner de GitHub sin el protocolo DevTools, 2026-12-11):** el panel ya tenía una prueba que pulsaba, arrastraba y medía. Lo que no tenía era una que CI pudiera terminar.

- **El atasco, y por qué no se vuelve a intentar.** Dos rondas de runner, con migas añadidas: el cliente conecta, habilita el dominio de la página, pide la navegación, recibe la respuesta y se queda dentro de **una única llamada bloqueante** —sin error, sin el breadcrumb de los quince segundos, con los plazos de lectura puestos en el socket y un `panic` preparado para cualquier error de lectura, así que la explicación habitual no vale—. Se acepta el diagnóstico del encargo y no se gasta otro presupuesto en él: el Chrome del runner no completa lo que el de esta máquina hace en dos segundos.
- **El mecanismo nuevo, y por qué no puede colgarse igual.** `chrome --headless=new --dump-dom --virtual-time-budget=2000 <url>`: carga la página, la deja correr ese presupuesto de tiempo virtual y escribe `document.documentElement.outerHTML` por stdout. No hay socket al navegador, ni protocolo, ni handshake que esperar: o el proceso termina e imprime, o el arnés mata su grupo de procesos (`process_group(0)` + `kill -KILL -<pid>`) a los quince segundos. Medido: cada volcado cuesta entre 0,5 y 1 s, y un presupuesto de 0 no imprime nada y solo lo corta el plazo. Todo fallo —salida distinta de cero, stdout vacío, plazo agotado— imprime el **registro propio del navegador**, que el arnés deja en `chrome.log` dentro de su directorio temporal: el mismo nombre que el grupo de diagnóstico de `ci.yml` ya recorre y recorta.
- **Qué se afirma en CI ahora.** Cinco tests nuevos en `crates/mando-app/tests/panel_browser.rs`, familia `Dom`, todos sobre la página real servida por el binario real en una sesión temporal:
  - `the_dom_of_a_booted_panel_carries_its_header_empty_state_and_dialogs` — `<html lang="es-ES">`; «Ningún dispositivo conectado.» pintado desde el diccionario y no el `<p>` vacío que sirve el servidor; «Añadir»; el título del modal de conexión; y `data-i18n="status.connecting">En línea`, que es la única palabra que escribe `setServerState(true)` cuando el canal admin abre, así que el panel está **conectado** y no solo maquetado. Exige además que un `/admin` llano no abra el diálogo (`open` ausente del `<dialog>`) y que el modal de ajustes siga en el DOM. Rojo: un boot que lanza antes de pintar, un diccionario que no se aplica, un `<dialog>` que se fue del marcado.
  - `the_connect_parameter_opens_the_dialog_in_the_dom` — el `<dialog>` con `open` y la dirección que el servidor sirve, leída del `<img src="/api/qr?url=http%3A%2F%2F…%3A<puerto>%2F">` y de `#url-list`. Rojo: un panel que ignora `?connect=1`, o un diálogo que nunca pregunta `/api/status` y no pinta ni QR ni dirección.
  - `the_dom_of_the_demo_shows_the_running_game` — `<body style="background: rgb(11, 11, 13);">` (la paleta que el propio módulo del juego escribe) y un `<canvas id="c">` con `style="width: …px"`, que es el tamaño que calcula `fit()` y no el del marcado; más `<title>PIXEL BRAWL</title>` y `<html lang="es">`. Rojo: el módulo del juego que no se ejecuta, o `/demo` sirviendo otra cosa.
  - `the_dom_of_the_panel_speaks_the_language_the_server_stored` — con `language = "en"` escrito en `config.toml` **antes** de arrancar el servidor: `<html lang="en">`, «No device connected.», «Add», «Connect a device», y **prohíbe** «Ningún dispositivo conectado.». Rojo: pintar antes de leer el idioma guardado, o tomarlo del navegador.
  - `a_connected_pad_reaches_the_dom_as_a_card` — con un mando ya conectado por `/ws`, `--cols: 1` y `--rows: 1`, la insignia `aria-label="Mando 1"`, exactamente un `<mando-preview ` y el estado vacío con `hidden`; con dos, `--cols: 2` y las dos insignias. Rojo observado: sin conectar el mando, cinco volcados y el fallo nombra la URL y la expectativa.
- **Qué se quedó en local, y por qué.** Pulsar (un `button_down` que enciende el dibujo en menos de un segundo), el marco 16:9 medido, las marcas de la barra lateral, el borrado de una selección y el parámetro **consumido** —`history.replaceState` deja `location` en `/admin` y un volcado del DOM no tiene barra de direcciones—. Son cinco de los seis tests de la familia `Cdp`, que no cambian ni una aserción.
- **La omisión, dicha en una línea.** `Family::Cdp` bajo `CI` imprime una sola línea y devuelve `None`: «the CDP tests are skipped here: Google Chrome on the ubuntu-24.04 runner parks inside one blocking DevTools call after Page.navigate (no error, no read timeout, no further breadcrumb for three minutes), so the interaction assertions never finished on two runner rounds; the DOM assertions in this file are what CI runs instead. Restore them with MANDO_CDP_BROWSER_TESTS=1 on a runner whose Chrome completes Page.navigate, or run this file locally, where CI is unset and they pass in about two seconds.» Observado de las tres maneras: `CI=true` con el Chromium local → 10 tests, 5 omitidos con esa línea y los 5 de DOM en verde en **4,66 s**; `CI=true MANDO_CDP_BROWSER_TESTS=1` → los `Cdp` vuelven a correr y pasan; `MANDO_SKIP_BROWSER_TESTS=1` sigue omitiendo en local y bajo `CI` **falla** para la familia `Dom` («CI must run the panel's browser assertions, but MANDO_SKIP_BROWSER_TESTS is set»), porque lo que CI no puede permitirse es quedarse sin aserciones.
- **Los volcados no son deterministas, y se dice en el fichero.** Chrome imprime el DOM cuando vence el presupuesto de tiempo virtual, y eso puede ocurrir mientras el socket `/ws/admin` de la página sigue en el handshake: medido aquí, la instantánea del canal pierde esa carrera en torno a una de cada diez corridas (4 de 38 volcados con un mando conectado; una tanda de ocho perdió dos y las de 500 ms y 30 s de presupuesto no perdieron ninguna). Por eso una expectativa positiva se vuelve a muestrear hasta cinco veces. No es una segunda oportunidad para el panel —una regresión no enseña el marcado en ningún intento— y el fallo imprime el último DOM alrededor de `#clients-list` y el registro del navegador.
- **Rojo observado, sin tocar `web/`.** `web/` queda fuera de la superficie de esta tarea, así que el rojo se modeló mutando el arnés y restaurándolo a mano: apuntar `page()` a `/` (la página del móvil, que no tiene cabecera, ni diálogo, ni lienzo, ni tarjetas) hace fallar **los cinco** con su frase; y en la prueba de la tarjeta, dejar de conectar el mando hace fallar exactamente esa aserción sobre el panel real. Un tercer intento —`--blink-settings=scriptEnabled=false`— **no** sirve como modelo: Chrome no imprime DOM y el test falla por el guardia de DOM vacío, no por la aserción; se descartó y se dejó anotado.
- **El workflow.** El paso «Test the panel in a browser» conserva el límite de cuatro minutos, la salida a un archivo temporal con `cat` al final y el barrido de huérfanos. El barrido gana `pkill -f google-chrome-stable`, porque en el runner el binario no se llama `chrome-linux64`; el grupo de diagnóstico sigue imprimiendo cada `chrome.log` reciente, que es donde el arnés deja el registro del navegador. `release-rust.yml` cambia solo sus dos comentarios: también ejecuta `xtask ci`, donde `Cdp` se omite y `Dom` corre con el Chrome que ese workflow ya instala. Los dos workflows cambian de nombre a «panel assertions» donde decían «panel smoke test», que ya no es lo que son.
- **Verificación.** `cargo run -p xtask -- ci` en verde con **exit 0** y **483 tests en 36 líneas `test result`** (L67: 477 en 36; el árbol tiene uno más por el commit del `/demo`, posterior a esa acta, y cinco más aquí), 0 fallos. `panel_browser` pasa de 5 a **10 tests** (4,25 s en paralelo, 7,05 s con `--test-threads=1`). `fmt --all --check` y `clippy --workspace --all-targets -- -D warnings` limpios, sin `#[allow]` nuevo y sin `unsafe`. `web/` no se toca, así que no hay CSS que regenerar ni `CACHE_NAME` que subir.
- **Lo que no se prueba aquí.** El mecanismo no se ha visto en el Chrome del runner (`google-chrome-stable` 158): lo observado es `chromium-1255` de la caché de Playwright en esta máquina, y la primera ejecución en GitHub será la primera vez que `--dump-dom --virtual-time-budget` corra allí. Tampoco se ha visto rojo por una regresión real del panel, porque `web/` está fuera de la superficie; el rojo observado es el de las mutaciones del arnés descritas arriba. La aguja del test de `/demo` es la paleta y el `<title>` del propio juego: si cambian, el test cambia con ellos, y eso sería una tarea sobre `web/`, no sobre esta. El temporal de esta tarea vive en `/tmp/gpRZWJwF/garO3UTd/mando-L69-probe.M1oYbq` y se deja en su sitio, como pedía el encargo; cada servidor, nodo y Chromium que arranqué se mató por PID exacto.

**L70 (T37: el instalador deja de llamar «sin cortafuegos» a un cortafuegos que no contestó, 2026-12-10):**
`a_rule_the_firewall_refuses_is_reported_and_does_not_fail_the_install` falló una vez
en CI (`48521040586`, commit `923d3f9`) con `left: 0, right: 1` en el recuento de
`ufw allow` y pasó en la otra ejecución del mismo commit (`48521044996`) y en el
workflow de release (`48521098029`).

- **Lo que se descartó, con la evidencia delante.** Las tres ejecuciones usan la
  **misma imagen** de runner (`ubuntu-24.04`, release `20261129.29`), así que no hay
  diferencia de máquina ni de herramientas que explique un veredicto distinto. El
  orden de los tests impreso es idéntico en la ejecución que pasó y en la que falló,
  así que no es una dependencia de orden. Ningún test comparte directorio: cada
  `Scratch` es `mando-installer-<etiqueta>-<pid>-<contador>` sobre un `AtomicU32`
  propio del proceso y las etiquetas son únicas (18 llamadas, 18 etiquetas), así que
  no hay scratch compartido, ni `mktemp` en colisión (`$TMPDIR` es `<scratch>/tmp`),
  ni dos escritores en `ufw.log`. Y en la ejecución que falló, el test hermano
  `the_firewall_rule_is_added_once_and_only_when_a_firewall_is_active` **pasó**: su
  `ufw allow` sí quedó escrito. Aquí, 95 ejecuciones de la suite (40 antes del
  cambio, 30 con `--test-threads` 4 y 64, 25 después) y 400 vueltas del banco de
  pruebas del cortafuegos, todas en verde; 3.000 iteraciones de las dos condiciones
  del bloque, siempre «refused».
- **Qué significa el dedo en la llaga.** `allow_calls == 0` con salida 0 solo lo
  produce un camino: el bloque **no llegó a preguntar** `ufw allow`. Se reprodujo
  inyectando el fallo, herramienta por herramienta: quitar o romper `sh`/`mktemp`
  da 127; quitar `tr` deja el informe vacío; y quitar `grep` —o tener un `ufw` que
  no contesta— da **exactamente** `rc=0`, `allow=0` y
  `resultado: sin cortafuegos activo: el puerto 7355 no necesita permiso`.
- **La causa, y está en `install.sh`.** El bloque metía tres respuestas en dos:
  `ufw status 2>/dev/null | grep -q '^Status: active'` y un `else` que decía «sin
  cortafuegos activo». Un `ufw` que no llega a ejecutarse (o que muere antes de
  imprimir) cae en la **misma** rama que un cortafuegos apagado, así que el
  instalador promete un puerto que nadie miró —la mentira silenciosa que T27 existe
  para cerrar, y el estado que `mando doctor` ya separa como «no se pudo comprobar»—
  y el test se queda con un recuento a cero y sin nada que leer.
- **El arreglo.** El bloque guarda la respuesta **una** vez (`ufw status`,
  `firewall-cmd --state`) y la lee de ahí: activa (regla ya puesta, añadida, o
  rechazada), `Status: inactive`/`not running` (sin cortafuegos activo), y sin
  respuesta → «no se pudo comprobar si ufw tiene un cortafuegos activo: no ha
  contestado; si el móvil no conecta, ejecuta «sudo ufw allow 7355/tcp»». No se
  toca el atajo de `open_firewall` para una máquina sin ninguno de los dos, ni la
  idempotencia. De paso, el bloque pregunta una vez en vez de dos por rama.
- **Tests.** Nuevo `a_firewall_that_does_not_answer_is_not_reported_as_absent`
  (un `ufw` instalado que sale con error y no imprime): rojo **observado** con el
  árbol anterior en una copia de `git archive HEAD`, con la frase
  «a firewall that does not answer is reported as unchecked, not as absent:
  resultado: sin cortafuegos activo: el puerto 7355 no necesita permiso»; verde
  después. El test del rechazo afirma ahora el informe **antes** que el recuento y
  fija el intercambio completo (`status` y `allow 7355/tcp`), así que un fallo dice
  qué rama tomó el bloque en vez de `left: 0, right: 1`. `tools()` exige ficheros
  **ejecutables** (`is_file` aceptaba un fichero sin bit de ejecución y el PATH del
  banco quedaba con un comando que `command -v` no encuentra): una máquina así
  falla nombrando la herramienta. El plan del `--dry-run` cambia solo en el texto
  del bloque (mismos comandos y mismos mensajes, con el tercer estado).
- **Verificación.** `cargo run -p xtask -- ci` en verde con **exit 0**: `fmt --all
  --check` y `clippy --workspace --all-targets -- -D warnings` limpios, y **485
  tests en 36 líneas `test result`**, 0 fallos (L69: 483; los dos nuevos son este
  del tercer estado y el `+1` de `panel_browser` de la línea base local). El fichero
  `installer` pasa de 18 a **19 tests** y se ejecutó **25 veces seguidas** con
  `--test-threads` por defecto: 19/19 en las 25. Sin `#[allow]` nuevo, sin
  `unsafe`, y `web/styles.css` sin mover (`git diff --stat` vacío).
- **Lo que no queda probado, y no se disimula.** El disparador del runner no se ha
  podido reproducir aquí: fue un hijo del bloque que no llegó a ejecutarse, y el
  recuento mide un proceso hijo, así que ningún test de este bloque puede ser
  inmune a una máquina que no puede arrancar procesos. No se ha debilitado la
  aserción para taparlo: el recuento sigue y ahora nombra la rama. La rama de
  `firewalld` no tiene test de comportamiento (tampoco lo tenía antes, y aquí no
  está instalado); su tercer estado se apoya en el mismo código. Los temporales de
  esta tarea viven en `/tmp/gp6WR21o/gaHr8Q4c/` y se dejan en su sitio; no quedan
  procesos arrancados por mí.

**L71 (T38: el casco en la barra de Omarchy, y detrás del clic izquierdo sus mandos, 2026-12-10):** Mando deja de ser una bandeja y un panel web: en la barra de Omarchy hay un casco, y detrás de él los mandos conectados con sus controles. El plugin es un cliente del servidor que ya existe, no una segunda verdad.

- **Qué se entrega, y qué no.** `packaging/omarchy-plugin/mando-panel/` es un plugin de Quickshell (`manifest.json`, id `mando.panel`, `kinds: ["bar-widget"]`, entrada `Panel.qml`) con el mismo patrón que Superwhisper: vive en el repositorio y se enlaza a mano en `~/.config/omarchy/plugins/`. **El instalador no lo enlaza** y no se ha tocado: `install.sh` escribe cuatro rutas y `mando uninstall` borra exactamente esas, así que meter el plugin ahí obliga a tocar `mando uninstall` (fuera del alcance de esta tarea) o deja una ruta que nadie deshace. El README dice «es un paso manual por ahora» con el `ln -sfn` y el `omarchy plugin enable`, y esa es la verdad que hay.
- **El icono, que es la razón de existir del plugin.** `Helmet.qml` lleva los tres `path` de `crates/mando-app/assets/mando-symbolic.svg` dentro de `ShapePath`/`PathSvg` (`QtQuick.Shapes`) y los rellena con `bar.foreground`: el casco toma el color exacto de la barra, cosa que un `StatusNotifierItem` no puede hacer y que la bandeja resuelve con mapas de bits blancos y negros. Se dibuja, no se decodifica, por lo mismo que `TailscaleIcon.qml` y `DropboxIcon.qml` de Omarchy se dibujan: SVG y capas de efectos se portan mal en los veinte píxeles de un hueco de la barra. Se atenúa (`Qt.darker(foreground, 1.55)`, la forma de la propia shell) cuando no hay nada que controlar: sin servidor, o sin mandos. `omarchy agent look plugin packaging/omarchy-plugin/mando-panel` sale 0 y el casco sale en gris claro sobre la franja oscura (27x26 en el hueco), sin un solo `WARN` ni `ERROR` del plugin.
- **Los datos, y por qué un ayudante y no HTTP desde QML.** El panel pregunta por `mando_status.py` (`python3 -I`, un proceso por instantánea) y el ayudante pregunta al servidor: `GET /api/clients` (los mandos), `GET /api/layouts` (el catálogo del selector), `GET /api/settings` (solo `defaultLayout`, para poner «Por defecto» en el selector) y `POST /api/clients/{playerId}/settings` para los tres cambios, un campo por escritura para que un interruptor no pueda borrar un layout. Las tres razones, y la tercera es la que decidió: el puerto no está guardado en ninguna parte que un plugin pueda leer (`--port`, `MANDO_PORT` o el ajuste del widget, y `config.toml` no tiene campo para él), así que algo tiene que resolver esos tres; un `Process` lleva un plazo que QML no puede negociar, y el ayudante acota **1,5 s por lectura y 64 KiB por respuesta**, recorta cada cadena a 60 caracteres y tira los caracteres de control; y se prueba con `python3` a secas contra un servidor de pega, así que cada respuesta que el panel tiene que sobrevivir es un caso de test y no un relato. Lo que cuesta es un arranque de `python3` por instantánea, y solo con el panel abierto.
- **Cuándo pregunta, y la promesa que no se ve.** Una lectura al cargar el widget —para que el atenuado del casco sea verdad antes de haber abierto nada—, y **después nada** hasta que se abre: ni un `Timer` ni un proceso con el panel cerrado (el timer de 3 s vive en `Panel.qml` con `running: root.opened`). Al abrir, una; tras cada cambio, otra; mientras sigue abierto, una cada tres segundos. Un mando que llega aparece en la siguiente instantánea, tres segundos como mucho, con sus filas; uno que se va se lleva su bloque, y si tenía su página de layouts abierta **la página se cierra con él** en vez de quedarse sobre un mando que ya no está.
- **Un cambio no salta atrás.** El interruptor se dibuja en el momento en que se pide y se sostiene hasta que llega una respuesta que **empezó después** de la escritura (`_settledAfter` con instantáneas numeradas, como hace la bandeja al repintar desde la respuesta): una instantánea ya en camino con el valor viejo no puede devolver la palanca. Si el servidor rechaza el cambio no se queda nada: la siguiente respuesta dice la verdad (y el `400` de un layout que ya no está, o el `404` de un mando que se fue, se distinguen en la frase durante cuatro segundos).
- **Las formas de faltar, todas con frase.** Sin servidor o sin respuesta en el puerto: «No se pudo contactar con Mando en el puerto N.» más una fila `Reintentar`. Servidor sin mandos: «Ningún mando conectado.» más las dos filas del navegador. Servidor más antiguo que el plugin (un `404` en `/api/clients`): «Este Mando es más antiguo que este panel…». Respuesta que no es el contrato: «Mando contestó algo que este panel no pudo leer.» Y un `python3` que no llegó a ejecutarse: «El ayudante del panel no llegó a ejecutarse.». Nunca una caja vacía, nunca un cuadro de diálogo, nunca una caída.
- **Idiomas, y una palabra sobre el registro de Omarchy.** Los textos del panel están en `i18n/en.json` y `i18n/es.json` y siguen **el idioma de Omarchy**, no el del servidor; el servidor sigue contestando en el idioma de su `config.toml` y el panel deja sus palabras en el registro de la shell (en inglés) en vez de mezclar dos idiomas en la misma frase. Dato del registro de Omarchy instalado aquí: **no hay `es`**, solo `es-MX`; `Commons.Translations` cae de `es-MX` a su idioma base `es`, así que se envía `es.json` y un `es-MX` lo lee. Los nombres de los mandos son datos del servidor y se dibujan como texto: los quince `Text` de `Panel.qml` llevan `textFormat: Text.PlainText`, y un test los cuenta, así que un `<img src=…>` guardado como nombre de dispositivo es un nombre raro y no una petición.
- **Cómo se prueba, sin compositor.** `tests/status_contract.py` (solo Python) arranca un servidor de pega y fija el contrato del ayudante: la instantánea, un interruptor que va y vuelve, un mando que ya no está (`gone`), un layout que el catálogo no sirve (`refused`), ningún servidor (`unreachable`), un servidor sin las rutas (`no-route`), una respuesta que no es JSON y un `clients` que no es una lista (`bad-answer`), un nombre con `<img …>` y caracteres de control (acotado y literal), el puerto por `MANDO_PORT`, y las dos copias del plugin contra sus originales: los ocho tonos de `web/styles-input.css` y los tres `path` de `mando-symbolic.svg`. `tests/qml_logic.py` levanta cuatro servidores de pega (uno con mando, ninguno, uno viejo, uno ilegible) y un puerto cerrado, monta el `Panel.qml` real con la `KeyboardPanel` sustituida por un `Item` y ejecuta `tests/qml/shell.qml` en un `quickshell` offscreen: **50 comprobaciones** (los mandos y sus filas, el color del casco, el interruptor que llega al servidor y vuelve, la instantánea vieja que no lo devuelve, la página de layouts y la escritura del layout, el mando que se va cerrando su página, las cuatro formas de faltar, el mando que llega con el panel abierto, y que con el panel cerrado no se pregunta nada) y, del lado del servidor de pega, **3 escrituras** exactas (`soundEnabled false`, `soundEnabled true`, `layout arcade-buttons`): el panel dibuja la respuesta y el servidor dice qué llegó. Ninguna de las dos se salta nada: sin `quickshell` o sin `/usr/share/omarchy/shell` fallan. `python3 -m py_compile` limpio en el ayudante, el servidor de pega y los dos tests; `omarchy plugin validate packaging/omarchy-plugin/mando-panel` sale 0.
- **Verificación.** `cargo run -p xtask -- ci` en verde con **exit 0**: `cargo fmt --all --check` y `cargo clippy --workspace --all-targets -- -D warnings` limpios antes de los tests, y **487 tests en 36 líneas `test result`**, 0 fallos. El cambio no toca Rust: la suma sale de la base de este árbol.
- **Lo que no queda probado, y no se disimula.** No se ha pulsado el casco en una barra viva con un teléfono de verdad al lado: lo que hay es el banco sin cabeza (50 comprobaciones) y dos renders del panel en un `FloatingWindow` offscreen —la página principal con un mando y la página de layouts— más el render del casco con `omarchy agent look plugin`. El instalador no lo enlaza y no está en ningún artefacto de release. `web/styles.css` no se ha regenerado: este cambio no lo toca y está fuera de las superficies de esta tarea, pero Tailwind escanea el árbol entero y un texto nuevo puede añadir una utilidad; conviene mirar `git diff --stat web/styles.css` al regenerarlo. Los temporales de esta tarea viven en `/tmp/mando-L71-scratch/` (con los `__pycache__` que se generaron dentro del árbol movidos ahí) y se dejan en su sitio; no queda ningún proceso arrancado: los `quickshell` del banco se matan por PID desde el propio test y los servidores de pega se cierran en su `finally`.

**L72 (T39: el casco de la bandeja, dibujado desde su fichero, y el menú del clic derecho con `Salir`, 2026-12-10):** La barra de Omarchy ya no lleva un dibujo parecido al casco: lleva el casco. Y el clic derecho recupera lo que el `StatusNotifierItem` sabía hacer, incluido parar el servidor desde fuera de un terminal.

- **El casco, ahora sí el de la bandeja.** `packaging/omarchy-plugin/mando-panel/mando-symbolic.svg` es una copia literal de `crates/mando-app/assets/mando-symbolic.svg` —el fichero que `tray.rs` embebe y publica en el tema de iconos, y el que `scripts/generate-tray-icons.sh` escribe junto a los mapas de bits, rasterizando **el mismo dibujo de `web/logo.svg`** en el mismo lienzo cuadrado—, y `Helmet.qml` lo dibuja con un `Image` (`PreserveAspectFit`, decodificado a píxeles físicos), no con una segunda copia de sus tres `path`. Adiós al `QtQuick.Shapes`: con él se pintaban otras tres curvas y el resultado no era el casco que el usuario recordaba. Lo que no se pierde es el color: la tinta del fichero es **negra**, así que con un `foreground` oscuro se dibuja tal cual y con uno claro se pinta el color a través de la forma —un `Rectangle` del color con la imagen como máscara, el truco que usa el `Tray.qml` de Omarchy para un icono simbólico—, porque `MultiEffect` con `colorization` conserva la luminosidad del origen y un relleno oscuro seguiría oscuro. Y un fallo que solo se vio renderizando: `color.lightness` **no existe** en QML (es `hslLightness`), así que la comparación era `undefined > 0.5` y el casco salía negro sobre la franja oscura; `omarchy agent look plugin` lo enseñó y ahora sale gris claro, como antes, sin un `WARN` ni un `ERROR` del plugin.
- **Los pines del dibujo, y qué los pone rojos.** `tests/status_contract.py` ya no compara los `path` de un QML con el SVG: ahora fija la copia **byte a byte** contra el original (`sha256` igual), sus tres `path` contra los de `web/logo.svg` —que es lo que se rasteriza en los mapas—, y su `viewBox` contra el lienzo cuadrado que el generador deriva de la caja de ese fichero (la misma cuenta, `round(max(w,h)*1.12)` y el centrado, hecha en el test), además de exigir `Image {` y la ausencia de `PathSvg`/`path:` en `Helmet.qml`. Rojo **observado** de las dos maneras: un byte añadido a la copia rompe la igualdad («the plugin's mando-symbolic.svg is not the file the tray publishes»), y el `Helmet.qml` anterior puesto en su sitio rompe la segunda («no longer draws the artwork as an image»).
- **El menú del clic derecho.** `PopupCard` de `qs.Ui` (la tarjeta con la que la shell abre sus popups, con `triggerMode: "click"` y su `HyprlandFocusGrab` para el clic fuera) con las filas `PopupMenuRow`, las mismas del menú del dock: la primera dice **qué Mando es** (`Mando <versión>`, leída de `GET /health`) y **si contesta** («Servidor en marcha», o la misma frase que el panel para un servidor ausente, para uno viejo, para una respuesta ilegible), y debajo `Salir`, `Abrir el panel web` y `Abrir la demo`. Son las cuatro filas que tenía la bandeja. `Salir` se dibuja atenuado y con `enabled: false` cuando no hay nada que parar. Panel y menú son excluyentes: abrir uno cierra el otro (`onMenuOpenChanged`/`onOpenedChanged`).
- **Por qué los mandos no están en el menú.** Una fila nativa no puede pintar el color de un mando ni llevar el catálogo de layouts sin un submenú, y el panel ya dibuja las dos cosas mejor: número en su color, nombre, sonido, vibración, selector con su página y recorrido de teclado, con un sondeo detrás. Duplicarlo sería un segundo sitio que mantener en paso con el servidor, así que el menú se queda con lo que solo él puede hacer. Está dicho en el README, en `ARCHITECTURE.md` y en la cabecera de `Panel.qml`.
- **Una trampa de binding, arreglada antes de que muerda.** `PopupCard.open` es un binding a `menuOpen`, y el `close()` de la tarjeta asigna `open = false` cuando no tiene `owner`; eso habría roto el binding y el menú no se habría vuelto a abrir en toda la sesión. La tarjeta recibe un `owner` cuyo `close()` llama a `Panel.closeMenu()`, y el arnés prueba el caso: cerrar por fuera y volver a abrir con el siguiente clic derecho.
- **`Salir` para el servidor, y cómo.** El servidor gana **una** ruta, `POST /api/shutdown`, que contesta `200 {"status":"ok","stopping":true}` y resuelve el mismo futuro que `SIGTERM` dentro de `with_graceful_shutdown`: el apagado ordenado que retira `mando.local`, no un `kill`. La valla es `stop_refusal`, y cada regla cierra una entrada distinta: el par tiene que ser **loopback** (canonicalizado, así que un socket dual-stack con `::ffff:127.0.0.1` cuenta), el método tiene que ser `POST` (una navegación es un `GET` y se lleva un `405`), el cuerpo tiene que declarar `application/json` (un formulario es la petición que un navegador manda cross-origin sin preguntar, y aquí no hay preflight que valga), y no puede traer `Origin` (que un navegador manda en toda petición cross-origin). Un móvil en el Wi-Fi recibe `403`, un marcador `405` y un formulario `415`, todos con frase del servidor (`Message::ShutdownNotLocal`, «Solo un cliente de este equipo puede parar Mando»). **Lo que no puede hacer, y se dice:** cualquier proceso o cualquier otro usuario local de la misma máquina puede abrir un socket de loopback y parar Mando; no hay token que guardar ni sitio seguro donde guardarlo, así que esto es comodidad para clientes locales, no una frontera de seguridad.
- **Dos detalles de axum que costaron una vuelta.** `ConnectInfo` se inserta en las extensiones como *sí mismo*, y en axum 0.8 no implementa `OptionalFromRequestParts`, así que la ruta pide `Option<Extension<ConnectInfo<SocketAddr>>>`: con un router montado sin `into_make_service_with_connect_info` la respuesta es una frase (`403`), no un `500`. Y `serve_with_discovery_until` pasa a ser público más un `serve_listener_until` nuevo que acepta un `TcpListener` ya atado: sin eso, una prueba no puede saber el puerto antes de servir y acabaría re-montando el apagado ordenado a mano en vez de ejercitar el de verdad.
- **El ayudante.** `mando_status.py` gana el modo `shutdown` (`POST` con `{}` y `Content-Type: application/json`) y devuelve razones distintas para cada respuesta —`not-local` (403), `no-route` (404, servidor más viejo), `refused` (una respuesta que no dice `stopping`), `unreachable`/`timeout`—, y la instantánea gana `version` leyendo `/health` primero. `Model.js` añade `parseShutdown` (exige `ok` **y** `stopping`) y `stopFlashFor`. `Service.qml` añade `stopping`/`stopped`: el menú dice «Parando Mando…» mientras la petición está fuera y «Mando se ha detenido.» después, y la siguiente respuesta de un servidor vivo borra la marca —no es pegajosa—. Después de una parada aceptada **no se lee nada**: un servidor que se está yendo no tiene respuesta que dibujar.
- **Cómo se prueba, y qué se puso rojo.** `crates/mando-server/tests/shutdown.rs` (5 tests) ata su propio listener, sirve con el `Publisher` de pega de las pruebas de descubrimiento y habla HTTP a mano por un socket: un `POST` de loopback contesta JSON y **el futuro de servir vuelve solo** (con espera acotada, para que una ruta que contesta sin parar sea un test rojo y no una suite colgada), un `GET` es `405` y el servidor sigue contestando `/health`, un `POST` desde la dirección de LAN es `403` y el servidor sigue vivo, un formulario es `415`, y una prueba pura fija las tres reglas de `stop_refusal` (loopback en sus dos familias y en su forma mapeada, `Origin`, los tres tipos simples, sin tipo, y un par ausente que se rechaza). Rojos **observados** uno a uno: sin la regla de loopback, 200 en vez de 403; sin la de contenido, 200 en vez de 415; con la ruta registrada también como `get`, el `GET` llega al handler; y sin la rama del `Shutdown` en el `select`, el test del `POST` local se queda sin parada. Del lado del plugin, el contrato suma las cinco respuestas de una parada (rojo observado al mapear el 403 a `refused`) y el arnés QML sube de **50 a 71 comprobaciones** con el menú (cuatro filas, la frase del servidor ausente, `Salir` no ofrecido sin nada que parar, el cierre por fuera y la reapertura, el panel que ocupa su sitio, la parada que llega al stub de pega como **un** `POST /api/shutdown` con cuerpo JSON, y la marca que se borra cuando el servidor vuelve): con `activateMenuRow("quit")` vaciado, **4 FAILED** observados. El servidor de pega gana `/health`, `/api/shutdown` y los contadores `shutdowns`/`shutdown_types`.
- **Verificación.** `cargo run -p xtask -- ci` en verde con **exit 0**: `fmt --all --check` y `clippy --workspace --all-targets -- -D warnings` limpios y **493 tests en 37 líneas `test result`**, 0 fallos (L71: 487 en 36; los cinco nuevos son `shutdown.rs` y la línea es su target). `python3 -m py_compile` limpio; `python3 tests/status_contract.py` OK (`mark_paths: 3`, 17 `Text` con `PlainText` en `Panel.qml`); `python3 tests/qml_logic.py` OK con `{"qml_checks": 71, "failed": 0, "writes": 3, "shutdowns": 1}`; `omarchy plugin validate .` sale 0; `omarchy agent look plugin .` deja el casco claro sobre la franja oscura sin un `WARN`. El binario musl sigue estático: `cargo build --release --target x86_64-unknown-linux-musl -p mando-app` y `file` dice `static-pie linked` (`ldd`: «statically linked»). Nota de esta máquina: `rustup` no está en el `PATH`, así que hay que invocar el `cargo` de `~/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/` **con** `RUSTC=` apuntando al `rustc` de ese mismo toolchain; con el `rustc` del sistema en el `PATH` el enlazado musl falla con `can't find crate for 'core'`.
- **De punta a punta, contra el binario de verdad.** En una sesión de pega (`env -i`, `HOME`/`XDG_*` dentro de `/tmp/mando-L72-scratch/session`) arranqué `./target/debug/mando serve --no-tray --port 7399` (PID exacto anotado), y contra él: `GET /api/shutdown` → **405**; `POST` con `application/x-www-form-urlencoded` → **415**; `POST` con `Content-Type: application/json` desde `192.168.1.123` (`curl --interface`) → **403** con «Solo un cliente de este equipo puede parar Mando»; `/health` seguía contestando después de los tres rechazos. Después, `python3 -I mando_status.py shutdown --port 7399` → `{"ok": true, "port": 7399, "stopping": true}`, y el proceso **ya no estaba**; el registro dice `WARN parada rechazada refusal=NotJson peer=Some(127.0.0.1:...)`, `WARN ... refusal=NotLocal peer=Some(192.168.1.123:...)` e `INFO parada pedida desde fuera del proceso`. Lo que **no** queda probado en vivo es el retiro de `mando.local`: en esta sesión ya corre un Mando (PID 443827, del usuario, con su `HOME` de verdad) que tiene el nombre publicado, así que Avahi rechazó la publicación de la instancia de pega con `CollisionError` y no había nada que retirar. `web/styles.css` no se movió: la hoja generada a un fichero temporal con el CLI fijado (`4.3.5`) es idéntica a la cometida, y no se ha regenerado en el árbol porque queda fuera de las superficies de esta tarea.
- **Lo que no queda probado, y no se disimula.** El clic derecho **no se ha pulsado en una barra viva**: las filas, sus frases y lo que piden están cubiertos por el arnés (con la `PopupCard` sustituida por un `Item`, porque una `PopupWindow` con `HyprlandFocusGrab` no existe sin compositor), y la tarjeta real se cargó sin errores en `omarchy agent look plugin`, pero su anclaje, su tamaño real, el cierre al clicar fuera y su convivencia con el panel no los ha visto una persona. Tampoco se ha probado con un teléfono de verdad, ni pasa por el instalador: `install.sh` sigue sin enlazar el plugin. Los temporales de esta tarea viven en `/tmp/mando-L72-scratch/` (copias de seguridad de los ficheros que se rompieron a propósito para ver el rojo, `ci.log`, `musl.log`, la hoja generada, la sesión de pega y los `__pycache__` movidos fuera del árbol) y se dejan en su sitio; no queda ningún proceso arrancado por mí: el servidor de pega terminó con la parada y el `Mando` que sigue en `ps` es el del usuario, que ya estaba antes y no he tocado.

**L73 (T40: el árbol de compilación deja de crecer, y el test del panel deja de perder la carrera, 2026-12-10):** Dos problemas estructurales, dos causas que no eran las que parecían: los ejecutables de 116 MB los escribe cargo en un directorio por unidad que nunca se poda, y el test del panel perdía contra el reloj virtual de Chrome, no contra la máquina.

- **Quién escribía los `warnings-<hash>` de 116 MB, y por qué.** No era `crates/mando-server/build.rs`, que solo afirma una cosa sobre `web/node_modules`. Los escribe **cargo**: con el layout actual del build-dir, `target/debug/build/<crate>/<hash>/out/<target>` *es* el binario enlazado de esa unidad — en este árbol no existe `target/debug/deps` — y el nombre coincide con el `OUT_DIR` de un build script porque es el mismo sitio, no porque un build script compile nada. El tamaño es el perfil: no había `[profile]` en `Cargo.toml`, así que `dev` usaba el defecto `debug = 2` y cada binario de test arrastraba el DWARF del grafo entero. Y 109 directorios para `mando-server` son 19 unidades por ~6 identidades de artefacto distintas: cargo no retira los directorios de hashes viejos, así que cada identidad nueva es una copia completa de todos los binarios. Medido en el árbol de partida (9,6 GB, `target/debug/build` 9,1 GB): 78 ficheros de más de 20 MB sumaban **7,0 GB**, el mayor era `mando-server/fce5d64e86e855fd/out/warnings-fce5d64e86e855fd` con **116 MB**, y el binario `mando`, 135 MB.
- **Las eras, contadas.** En el árbol de partida había dos fingerprints de compilador, 506 y 493 ficheros de fingerprint, 3,71 GiB y 5,33 GiB. Comprobado con una caja de dos ficheros (`/tmp/mando-work/tc-probe/probe2`): el mismo crate compilado con `/usr/bin/rustc` y con `~/.cargo/bin/rustc` deja **dos** directorios de unidad (`8291…` y `1180…`), porque los dos declaran `1.100.1 (20ddd0171)` pero el de Arch añade `(Arch Linux rust 1:1.100.1-1)` a `rustc -vV` y cargo mete ese texto en el fingerprint: usar los dos toolchains duplica el grafo entero. Y `cargo clippy` cae también en `1180…` (medido: `cargo clippy` con el cargo de Arch sobre esa caja deja una unidad nueva con `1180…`, la misma que el `rustc` de rustup), así que en este repositorio las eras eran **compilación** (`8291…`) y **clippy** (`1180…`) — y una compilación con el `rustc` de rustup se funde en la era de clippy, que es la trampa: cambiar de toolchain no se nota en el número de fingerprints y sí en el tamaño.
- **El arreglo, y los tres números.** `Cargo.toml` fija `[profile.dev] debug = "line-tables-only"` (una traza de test sigue nombrando fichero y línea del código del árbol) y `[profile.dev.package."*"] debug = false` (las dependencias no arrastran DWARF). `cargo clean` y `cargo build --workspace --all-targets`: **1,1 GB** en 49 s (con el perfil anterior, el mismo árbol limpio eran 3,2 GB); `touch crates/mando-server/src/lib.rs` y otra compilación: **1,1 GB** en 17 s y los mismos **274** directorios de unidad, o sea que tocar un fuente no abre era ninguna; `cargo run -p xtask -- ci`: **1,4 GB** (274 directorios de 1,09 GiB de la era de compilación más 292 de 0,29 GiB de la de clippy). Ficheros de más de 20 MB: **21** (eran 78), el mayor 36 MB; el binario `mando`, 38 MB (era 137 MB). Lo que no se hace es borrar más rápido: no hay ningún paso de limpieza y `cargo clean` sigue siendo lo único que retira una era vieja.
- **Los dos toolchains, y qué se puede hacer sin romper a nadie.** Aquí el `PATH` resuelve `/usr/bin/rustc` y el trabajo de hoy salió con ese; el de rustup existe en `~/.cargo/bin` y su era está en el árbol de partida. Nada del repositorio puede fijar el toolchain —un `build.rustc` con ruta absoluta no existe en todas las máquinas, y un `rust-toolchain.toml` obliga a instalar uno—, así que la decisión es del `PATH` y queda escrita en `AGENTS.md`: uno solo, `rustup default stable` (el que la release musl ya necesita) o el de la distribución, pero no los dos, y `cargo clean` al cambiarlo. Medido, no supuesto: la misma caja compilada con cada uno deja dos copias.
- **La intermitencia del panel, y su causa de verdad.** Los 5 dumps que fallaron no son una máquina lenta: `chrome --headless --dump-dom --virtual-time-budget=N` imprime el DOM cuando se agota el reloj **virtual**, y Chrome solo lo mantiene parado mientras hay una carga de recurso pendiente. El handshake de `/ws/admin` y su primera trama no son cargas, y el panel abre el canal el último, después de tres `fetch` secuenciales, así que la instantánea siempre corre contra el reloj y quien decide es el runner. El dump del run `48566610366` lo enseña sin ambigüedad: `<div id="clients-list" style="--cols: 2; --rows: 1;"></div>` con el estado vacío visible — `shapeGrid()` ya había corrido, y ninguna tarjeta existía. Repetir el dump no arregla nada: son cinco tiradas de moneda, y en el runner se perdieron las cinco, dos veces.
- **El gate, y por qué un proxy.** `crates/mando-app/tests/panel_browser/gate.rs` es un proxy inverso delante del servidor que usan solo esas dos afirmaciones. Reenvía cada conexión byte a byte salvo `/admin`, que vuelve con un `<script>` antes de `</body>`: ese script abre una petición que el proxy retiene (**una carga pendiente es exactamente lo que congela el reloj virtual**), y el proxy la contesta en cuanto la primera trama de `/ws/admin` ha cruzado el túnel — el `101` y lo que venga detrás, buscando el fin de la cabecera *dentro* de lo leído, porque cabecera y trama llegan en el mismo segmento. Chrome tiene la trama pero, con el reloj parado, no ha ejecutado las tareas que la entregan: al reanudarse corren primero, las tarjetas se construyen y el dump se toma ya con el canal dentro. Un dump por afirmación, no cinco.
- **Dos cosas que se midieron en el camino, y que el fichero cuenta.** Con el reloj parado Chrome **sí** entrega tareas de `fetch` (el arranque del panel avanza, `/api/settings` → `/api/layouts` → `/api/status`) pero **no** procesa la respuesta del handshake del WebSocket ni la entrega de un `MutationObserver`, así que el primer diseño —una condición en la página que avisara «mi DOM ya está»— no podía dispararse nunca: el disparador tiene que ser el proxy viendo la primera trama. Y el proxy tiene que forzar `connection: close` en todo lo que no sea un upgrade, porque Chrome reutiliza conexiones y se llevaba sus propias peticiones al túnel, donde ya no se distinguen de las del gate (con el bucle de sondeo alimentando al panel con `204`, el panel no arrancaba).
- **Cómo se prueba, y qué se puso rojo.** Rojos observados: pidiendo `--rows: 9` (que el panel nunca escribe) el test **falla en 1,15 s** con su mensaje y el DOM recortado, no se cuelga; y antes de arreglar la búsqueda del fin de cabecera, el gate agotaba su plazo. Verde: `cargo test -p mando-app --test panel_browser` con los **10** tests, y las dos afirmaciones con gate **6 de 6** veces con **12** bucles de CPU ocupando los 8 núcleos (2,8 s el par, sin agotar el plazo), contra 5 dumps y suerte antes. El plazo del gate es de 10 s: si el canal no contesta, el dump se toma igual y el test falla con su DOM.
- **Verificación.** `cargo run -p xtask -- ci` con **exit 0**: `fmt --all --check` y `clippy --workspace --all-targets -- -D warnings` limpios, **493 tests en 37 líneas `test result`**, 0 fallos (el mismo total que L72; el cambio no toca ningún crate, solo `Cargo.toml`, `AGENTS.md`, el test del panel y su módulo nuevo). `web/styles.css` no se mueve: regenerado en una copia del árbol (`/tmp/mando-work/css-check2`, CLI fijado 4.3.5) sale byte a byte igual al cometido (`sha256 46d9248d…`), así que no hay nada que regenerar en el árbol.
- **El otro rojo del gate, y por qué se arregla aquí.** Dos de las tres pasadas de `ci` se pusieron rojas en `second_instance::a_port_taken_by_another_program_keeps_the_error_it_always_printed` con `AddrInUse` al atar el puerto que `free_port()` acababa de soltar: **5 fallos en 20 pasadas** de ese solo fichero. No es un fallo de este cambio —`second_instance.rs` no se había tocado—, pero está dentro de las superficies permitidas y hace imposible que el gate pase: es la misma clase de defecto que esta tarea arregla, un test que decide la máquina. El arreglo son dos líneas que además quitan trabajo: el test ata **una vez** en el puerto que el kernel elige, lee el puerto de ese mismo listener y se lo pasa al servidor de pega, en vez de pedir un puerto libre y volver a atarlo después. Sigue afirmando lo mismo (otro programa tiene el puerto, el binario imprime su error y sale distinto de cero): **0 fallos en 25 pasadas** después, y el gate en verde. Va señalado aquí como cambio fuera del encargo del panel para que se pueda aceptar o revertir con conocimiento.
- **Lo que no queda probado, y no se disimula.** El runner de GitHub no se ha ejecutado: el arreglo del panel está medido aquí, sin cargar, con carga y con el rojo forzado, pero el run que falló solo se puede cerrar empujando. El gate depende de que Chrome ejecute las tareas encoladas antes de agotar el reloj al reanudarse (es el mecanismo que hay detrás de 6 de 6 con carga, y está dicho en la cabecera del fichero). Los temporales de esta tarea viven en `/tmp/mando-work/` (`exp-1`, `spike`, `tc-probe`, `css-check`, `css-check2`, `ci-fixed*.log`, `last-dom.html`) y se dejan en su sitio; el servidor de pega que arranqué en el puerto 7411 se paró por su PID exacto (44641), los bucles de carga también, y el `mando serve --no-tray` que sigue en `ps` (PID 16225) ya estaba antes y no se ha tocado.

**L74 (T41: el panel de la barra lo instala el instalador, y la barra ya no puede llevar dos iconos, 2026-12-10):** El panel de Omarchy existía y una instalación nueva no lo tenía: el enlace a mano, el `omarchy plugin enable` a mano y el `--no-tray` a mano — tres pasos que, a medias, dejan una barra con dos cascos, cada uno respondiendo a un botón. Ahora lo pone y lo quita el mismo programa que pone y quita lo demás, y el estado de dos iconos deja de ser alcanzable para quien instala de la forma normal.

- **Dónde vive la decisión de un solo icono, y por qué.** En `install.sh`, y se escribe en el `Exec` del autostart: `Exec="…/mando" serve --no-tray` cuando la shell aceptó el plugin, `serve` a secas cuando no. Es el único actor que sabe las dos cosas que la deciden —si Omarchy está (su directorio de plugins **y** su comando) y si `omarchy plugin enable mando.panel` fue aceptado—. Las otras dos opciones se descartaron con un motivo concreto: un servidor que mirase al arrancar si `~/.config/omarchy/plugins/mando-panel` existe apagaría la bandeja en la máquina donde la shell **rechazó** el plugin (o donde el enlace quedó de una instalación anterior con Omarchy desinstalado), y esa máquina se quedaría sin ningún icono, que es peor que dos; y un ajuste en el panel no puede decidirlo porque el panel es un cliente de un servidor que ya eligió si dibuja su icono cuando el panel carga. Lo que se gana además es que el resultado es un fichero que el usuario puede leer y editar, sin una clave nueva en `config.toml` y sin estado invisible, y `--no-tray` sigue siendo la anulación explícita que era.
- **Qué hace el instalador, y qué se niega a hacer sin Omarchy.** Nuevo paso 10, después del banco de pruebas (un `doctor --probe-pad` fallido no deja enlaces) y antes del autostart (que lee su resultado): `ln -sfn` del plugin en `~/.config/omarchy/plugins/mando-panel`, `omarchy-shell shell rescanPlugins` si `omarchy-shell` está (su fallo solo es un aviso) y `omarchy plugin enable mando.panel --before omarchy.clock`. Sin Omarchy —falta el directorio o falta el comando—, **una línea y nada de esto**: el servidor y su bandeja funcionan igual. Un `omarchy plugin enable` rechazado **no falla la instalación**: aviso en español, el enlace se queda, `PANEL_STATE` pasa a `refused` y la entrada de autostart se escribe **sin** `--no-tray`, porque un panel que la shell no cargó no puede ser el único icono; el resumen dice las dos cosas y el comando que lo activa. El plugin se enlaza, no se copia: es lo que lo mantiene en paso con el árbol. El payload viaja junto al script (`packaging/omarchy-plugin/mando-panel`, o `MANDO_PANEL_SOURCE`): el instalador de un solo fichero **no lo lleva**, y en ese caso lo dice y no instala medio panel. Una instalación escalonada escribe el enlace bajo el prefijo (`DIR/etc/omarchy/plugins/mando-panel`) y nunca en el home de quien la ejecuta.
- **Qué borra `mando uninstall`, y qué no.** El enlace, y antes le pide a la shell que deje de dibujarlo: `omarchy plugin disable mando.panel`, que es la forma honesta (la lista de plugins está en una configuración de Omarchy que este repositorio no posee). Se pregunta solo por `PATH` —no por `/usr/bin`— y solo cuando el enlace existe, así que una máquina sin la shell no ejecuta nada; si la shell está y rechaza, se dice («Omarchy no ha aceptado quitar el plugin») y **el comando termina igual**, porque lo que este comando posee es el fichero. `Paths` pasa a tener cinco rutas (el enlace es la quinta, en `paths()` y en `targets()`), el plan de `--dry-run` lo nombra con su comando, y una segunda pasada dice «no estaba». Nada más se toca: el plugin vecino, `~/.config/mando` y los layouts siguen donde estaban.
- **Cómo se prueba, y qué se puso rojo.** Rojos observados **antes** de implementar (`cargo test -p mando-app --test installer -- omarchy panel a_rejected_enable` → 4 `FAILED`, y `--test uninstall -- panel` → 1 `FAILED`): `the_panel_is_linked_and_enabled_when_omarchy_is_there` (sin paso de panel no hay enlace ni `--no-tray`), `a_machine_without_omarchy_gets_no_panel_and_keeps_its_tray` (no aparecía la frase «no hay Omarchy en este equipo»), `a_rejected_enable_does_not_fail_the_installation_and_keeps_the_tray`, `the_dry_run_of_a_machine_with_omarchy_plans_one_icon` y `the_panel_link_goes_and_the_shell_is_told_to_stop_drawing_it` (el plan no nombraba el enlace). Cada test lleva escrito en su comentario qué lo pone rojo: enlazar sin activar (el plugin está en disco y la shell no lo carga), dejar la bandeja encendida con el panel puesto (dos iconos, el defecto que esta tarea cierra), escribir `--no-tray` cuando la shell rechazó el plugin (cero iconos), decidir por el comando y no por el directorio (plugin en una shell que no está), propagar el fallo de `omarchy plugin enable` (falla una instalación que ya instaló el mando), borrar el directorio en vez del enlace (se lleva el checkout) y no desactivar antes de borrar (la barra carga una ruta que ya no existe). La lógica de rutas tiene además su unitario: `the_paths_are_the_five_the_installer_writes` y `the_panel_link_is_under_the_prefix_of_a_staged_install`.
- **A mano, de punta a punta, con el binario de verdad.** En un home de pega (`/tmp/mando-work/L74-demo`, `env -i` con `HOME`/`XDG_CONFIG_HOME`/`TMPDIR` dentro) y un `omarchy`/`omarchy-shell` falsos que solo apuntan lo que se les pide: `--dry-run` en modo sistema imprime el enlace, la activación y «arranca con `--no-tray`», no ejecuta nada y no escribe nada; instalación escalonada real → enlace `mando-panel -> …/packaging/omarchy-plugin/mando-panel`, `omarchy-shell shell rescanPlugins` y `omarchy plugin enable mando.panel --before omarchy.clock` en el registro, y `Exec="…/bin/mando" serve --no-tray` en la entrada; `./target/debug/mando uninstall --prefix …` pide `omarchy plugin disable mando.panel`, borra las cinco rutas y lo dice; la segunda pasada sale 0 con «no estaba» y sin volver a preguntar a la shell. Nada de `~/.config/omarchy` de esta máquina se ha tocado: los tests y estas pruebas usan un `XDG_CONFIG_HOME` de pega y un `omarchy` falso delante en el `PATH`, y `disable_panel` solo busca la shell en el `PATH` (esta máquina la tiene en `/usr/sbin`, que **no** es uno de los directorios que mira `find_wrapper` por su cuenta) precisamente para que un test con `PATH` propio no pueda alcanzarla.
- **Verificación.** `cargo run -p xtask -- ci` con **exit 0**: `fmt --all --check` y `clippy --workspace --all-targets -- -D warnings` limpios, **501 tests en 37 líneas `test result`**, 0 fallos (L73: 493 en 37; los ocho nuevos son cuatro de `installer.rs`, tres de `uninstall.rs` y uno unitario de `src/uninstall.rs`). Suites del plugin: `python3 -m py_compile mando_status.py tools/stub_server.py tests/*.py` limpio, `python3 tests/status_contract.py` → `{"contract": true, "palette": 8, "mark_paths": 3, "plain_texts": 17}`, `python3 tests/qml_logic.py` → `{"qml_checks": 69, "failed": 0, "writes": 3, "shutdowns": 1}` (69 es el valor del árbol actual; el panel no se ha tocado en esta tarea) y `omarchy plugin validate .` sale 0. `web/styles.css` no se mueve: regenerado con el CLI fijado (`4.3.5`, el de `.css-engine/`) a un fichero temporal sale `sha256 46d9248d…`, idéntico al cometido, así que no hay nada que regenerar en el árbol (y `web/` queda fuera de las superficies de esta tarea).
- **Lo que no queda probado, y no se disimula.** Una barra de Omarchy de verdad recogiendo el plugin después del rescan **no se ha visto**: eso pide una segunda máquina (o tocar el `~/.config/omarchy` de esta, que está prohibido), y lo que hay es el `omarchy plugin validate` limpio y el banco sin cabeza de L71/L72. El **instalador de un solo fichero** sigue sin llevar el plugin: `.github/workflows/release-rust.yml`, `scripts/bake-installer.sh` y `scripts/build-appimage.sh` están fuera de las superficies de esta tarea, así que un `mando-installer.sh` descargado dice una línea y no instala el panel; adjuntarlo al release (un `mando-panel.tar.gz` en `SHA256SUMS` y en la attestation) es el paso que falta. Por el mismo motivo no se ha tocado `README.md` (dice «las cuatro rutas» en la sección de desinstalación) ni `docs/adr/0004` (idem): las dos quedan desactualizadas a propósito y se dejan dichas. Una instalación **de sistema** de punta a punta no se puede probar aquí: el banco ejecuta el binario instalado (`/usr/local/bin/mando doctor --probe-pad`), que en un test no existe; lo que hay es el plan de `--dry-run` en modo sistema (destino del enlace, activación y `--no-tray`) más la instalación escalonada real, que comparte todo el código salvo la raíz. Y arrancar el servidor a mano (`mando serve` en un terminal) con el panel instalado sigue enseñando dos iconos: es la frontera declarada de esta decisión, con `--no-tray` como anulación explícita. Los temporales de esta tarea viven en `/tmp/mando-work/` (`L74-demo/` con el home, el prefijo, el registro de la shell y el binario de pega; `ci-L74.log`; `styles-L74.css`; `pycache-L74/` y `__pycache__/` con los `.pyc` que `py_compile` dejó dentro del árbol y que se movieron fuera) y se dejan en su sitio; no queda ningún proceso arrancado: no se arrancó ninguno.

**L75 (T42: el panel de la barra viaja en el release, y el instalador publicado lo instala, 2026-12-10):** El panel funcionaba y su instalación estaba en `install.sh`, pero el activo que la gente descarga —`mando-installer.sh`, un solo fichero— no llevaba el plugin dentro: una instalación desde el release decía una línea y dejaba la barra sin panel. Ahora el release publica el plugin como su propio activo y el instalador lo trae, lo verifica y lo descomprime.

- **El activo, y cómo se construye.** `scripts/build-panel-package.sh` copia `packaging/omarchy-plugin/mando-panel` a un directorio de trabajo con ese nombre, y `tar` con `--sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner`, excluyendo `__pycache__` y `*.pyc`, escribe `mando-panel.tar.gz`: una sola carpeta de primer nivel (`mando-panel/…`), que es lo que el instalador descomprime y lo que obtiene quien lo abre a mano. Dos builds del mismo árbol salen byte a byte iguales (`sha256 cd00e059…` las dos veces), y `--mtime=@0` evita que el tarball grabe cuándo se construyó. La receta vive ahí y no en el YAML: el workflow llama al script y el test del release ejecuta el mismo script, así que lo que un test lee del tarball es lo que se publica.
- **El release, con los mismos cinco en los cinco sitios.** Paso nuevo `Package the bar panel` después de hornear el instalador; `SHA256SUMS` pasa a `sha256sum mando-x86_64 mando.AppImage mando-installer.sh mando-panel.tar.gz`; la attestation (`subject-path`) y la subida (`files`, con `fail_on_unmatched_files: true`) llevan `dist/mando-panel.tar.gz`, y el artefacto de un `workflow_dispatch` también, para que un ensayo a mano se pruebe con lo mismo que se descarga. El nombre es una sola cadena en tres plazas —el workflow, `readonly PANEL_ASSET` de `install.sh` y `SHA256SUMS`— y `the_panel_artifact_is_one_name_for_the_build_the_sums_and_the_installer` falla si dos se separan. `the_attestation_covers_exactly_the_files_the_release_publishes` sigue comparando las dos listas sin saber cuántos son.
- **Qué hace el instalador, y en qué orden.** El paso del panel pregunta primero si hay Omarchy (su directorio de plugins **y** el comando) y solo después resuelve el plugin: `MANDO_PANEL_SOURCE` si está puesto, el `packaging/omarchy-plugin/mando-panel` de al lado si existe, y si no el activo del release. Ese camino hace `download` (el `fetch` partido en dos: sin `die` para un activo opcional), comprueba la suma contra el **mismo** `SUMS_FILE` con el que se verificó el binario, descomprime en `$TMP_DIR/panel` y solo entonces copia a la copia duradera —`~/.local/share/mando/mando-panel`, o `DIR/share/mando/mando-panel` en una instalación escalonada— y enlaza ahí. La copia duradera no es un lujo: el `trap cleanup` borra `$TMP_DIR` al salir, y un enlace a un plugin borrado deja la barra cargando una ruta que ya no existe; el test lo afirma (`!target.starts_with(scratch.join("tmp"))` y el `manifest.json` legible después de terminar). Después, lo de siempre: `ln -sfn`, `omarchy-shell shell rescanPlugins`, `omarchy plugin enable mando.panel --before omarchy.clock`, y `--no-tray` en el autostart solo si la shell aceptó. La copia se sobrescribe en cada instalación (`cp -R` sobre la misma ruta, sin versión en el nombre) y una segunda pasada sale 0 y vuelve a dejar el enlace bueno.
- **Las tres frases de los tres modos de fallo.** Sin Omarchy: «no hay Omarchy en este equipo (su directorio de plugins y el comando «omarchy»): no se instala el panel de la barra; el servidor y su bandeja funcionan igual.» — y **no se descarga nada** (el log de `curl` del test no existe). Activo que falta o no se pudo descargar: «el release v9.9.9 no trae mando-panel.tar.gz o no se pudo descargar: no se instala nada del panel y el icono de la bandeja se queda.», con el resumen diciendo lo mismo en una línea. Suma que no cuadra: «el SHA-256 de mando-panel.tar.gz no coincide con el del release (esperado …, obtenido …): el archivo está corrupto o manipulado, y nada del panel se instala sin verificar; el icono de la bandeja se queda.» Las dos últimas salen con **exit 0** y la instalación completa («Prueba funcional superada.»), no escriben nada del panel (`etc/omarchy` y `share/` no existen) y la segunda ni siquiera le pide nada a la shell: `PANEL_STATE` pasa a `no-artifact` o `bad-checksum`, el autostart se escribe sin `--no-tray` y el resumen lo dice. `MANDO_PANEL_SOURCE` apuntando a una carpeta que no existe es un cuarto estado (`no-payload`) que ya no descarga nada: pediste una copia concreta y se dice.
- **Cómo se prueba, y qué se puso rojo.** Rojos observados **antes** de implementar: `cargo test -p mando-app --test release` → 3 `FAILED` (9 pasan), `--test installer` → 5 `FAILED` (23 pasan). Dos tests más se escribieron después de implementar: `the_panel_source_variable_still_decides_which_plugin_is_linked` es de preservación (tenía que pasar y pasa) y `a_panel_source_that_does_not_exist_installs_nothing_and_downloads_nothing` fija el estado `no-payload` que este cambio introduce, así que su rojo no se observó. Los tests que faltaban y lo que cada uno pone rojo, escrito en su comentario: `the_published_installer_fetches_and_verifies_the_panel_artifact` (una sola petición, al release que se instala, suma verificada, enlace a un plugin real y fuera del temporal), `a_machine_without_omarchy_never_downloads_the_panel` (ni una petición y nada escrito), `a_panel_artifact_that_does_not_add_up_is_not_installed` (exit 0, nada instalado y la shell ni enterada), `a_release_without_the_panel_artifact_keeps_the_installation_working` (el 404 no es «el release no existe»), `the_dry_run_plans_the_panel_download_of_a_published_installer` (plan con URL, descompresión y destino, sin ejecutar nada), y en el release `the_panel_artifact_is_one_name_for_the_build_the_sums_and_the_installer` y `the_panel_artifact_carries_the_plugin_and_nothing_it_should_not` (construido desde una copia con un `__pycache__` dentro: el `.pyc` no viaja). El banco monta un release de pega (`curl` falso que sirve por nombre y contesta 22 al que falta), copia `install.sh` a otro directorio —que es lo que hace que el plugin no esté al lado— y construye el activo con el script de verdad, así que el instalador se prueba contra el artefacto que produce el pipeline.
- **A mano, en `/tmp/mando-work/L75-demo`, con el instalador publicado de pega.** `bash published/mando-installer.sh --prefix … --version v9.9.9 --binary … --sums …` con `env -i`, un `omarchy`/`omarchy-shell` falsos y un `curl` falso sobre un release de pega: (A) activo presente y suma buena → «SHA-256 correcto: mando-panel.tar.gz (cd00e059…)», «descomprimido en …/prefix/share/mando/mando-panel», enlace `mando-panel -> …/prefix/share/mando/mando-panel` con su `manifest.json` legible, `omarchy plugin enable mando.panel --before omarchy.clock` en el registro, `Exec="…/bin/mando" serve --no-tray` y exit 0; el `$TMPDIR` de la ejecución queda vacío y la copia sigue ahí después. Segunda pasada idéntica: exit 0, vuelve a descomprimir y a enlazar. (B) el mismo release sin el activo → la frase, exit 0 y sin `etc/omarchy` ni `share/`. (C) `SHA256SUMS` con 64 ceros para el panel → la frase de la suma, exit 0, nada del panel y `Exec` sin `--no-tray`. (D) sin Omarchy → la frase, exit 0 y **cero** peticiones en el log de `curl`. Nada de `~/.config/omarchy` de esta máquina se ha tocado: todo va con `XDG_CONFIG_HOME`/`XDG_DATA_HOME` de pega.
- **Verificación.** `cargo run -p xtask -- ci` con **exit 0**: `fmt --all --check` y `clippy --workspace --all-targets -- -D warnings` limpios (dos `pedantic` cazados y corregidos en los tests: `format_push_string` y `case_sensitive_file_extension_comparisons`), **510 tests en 37 líneas `test result`**, 0 fallos (L74: 501 en 37; los nueve nuevos son siete de `installer.rs` y dos de `release.rs`, y los dos tests del release que ya existían se ampliaron —los cinco nombres publicados y `SHA256SUMS`— sin debilitar nada). `bash -n install.sh scripts/*.sh scripts/appimage/AppRun`: limpio. `web/styles.css` no se mueve: regenerado con el CLI fijado (`4.3.5`, el de `.css-engine/`) a un fichero temporal sale `sha256 46d9248d…`, idéntico al cometido, aunque esta tarea haya añadido palabras a documentos que Tailwind también escanea. Las suites del plugin no se han vuelto a correr: del plugin solo se ha tocado su `README.md`.
- **Lo que no queda probado, y no se disimula.** El camino del release **no se ha ejecutado**: un `workflow_dispatch` que construya `dist/mando-panel.tar.gz`, lo sume, lo atteste y lo suba sigue siendo lo único que puede probarlo, y ni el runner ni el `appimagetool` existen en esta máquina. Tampoco se ha probado una descarga de verdad desde GitHub: el `curl` del test y del banco es falso y sirve un directorio local, así que lo que hay es el contrato del instalador contra un release de pega, no la red. Una barra de Omarchy de verdad cargando el plugin descomprimido no se ha visto (pide una segunda máquina o tocar el `~/.config/omarchy` de esta). Y queda una consecuencia de no tener `crates/mando-app/src/uninstall.rs` en las superficies: **`mando uninstall` borra el enlace y no la copia** de `~/.local/share/mando/mando-panel` (`remove_one` se niega a borrar directorios y el camino de `--prefix` solo quita ficheros), así que tras una instalación desde el release queda esa carpeta; está dicho en `ARCHITECTURE.md`, en `AGENTS.md` y en el README del plugin, y arreglarlo es añadir esa ruta a `Paths` con borrado recursivo, en un cambio que toque `src/uninstall.rs`. No se ha tocado `README.md` raíz ni `docs/adr/0004` («las cuatro rutas», «los cuatro ficheros»), que siguen desactualizados a propósito por la misma razón. Los temporales de esta tarea viven en `/tmp/mando-work/` (`L75-demo/` con el home, los prefijos, el release de pega y los registros; `panel-a.tar.gz`/`panel-b.tar.gz` con las dos construcciones idénticas; `panel-a.tar.gz` y `ci-L75.log`; `styles-L75.css`) y se dejan en su sitio; hay además un `/tmp/mando-work-panel/` que sobró de una primera prueba del script y que se deja nombrado aquí. No queda ningún proceso arrancado: no se arrancó ninguno.

**L76 (remate de T42: `mando uninstall` se lleva también la copia descomprimida del panel, 2026-12-10):** L75 dejó dicho un agujero y aquí se cierra: la copia que `install.sh` descomprime cuando el plugin viene del release se quedaba en `~/.local/share/mando/mando-panel` después de desinstalar, porque `Paths` solo conocía ficheros y `remove_one` se niega —con razón— a borrar directorios.

- **La sexta ruta, y de dónde sale.** `Paths` gana `panel_copy`: `<prefix>/share/mando/mando-panel` en una instalación escalonada y `<XDG_DATA_HOME o ~/.local/share>/mando/mando-panel` en la del sistema, que son exactamente las dos rutas que calcula `panel_home` en `install.sh`. `paths()` recibe un cuarto argumento (`xdg_data_home`) para resolverla con la misma caída que `user_data` y que `mando_server::layouts`, y `run()` le pasa `XDG_DATA_HOME`. Va la última en `targets()`, después del enlace del panel, así que el resumen la lista al final y el `disable_panel` de la shell sigue ocurriendo antes de que nada desaparezca.
- **La rama recursiva, tal y como quedó.** `remove()` llama a `remove_target(target, paths.panel_copy.as_deref())`; todo lo que no sea la copia va a `remove_one` sin tocar, y la copia pasa por `is_panel_copy`, que exige **identidad** (`copy == target`, comparando rutas, nunca un nombre reconstruido a partir del target), **forma** (`file_name() == "mando-panel"` y su padre llamado `mando`) y que `symlink_metadata` diga que es un directorio real. Un enlace en esa posición se **rechaza y no se sigue** (`file_type().is_symlink()` antes de nada, con la razón impresa), porque `remove_dir_all` detrás de un enlace borra el árbol al que apunta; un fichero donde va la copia toma el camino normal. La forma es lo que deja fuera, por construcción, a `~/.local/share/mando` (se llama `mando`, no `mando-panel`) y a `~/.local/share/mando/layouts` (se llama `layouts`): los layouts del usuario son hermanos de la copia, no parte de ella. Un `EACCES` en la copia se **informa y no se escala**: la única escalada de este fichero hace `rm -f`, que no puede con un directorio, y un borrado recursivo con privilegios no es algo que un desinstalador deba aprender para una carpeta suya.
- **El plan y el resumen lo nombran.** `plan()` tiene dos ramas nuevas antes de la de «es un directorio»: la copia dice «se borraría con todo su contenido: es la copia del panel que descomprimió el instalador, y es el único directorio que esta orden borra», y un enlace en su sitio dice que ahí solo se borra la copia y nunca lo que un enlace señala. El resumen real lista `borrado: <copia>`, y la línea de lo que no se ha borrado ahora lleva el motivo entre paréntesis (`no se ha borrado: <ruta> (es un enlace, …)`), que era la única forma de que el usuario supiera por qué. La segunda pasada sale 0 con `no estaba: <copia>`.
- **Los tres tests, y qué los pone rojos.** Escritos **antes** de implementar, y rojos observados (`cargo test -p mando-app --test uninstall` → **3 `FAILED`, 8 pasan**): `the_unpacked_panel_copy_goes_with_its_contents_and_the_summary_names_it` (el plan nombra la copia y dice «con todo su contenido», el borrado real se la lleva con su `manifest.json` y su `i18n/es.json`, un hermano bajo el mismo `share/mando` sobrevive, y la segunda pasada dice «no estaba»); `the_layout_catalogue_next_to_the_copy_is_the_users_and_survives` (con `--prefix` y `XDG_DATA_HOME` elegidos para que la copia y el catálogo caigan en el mismo `share/mando`, el catálogo, el icono de la bandeja y el propio directorio `mando` siguen ahí, el resumen dice «conservado: <layouts>», y el plan de una instalación del sistema nombra `~/.local/share/mando/mando-panel` con `XDG_DATA_HOME` sin poner y `<data>/mando/mando-panel` con él puesto); `a_symlink_where_the_copy_goes_is_refused_and_not_followed` (un enlace a un directorio con un `tesoro.txt` sale con error, se nombra como no borrado, el enlace se queda, el tesoro sigue y el resto de la desinstalación termina). El rojo de los tres era el mismo hecho: la copia no estaba en `targets()`, así que el plan no la nombraba y el borrado la dejaba.
- **Un unitario más, y qué pone rojo.** `only_the_copy_itself_may_be_removed_recursively`, en `src/uninstall.rs`: decidir por nombre de fichero o aceptar «cualquier directorio bajo el data home» haría borrable `~/.local/share/mando`, que es donde viven los layouts; el test comprueba que `…/mando` y `…/mando/layouts` se rechazan y sobreviven, que un `mando-panel` con el mismo nombre en otro sitio también se rechaza (identidad, no último componente), y que la copia sí se va con su contenido y sin el árbol de encima. Se escribió después de implementar (no se observó su rojo, y se dice).
- **Verificación.** `cargo run -p xtask -- ci` con **exit 0**: `fmt --all --check` y `clippy --workspace --all-targets -- -D warnings` limpios, **514 tests en 37 líneas `test result`**, 0 fallos (L75: 510 en 37; los cuatro nuevos son tres de `tests/uninstall.rs` y uno unitario de `src/uninstall.rs`), y los once de `--test uninstall` en verde (8 de antes sin tocar). A mano, con el binario y `/tmp/mando-work/L76-demo` (`XDG_CONFIG_HOME`/`XDG_DATA_HOME` de pega): `--dry-run` nombra la copia con «con todo su contenido» y «conservado: …/data/mando/layouts»; la pasada real borra el enlace y la copia, deja `data/mando/layouts/mio.json` y el directorio `share/mando` (vacío) en su sitio, y la segunda dice `no estaba` para las seis; con la copia sustituida por un enlace a `precioso/`, la pasada sale 1 con `no se ha borrado: …/mando-panel (es un enlace, y ahí solo se borra la copia que descomprimió el instalador: no se sigue un enlace para borrar lo que hay detrás)`, el enlace se queda y `precioso/tesoro.txt` sigue leyéndose. Nada de `~/.config/omarchy` ni de `~/.local/share/mando` de esta máquina se ha tocado: el enlace real de `~/.config/omarchy/plugins/mando-panel` sigue donde estaba y no hay ninguna copia bajo `~/.local/share/mando` (solo `layouts`).
- **Lo que decía la documentación y ya no es verdad.** `AGENTS.md` decía que `mando uninstall` borra el enlace y **deja** la copia «porque borra ficheros y nunca un directorio»; el README del plugin decía lo mismo y ofrecía `rm -rf` como remedio; `ARCHITECTURE.md` hablaba de «las cinco rutas» y de que el comando nunca borra un directorio. Los tres están corregidos, `main.rs` nombra la copia en la ayuda de `uninstall`, y el README del plugin enumera los tres tests nuevos. Sigue siendo verdad que el catálogo `~/.local/share/mando/layouts` es del usuario y que nada de eso se toca.
- **Sobre `.gitignore`.** El patrón era `tools/` sin anclar, que ignora cualquier `tools/` a cualquier profundidad —también el del plugin—; `/tools/` (raíz del repositorio) es lo que yo habría escrito, y con el cambio `git check-ignore` ya no contesta para `packaging/omarchy-plugin/mando-panel/tools/stub_server.py`. Ese fichero sí debe viajar: es el servidor de pega que arranca `tests/status_contract.py` y el README del plugin lo documenta. Queda staged por quien manda en el índice; no lo he tocado.
- **Lo que no queda probado.** Una desinstalación **del sistema** de punta a punta no se ejecuta aquí (tocaría `/usr/local/bin/mando` y `/etc`): lo que hay es su plan en `--dry-run`, que es lo que el banco comprueba, más la escalonada real, que comparte todo el código salvo la raíz. El caso de permisos de la copia (un `EACCES` que se informa en vez de escalarse) no tiene test propio: pide un directorio que el usuario no pueda escribir en el `XDG_DATA_HOME` de pega, y se prefiere decirlo antes que fingirlo. Tras borrar la copia queda el directorio que la contenía (`share/mando` escalonado, `~/.local/share/mando` en el sistema) vacío o con los layouts: a propósito, porque es el que puede ser del usuario. Los temporales de esta pasada viven en `/tmp/mando-work/L76-demo/` (prefijo, `data/mando/layouts/mio.json`, `precioso/tesoro.txt`, el enlace que se dejó a propósito y `link.log`) y `ci-L76.log`, y se dejan en su sitio; no queda ningún proceso arrancado.
