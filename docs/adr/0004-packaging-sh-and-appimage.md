# ADR 0004 — Distribución: `install.sh` + AppImage con binario estático

- Estado: aceptada
- Fecha: 2026-12-05

## Contexto

Requisito del usuario: un único instalador descargable desde GitHub Releases,
sin ninguna configuración técnica, que contenga sus dependencias y lo haga todo
con comprobaciones. Se descartan `.rpm` y `.tar.zst`.

## Decisión

1. **El binario se compila estático (`x86_64-unknown-linux-musl`).** Esto no es
   un detalle: es la razón por la que un solo `install.sh` puede servir a Ubuntu,
   Debian, Arch y Fedora. Un binario enlazado a glibc obligaría a paquetes por
   distro; un binario estático no tiene dependencias compartidas que resolver,
   así que `.deb` y `.rpm` dejan de aportar nada.
2. **Dos artefactos publicados por release:**
   - `mando-installer.sh` — comprueba el kernel y la arquitectura (Linux x86_64;
     el binario estático es justo lo que hace innecesaria una detección de
     distro), verifica el SHA-256, instala el binario, la regla udev, el módulo en
     `modules-load.d` y la entrada XDG de autostart, recarga udev y termina
     ejecutando la prueba funcional, `mando doctor --probe-pad`.
   - `mando.AppImage` — comodidad sin instalar. No puede instalar la regla udev
     por sí solo, así que en el primer arranque reutiliza la misma ruta
     `mando doctor --fix-udev` que el instalador.
3. **Integridad:** `SHA256SUMS` y attestation de procedencia de GitHub en cada
   release.
4. **Root una sola vez.** La regla udev usa `TAG+="uaccess"`, que da acceso por
   ACL de logind al usuario de la sesión activa. Nadie se añade al grupo `input`
   y el uso diario no requiere `sudo`.
5. **Idempotencia y reversibilidad:** el instalador detecta instalaciones
   previas y migra la configuración sin sobrescribirla; `mando uninstall`
   deshace todo y conserva `~/.config/mando/` salvo `--purge`.
6. **Comprobaciones que bloquean:** el instalador falla con código distinto de
   cero si `mando doctor --probe-pad` no pasa. La prueba funcional crea un mando
   de prueba, espera su identidad de Xbox 360 en `/sys/class/input`, escribe un
   botón y un eje, lo destruye y comprueba que el dispositivo ya no está; si
   falla, no se registra el autostart.

## Consecuencias

- Dos artefactos que mantener en lugar de seis, y una sola ruta de código para
  los permisos.
- Si más adelante se quisiera aparecer en un centro de software, `dist` puede
  volver a generar `.deb`/`.rpm` desde la misma configuración sin rediseñar nada.
- Sin gestor de paquetes no hay actualizaciones automáticas: el propio
  `install.sh` actúa como actualizador al reejecutarse. La segunda mitad de esta
  frase —que `mando doctor` informa de la versión instalada frente a la última
  publicada— **no existía** cuando se escribió esto: `doctor` imprimía siete
  comprobaciones del entorno y la versión instalada la enseñaban `mando --version`
  y el panel. Quedó anotado en las notas de T31 y se entregó en T35 (notas al
  final de este documento), como octava comprobación.

## Notas de implementación (T11)

- **Activos publicados.** Los dos artefactos de usuario son
  `mando-installer.sh` y `mando.AppImage`. El release publica además
  `mando-x86_64` (el mismo binario estático) y `SHA256SUMS`, porque el
  instalador los descarga y verifica; sin ellos no puede cumplir S6. La
  attestation de procedencia cubre los cuatro ficheros publicados, `SHA256SUMS`
  incluido: es lo que el instalador compara con el binario, así que forma parte
  de la cadena que el usuario comprueba. La lista de ficheros publicados, la de
  la attestation y la del paso de sumas son la misma y la compara un test.
- **La etiqueta manda, y se comprueba.** `scripts/check-release-version.sh`
  para el release si la etiqueta no es la versión que imprime el binario
  (`[workspace.package] version`, que es lo que enseñan el panel y `mando
  --version`): si no, `v0.2.0` publica un instalador que descarga un binario
  `v0.2.0` que dice `0.1.0`, y nada más se entera. La etiqueta se hornea en el
  instalador con `scripts/bake-installer.sh`, que reescribe **solo** la línea
  `readonly BAKED_VERSION=`; una sustitución sobre el archivo entero reescribe
  también el marcador con el que `resolve_version` compara esa línea, y el
  instalador publicado se para diciendo que no sabe qué versión instalar.
- **A mano antes que en un tag.** El workflow también se lanza con
  `workflow_dispatch` y la etiqueta como entrada: construye lo mismo y se para
  antes de la attestation y del `upload`, dejando los cuatro ficheros como
  artefacto de la ejecución. El primer tag no es la primera ejecución del camino
  de release.
- **Rutas de instalación.** El instalador escribe el binario en
  `/usr/local/bin/mando`, la regla en `/etc/udev/rules.d/60-mando-uinput.rules`,
  el módulo en `/etc/modules-load.d/mando-uinput.conf` y la entrada XDG en
  `~/.config/autostart/mando.desktop`. `--prefix DIR` es una instalación
  escalonada: las cuatro rutas se escriben bajo `DIR` (`DIR/bin`, `DIR/etc/…`) y
  no se ejecutan `modprobe` ni `udevadm`. Sirve para empaquetar y para probar el
  instalador sin root.
- **Una sola elevación.** Los pasos de root (binario, regla, módulo, `modprobe`
  y las dos llamadas a `udevadm`) se acumulan y se ejecutan en un único
  `pkexec sh -c` o `sudo sh -c`. La entrada de autostart y la prueba funcional
  corren como el usuario; en una instalación escalonada no se pide nada.
- **Nunca se ejecuta como root.** Con uid 0 la entrada de autostart iría al home
  de root y la prueba funcional comprobaría el usuario equivocado, así que el
  instalador se para antes de escribir nada con un mensaje en español que pide
  ejecutarlo con el usuario normal y dejar que pida la contraseña solo para los
  pasos que la necesitan.
- **Puerta funcional.** `mando doctor --probe-pad` crea un mando por la fábrica
  real, espera su identidad en `/sys/class/input`, escribe el botón A y el eje X,
  lo destruye y falla si el dispositivo sobrevive o si el kernel rechaza un
  evento. El instalador aborta con el diagnóstico en español que imprime el
  binario. La comprobación compara contra los dispositivos que ya existían, así
  que un mando Xbox real conectado no puede hacerla pasar.
- **El autostart se instala el último.** La entrada XDG se escribe solo después
  de que la prueba funcional pase: un gate fallido no deja una máquina armada
  para arrancar un servidor sin mandos. El resumen de una instalación escalonada
  no dice que el servidor arranque solo, porque no registra autostart.
- **Arranque al entrar, con un solo mecanismo (T29).** El instalador escribe la
  entrada XDG **y ninguna unidad de `systemd --user`**. Antes escribía las dos y
  no activaba la unidad: una máquina que parecía armada dos veces estaba armada
  una, y quien ejecutara `systemctl --user enable --now mando.service` —lo que
  el propio resumen sugería— arrancaba dos servidores al entrar. La entrada XDG
  gana porque la honra cualquier escritorio y existe en cualquier distro (S7),
  porque no tiene paso de `enable` con el que quedarse a medias, y porque hereda
  el entorno de la sesión, que es justo lo que necesita el icono de la bandeja.
  Lo que se pierde es `Restart=on-failure`; lo que se gana es que no puede
  arrancar dos veces. `mando doctor` informa del estado real —instalada, sin
  instalar o instalada dos veces— y no borra nada.
- **AppImage.** `scripts/build-appimage.sh` monta el AppDir (binario en
  `usr/bin/mando`, `AppRun`, `.desktop`, icono renderizado de `assets/icon.svg`)
  y llama a `appimagetool`. El `AppRun` comprueba `/dev/uinput` antes de
  arrancar: con terminal ofrece `mando doctor --fix-udev`; sin terminal avisa y
  sirve la webapp sin mandos. Reenvía los argumentos: si el primero es `serve`
  o `doctor` los pasa tal cual (`mando.AppImage doctor --fix-udev` ejecuta
  doctor), y si no, inserta `serve` (`mando.AppImage --port 7400`). Necesita un
  binario musl estático, `appimagetool` y `rsvg-convert` o ImageMagick; se
  construye en CI porque aquí no hay toolchain musl.
- **Repositorio de descarga.** El instalador lleva
  `UPSTREAM_REPOSITORY="verdulife/mando"`; un test de CI lo compara con
  `GITHUB_REPOSITORY` y falla si un fork o un renombrado publica URLs que no
  existen. `MANDO_RELEASE_REPOSITORY` permite apuntar a otro propietario/repo
  sin editar el script, y solo se acepta con la forma `propietario/repositorio`.
  Las descargas llevan tiempos acotados (`--max-time`/`--timeout`, reintentos
  limitados) para que una conexión colgada no deje el instalador esperando para
  siempre.
- **`mando uninstall`** quedó fuera de T11 a propósito: deshacer la instalación
  toca configuración de usuario y decisiones de conservación (`--purge`) que
  merecían su propia tarea. La tarea llegó (T31); ver el apartado siguiente, que
  también corrige dos frases de este ADR que nunca fueron verdad.

## Notas de implementación (T31): deshacer, y una configuración que se migra sola

Las dos deudas que este ADR arrastraba desde la decisión 5 y desde su contexto.

- **`mando uninstall` existe, y en el sitio donde se prometió: en el binario.** No
  es un modo del instalador, es un subcomando. Borra **exactamente** las cuatro
  rutas que escribe la nota de T11 —el binario, la regla de udev, el fichero del
  módulo y la entrada XDG— y nada más: ni un directorio, ni un comodín, ni una
  ruta recordada. Con `--prefix DIR` toma las cuatro de `DIR`, que es como se
  deshace una instalación escalonada y la única forma de probarlo sin tocar
  `/etc` ni `/usr/local`.
- **Para un Mando en marcha, primero se le pide que se salga.** Se buscan los
  procesos cuyo `/proc/<pid>/exe` es ese binario exacto —el propio `mando
  uninstall` excluido— y se les manda `SIGTERM`, que es la ruta que `serve` ya
  maneja: retira `mando.local` y sale con 0. Nunca `SIGKILL`; un servidor que no
  atiende la petición se nombra en el resumen y la desinstalación sigue, porque
  desenlazar un binario en ejecución no rompe nada en Linux.
- **Una sola elevación, y solo para lo que la necesita.** Primero se borra
  directamente, así que un `uninstall` ejecutado como root no pide nada y una
  instalación escalonada en un directorio del usuario tampoco. Las rutas que
  contestan `EACCES` se acumulan en **una** invocación de `pkexec` (preferido) o
  `sudo` con `rm -f`: el mismo envoltorio y la misma petición única que hace
  `install.sh`.
- **Lo que es del usuario no es del instalador.** `~/.config/mando` y
  `$XDG_DATA_HOME/mando/layouts` se conservan y se listan como conservados.
  `--purge` los borra junto al icono que publicó la bandeja, después de imprimir
  lo que eso cuesta: nombres de dispositivos, layouts recordados, idioma, sonido,
  vibración, layout por defecto y los layouts creados en el panel.
- **Idempotente, y sincero con una máquina donde no hay nada.** Una ruta que no
  está no es un error; una ejecución en la que no había nada lo dice y sale con 0.
  Lo que siga ahí después —un directorio donde debería haber un fichero, una ruta
  que necesitaba privilegios que ningún envoltorio pudo pedir— se reporta y hace
  que el comando salga distinto de cero.
- **Lo que no hace: `udevadm control --reload-rules`.** La regla deja de aplicarse
  al siguiente recargado o al reiniciar, y el resumen lo dice. El contrato del
  comando son los ficheros del instalador, y un `rm` por fichero es todo él.
- **La configuración dice en qué forma está.** `config.toml` lleva ahora
  `version = 2`; un fichero sin `version` es la versión 1, que es la forma de las
  dos etapas históricas (el layout suelto por dispositivo y, después, el nombre en
  una tabla con los cuatro valores por defecto globales al lado). Al cargar, un
  fichero de versión anterior se reescribe **una vez** en la forma actual, después
  de copiar el anterior a `config.toml.v<versión>.bak` al lado —la primera copia de
  una versión no se sobrescribe nunca— y con el mismo renombrado atómico que usa
  cualquier guardado, así que un corte deja el fichero viejo o el nuevo y el
  siguiente arranque vuelve a migrar. Si la copia no se puede escribir, no se
  migra: nada se reescribe sin la copia de lo que sustituye. La migración es un
  `INFO` que nombra el fichero de la copia. No se pierde nada: nombres, layouts
  recordados, idioma, sonido, vibración y el layout por defecto. Un fichero
  escrito por un Mando **más nuevo** se lee y no se reescribe nunca (el guardado
  se rechaza con un aviso, en vez de degradarlo y perder las claves que esta
  versión no conoce), y uno ilegible o corrupto sigue siendo lo que era: un aviso
  en español, los valores por defecto y el servidor arrancando.
- **Dos frases de este ADR que nunca fueron verdad, y que ahora se corrigen.** La
  decisión 2 decía que el instalador «detecta distro y arquitectura»: comprueba el
  kernel y la arquitectura, y la detección de distro no existe ni hace falta
  porque el binario es estático (S7). Y decía que «termina ejecutando `mando
  doctor`»: termina con `mando doctor --probe-pad`, que es la puerta funcional y
  no las comprobaciones del entorno. Se corrigen aquí en vez de en silencio, como pedía
  el registro (entradas 12 y 13 de T11).
- **Lo que este ADR sigue prometiendo y todavía no existe.** Esa promesa ya no
  está pendiente: que `mando doctor` informe de la versión instalada frente a la
  última publicada (consecuencias) se entregó en T35 y está abajo. Lo que sigue sin
  verificarse son las tres líneas del contexto: el workflow de release nunca se ha
  ejecutado en GitHub, ningún tag se ha publicado y ningún artefacto se ha
  descargado nunca; el binario musl estático se ha construido y arrancado en la
  máquina de desarrollo (L61, L62), no en CI.

## Notas de implementación (T35): `doctor` dice si hay un Mando más nuevo

La segunda mitad de la frase de las consecuencias —«el propio `install.sh` actúa
como actualizador al reejecutarse; `mando doctor` informa de la versión instalada
frente a la última publicada»— era la única promesa de este ADR sin código detrás.
Ahora es la octava comprobación.

- **Dónde pregunta.** `https://api.github.com/repos/verdulife/mando/releases/latest`,
  sin autenticar y de solo lectura: un `GET`, un `tag_name`. El repositorio es
  `update::RELEASE_REPOSITORY` y lo compara un test con el `UPSTREAM_REPOSITORY`
  del instalador, porque avisar de una release que `install.sh` no puede descargar
  sería peor que callarse. `MANDO_RELEASE_URL` permite apuntarlo a otro sitio (un
  test, un espejo) y solo acepta `http://` o `https://`.
- **Cómo pregunta, y por qué así.** Nada en este workspace habla TLS, y un binario
  estático que lleve su propia pila TLS y su almacén de certificados raíz es otro
  producto, con la obligación de mantenerlo al día. Se pregunta con `curl` —o
  `wget`, si el primero no está— que son los dos programas que `install.sh` ya
  necesita para descargar Mando. Un sistema sin ninguno de los dos contesta «no se
  pudo comprobar», que no es un fallo. El proceso vive en
  `crates/mando-server/src/update.rs` justo para que `diagnostics.rs` siga sin
  arrancar ninguno: un test fija que solo hay un `Command::new`, que los dos
  clientes son esos dos y que la URL es `https`.
- **Tres respuestas y ningún rojo.** «Al día: la última versión publicada es X
  (esta es Y)», «hay una versión más nueva publicada (X)» —`WARN`, porque Mando
  funciona y la actualización la decide el usuario— y «no se pudo comprobar
  (motivo)» —`WARN`, con el motivo y con la frase que dice que sin conexión no hay
  nada que arreglar—. Ninguna es `FAIL`: sin red, con un DNS roto, con un plazo
  agotado, con un proxy que se come la petición o con una respuesta que no es la
  esperada, la máquina no está rota y `doctor` no puede salir distinto de cero por
  esto. Una etiqueta que no se puede leer como versión («nightly») cae en la misma
  respuesta en vez de inventar una versión a la que actualizarse.
- **El plazo, y quién espera.** Dos segundos para el intento entero: un solo
  cliente, sin reintentos —reintentar con `wget` después de un `curl` fallido
  gastaría el presupuesto dos veces y convertiría dos segundos en cuatro en la
  máquina que importa, la que no tiene ruta—, `--max-time`/`--timeout` en el
  programa y un plazo propio en `update.rs` que lo mata aunque su bandera no
  cubriera el atasco. Así `doctor` sigue siendo un comando que se espera, y la
  ruta del panel no espera nada: las comprobaciones siguen yendo al *blocking
  pool* y la petición contesta `running`.
- **La caché, y por qué un programa que arranca al entrar la necesita.** Mando
  arranca con la sesión, así que sin caché preguntaría a GitHub una vez por
  sesión, y una máquina aislada pagaría el plazo entero en cada entrada para que
  le dijeran lo que ya sabía. La etiqueta publicada se cree durante seis horas
  (cuatro preguntas al día como mucho, una respuesta con horas de retraso en el
  peor caso) y vive en una línea de `$XDG_CACHE_HOME/mando/latest-release`, o bajo
  `~/.cache/mando` si la variable no está. Borrar ese fichero no rompe nada: la
  siguiente comprobación vuelve a preguntar. Solo se guarda el acierto; un fallo
  no se escribe nunca, porque un portátil que estaba sin red hace un minuto es
  justo el caso que no puede quedarse equivocado durante horas. La escritura es
  temporal + renombrado, y si falla solo deja una línea de registro: la caché es
  una economía, nunca un requisito.
- **Una sola implementación para los dos.** La frase y el veredicto se deciden en
  `diagnostics::check_update` a partir de `update::compare`, así que el terminal y
  el panel dicen lo mismo porque es la misma función. La versión de referencia es
  `mando_server::VERSION` (`[workspace.package] version`), que es también la que
  imprimen `mando --version` y `/health`: un número, un dueño.
