#!/usr/bin/env bash
#
# mando-installer — instala Mando (mandos Xbox 360 virtuales sobre Wi-Fi) en
# Linux x86_64, sin configuración técnica.
#
# Qué hace, en orden:
#   1. Comprueba que este equipo es Linux x86_64.
#   2. Descarga el binario estático del release y su SHA256SUMS, o usa una copia
#      local, y verifica el SHA-256. Si no coincide, no se instala nada.
#   3. Instala el binario en /usr/local/bin/mando.
#   4. Instala la regla udev y el fichero de modules-load.d, carga el módulo
#      uinput y recarga udev. Todo con una sola solicitud de privilegios.
#   5. Si hay un cortafuegos activo (ufw o firewalld), permite el puerto 7355,
#      que es el que sirve Mando, con una sola regla y dentro del mismo bloque
#      con privilegios. Si no hay ninguno activo lo dice y sigue. Nunca instala
#      un cortafuegos, nunca desactiva uno y nunca toca una regla que no sea
#      suya. Reejecutarlo no añade una segunda regla.
#   6. Ejecuta «mando doctor --probe-pad»: crea un mando real, lo usa y lo
#      destruye. Si la prueba no pasa, la instalación falla con el diagnóstico
#      en español que imprime el propio binario y no se registra ningún
#      autostart.
#   7. Si este equipo tiene Omarchy (su directorio de plugins y el comando
#      «omarchy»), enlaza el panel de la barra en
#      ~/.config/omarchy/plugins/mando-panel y lo activa con el comando de la
#      propia shell. Cuando el plugin no viaja junto a este script —el instalador
#      publicado es un solo fichero—, lo descarga del release que está instalando,
#      lo verifica contra el mismo SHA256SUMS y lo descomprime en una copia que
#      sobrevive al instalador. Un panel que no está o que no cuadra con su suma
#      no tumba la instalación: una frase y la bandeja como único icono, porque un
#      panel sin verificar no se instala nunca. Si la shell no acepta la activación,
#      la instalación no falla: lo dice y deja el icono de la bandeja encendido,
#      porque un panel que no llegó a cargarse no puede ser el único icono. Sin
#      Omarchy dice una línea, no descarga nada de esto y no instala nada: el
#      servidor y la bandeja funcionan igual.
#   8. Solo si la prueba pasa, instala la entrada XDG de autostart, para que el
#      servidor arranque al entrar en el escritorio sin root. Es el único
#      mecanismo de arranque que se instala: no se escribe ninguna unidad de
#      systemd, porque dos mecanismos arrancan Mando dos veces al entrar en el
#      escritorio. El «por qué» está en ARCHITECTURE.md, en el apartado de
#      empaquetado. Cuando hay panel, la entrada arranca el servidor con
#      «--no-tray»: es la decisión de un solo icono, y se escribe donde se sabe
#      que la shell aceptó el panel (ver el bloque del panel más abajo).
#
# No se puede ejecutar como root: la entrada de autostart iría al home de root y
# la prueba funcional comprobaría el usuario equivocado.
#
# Reejecutarlo es seguro: actualiza el binario y las unidades, y nunca toca
# ~/.config/mando (la configuración y los layouts del usuario se conservan).
#
# Para deshacerlo, el binario que instala sabe hacerlo: «mando uninstall» borra las
# rutas que escribe este script —el binario, la regla udev, el fichero del módulo,
# la entrada de autostart y el enlace del panel— y conserva ~/.config/mando;
# «mando uninstall --purge» la borra también, después de decir lo que se pierde.
#
# El activo publicado no lleva permiso de ejecución: invócalo con «bash
# mando-installer.sh», no con «./mando-installer.sh».
#
# Modos:
#   --prefix DIR   Instalación escalonada: escribe bin/, etc/udev,
#                  etc/modules-load.d y etc/xdg/autostart bajo DIR; no pide
#                  privilegios y no ejecuta modprobe ni udevadm. Es la forma de
#                  empaquetar y de probar el instalador sin root.
#   --dry-run      Imprime cada paso planificado y no descarga, escribe ni
#                  ejecuta nada.
#
# Opciones para pruebas y uso sin red:
#   --version TAG  Etiqueta del release que se descarga (el instalador publicado
#                  ya lleva la suya incrustada).
#   --binary FILE  Usa este binario en vez de descargarlo (exige --sums).
#   --sums FILE    Usa este SHA256SUMS en vez de descargarlo.
#
# Variables de entorno:
#   MANDO_VERSION             versión del release si no va incrustada.
#   MANDO_RELEASE_REPOSITORY  propietario/repositorio del que se descarga
#                             (por defecto, el repositorio que publica Mando).
#   MANDO_PANEL_SOURCE        directorio del plugin de la barra, cuando no está
#                             junto a este script. Sin él, y sin el plugin al
#                             lado, el instalador publicado descarga el panel del
#                             release y lo verifica antes de descomprimir nada.
#
# Códigos de salida: 0 instalado y probado; 1 error; 2 uso incorrecto.

set -euo pipefail

readonly SCRIPT_NAME="mando-installer"
readonly PROGRAM="mando"
readonly ASSET="mando-x86_64"
# El repositorio que publica Mando. Si se renombra o se hace un fork, el test
# `the_installer_points_at_the_repository_that_publishes_it` lo compara con
# GITHUB_REPOSITORY en CI; `MANDO_RELEASE_REPOSITORY` permite apuntar a otro.
readonly UPSTREAM_REPOSITORY="verdulife/mando"
RELEASE_REPOSITORY="${MANDO_RELEASE_REPOSITORY:-$UPSTREAM_REPOSITORY}"
RELEASE_BASE="https://github.com/$RELEASE_REPOSITORY/releases/download"
readonly RULES_NAME="60-mando-uinput.rules"
readonly MODULE_NAME="mando-uinput.conf"
# El panel de la barra de Omarchy: su carpeta y el id con el que la shell lo
# conoce. La carpeta y el id no coinciden a propósito (Omarchy lee el id del
# `manifest.json` y la carpeta puede llamarse como sea), así que se nombran una
# vez cada uno y el test del instalador los compara con los del plugin.
readonly PANEL_NAME="mando-panel"
readonly PANEL_ID="mando.panel"
# Dónde viaja el plugin en el árbol del repositorio. Cuando esta carpeta no está al
# lado del script —el instalador publicado es un solo fichero—, el plugin se
# descarga del release como su propio activo, con el nombre de abajo: el mismo que
# publica `.github/workflows/release-rust.yml` en SHA256SUMS y en la attestation, y
# el test `the_panel_artifact_is_one_name_for_the_build_the_sums_and_the_installer`
# falla si los tres dejan de coincidir.
readonly PANEL_PAYLOAD="packaging/omarchy-plugin/mando-panel"
readonly PANEL_ASSET="mando-panel.tar.gz"
readonly DEFAULT_PREFIX="/usr/local"
# El puerto que sirve Mando, que es el que se abre en el cortafuegos. Coincide
# con DEFAULT_PORT de mando-server, y el test
# `the_installer_opens_the_port_the_server_serves_on` compara los dos: si algún
# día dejan de coincidir, el instalador abriría un puerto que nadie escucha.
readonly SERVE_PORT="7355"
# El paso de release sustituye la etiqueta publicada en esta línea, y solo en
# esta: `scripts/bake-installer.sh`. Es la única aparición del marcador en el
# archivo, para que el paso compruebe que no queda ninguna: si una sustitución
# se aplicara también a la comparación de `resolve_version`, el instalador
# publicado se pararía diciendo que no sabe qué versión instalar.
readonly BAKED_VERSION="@MANDO_VERSION@"

PREFIX=""
VERSION=""
BINARY=""
SUMS=""
DRY_RUN=0
STEP=0
BIN_PATH=""
RULES_PATH=""
MODULE_PATH=""
AUTOSTART_PATH=""
PANEL_PATH=""
# Qué ha pasado con el panel: `absent` (no hay Omarchy), `no-payload` (la carpeta
# de «MANDO_PANEL_SOURCE» no existe), `no-artifact` (el release no trae el activo, o
# no se pudo descargar), `bad-checksum` (el activo no cuadra con SHA256SUMS, y no se
# instala nada sin verificar), `not-linked`, `refused` (la shell no lo activó) o
# `enabled`. Solo `enabled` apaga la bandeja.
PANEL_STATE=""
# La carpeta del plugin que se va a enlazar, resuelta por `resolve_panel_payload`.
PANEL_PAYLOAD_DIR=""
STAGED=0
ESCALATION=""
ROOT_SCRIPT=""
FIREWALL_RESULT=""
FIREWALL_NOTE=""
TMP_DIR=""
STAGED_BINARY=""
SUMS_FILE=""

usage() {
    cat <<'USAGE'
Uso: bash mando-installer.sh [opciones]

Instala Mando en Linux x86_64: binario estático, regla udev, módulo uinput y,
si la prueba funcional pasa, la entrada XDG de autostart —el único mecanismo de
arranque que instala, para que el servidor no pueda arrancar dos veces al entrar
en el escritorio—. Termina con «mando doctor --probe-pad» y falla si la prueba
no pasa.

Si hay un ufw o un firewalld activo, permite el puerto 7355 (el que sirve Mando)
con una sola regla. No instala ni desactiva ningún cortafuegos y no toca reglas
que no sean suyas.

Si este equipo tiene Omarchy (su directorio de plugins y el comando «omarchy»),
enlaza el panel de la barra en ~/.config/omarchy/plugins/mando-panel y lo activa
con el comando de la propia shell. Cuando el plugin no viaja junto a este script
—el instalador publicado es un solo fichero—, lo descarga del release que está
instalando, lo verifica contra SHA256SUMS y lo descomprime antes de enlazarlo. La
entrada de autostart arranca entonces el servidor con «--no-tray»: la barra lleva
un solo icono de Mando, el casco del panel, en vez de dos que responden a un botón
cada uno. Sin Omarchy no descarga nada de esto y lo dice en una línea. Si la shell
no acepta la activación, la instalación no falla: lo dice y deja el icono de la
bandeja encendido. Un panel que falta o que no cuadra con su suma tampoco es un
fallo de la instalación: una frase, el panel sin instalar y la bandeja como único
icono.

Para deshacerlo, el binario instalado sabe hacerlo: «mando uninstall» borra todo lo
que este script escribe —binario, regla udev, fichero del módulo, entrada de
autostart y el enlace del panel, si lo hay— y conserva tu configuración; «mando
uninstall --purge» la borra también, diciendo antes lo que se pierde.

El archivo descargado del release no lleva permiso de ejecución: invócalo con
«bash mando-installer.sh». No lo ejecutes como root; pide la contraseña solo
para los pasos que la necesitan.

Opciones:
  --prefix DIR   Instalación escalonada bajo DIR (sin root, sin tocar el sistema)
  --dry-run      Imprime cada paso y no escribe ni ejecuta nada
  --version TAG  Release que se descarga (por defecto, el del instalador)
  --binary FILE  Binario local en vez de descargarlo (exige --sums)
  --sums FILE    SHA256SUMS local en vez de descargarlo
  -h, --help     Muestra esta ayuda

Ejemplos:
  bash mando-installer.sh
  bash mando-installer.sh --dry-run
  bash mando-installer.sh --prefix /tmp/mando-prueba --version v0.1.0 \
      --binary ./mando --sums ./SHA256SUMS
USAGE
}

usage_error() {
    printf '%s: %s\n\n' "$SCRIPT_NAME" "$1" >&2
    usage >&2
    exit 2
}

die() {
    printf '\n%s: error: %s\n' "$SCRIPT_NAME" "$1" >&2
    exit 1
}

say() {
    printf '%s\n' "$1"
}

note() {
    printf '   (%s)\n' "$1"
}

warn() {
    printf '%s: aviso: %s\n' "$SCRIPT_NAME" "$1" >&2
}

step() {
    STEP=$((STEP + 1))
    printf '\n%d. %s\n' "$STEP" "$1"
}

cmd() {
    printf '   $ %s\n' "$1"
}

quote() {
    printf '%q' "$1"
}

cleanup() {
    if [ -n "$TMP_DIR" ] && [ -d "$TMP_DIR" ]; then
        rm -rf -- "$TMP_DIR" || true
    fi
}

trap cleanup EXIT

parse_args() {
    while [ "$#" -gt 0 ]; do
        case "$1" in
            --prefix)
                [ "$#" -ge 2 ] || usage_error "«--prefix» necesita un directorio"
                PREFIX="$2"
                shift 2
                ;;
            --prefix=*)
                PREFIX="${1#--prefix=}"
                shift
                ;;
            --version)
                [ "$#" -ge 2 ] || usage_error "«--version» necesita una etiqueta, por ejemplo v0.2.0"
                VERSION="$2"
                shift 2
                ;;
            --version=*)
                VERSION="${1#--version=}"
                shift
                ;;
            --binary)
                [ "$#" -ge 2 ] || usage_error "«--binary» necesita una ruta"
                BINARY="$2"
                shift 2
                ;;
            --binary=*)
                BINARY="${1#--binary=}"
                shift
                ;;
            --sums)
                [ "$#" -ge 2 ] || usage_error "«--sums» necesita una ruta"
                SUMS="$2"
                shift 2
                ;;
            --sums=*)
                SUMS="${1#--sums=}"
                shift
                ;;
            --dry-run)
                DRY_RUN=1
                shift
                ;;
            -h | --help)
                usage
                exit 0
                ;;
            *)
                usage_error "opción desconocida: $1"
                ;;
        esac
    done
}

check_platform() {
    local kernel machine
    kernel="$(uname -s)"
    machine="$(uname -m)"
    if [ "$kernel" != "Linux" ] || [ "$machine" != "x86_64" ]; then
        die "Mando solo se distribuye para Linux x86_64 y este equipo es ${kernel} ${machine}. En otra arquitectura hay que compilarlo desde el código fuente."
    fi
}

refuse_root() {
    if [ "$(id -u)" -eq 0 ]; then
        die "no ejecutes el instalador como root: la entrada de autostart se escribiría en el home de root y la prueba funcional comprobaría el usuario equivocado; ejecútalo con tu usuario normal y te pedirá la contraseña solo cuando haga falta"
    fi
}

check_release_repository() {
    if ! [[ "$RELEASE_REPOSITORY" =~ ^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$ ]]; then
        die "«MANDO_RELEASE_REPOSITORY» debe tener la forma propietario/repositorio (por ejemplo verdulife/mando), no «$RELEASE_REPOSITORY»"
    fi
}

resolve_version() {
    if [ -n "$VERSION" ]; then
        return
    fi
    if [ -n "${MANDO_VERSION:-}" ]; then
        VERSION="$MANDO_VERSION"
        return
    fi
    if [ -n "$BAKED_VERSION" ] && [ "${BAKED_VERSION#@}" = "$BAKED_VERSION" ]; then
        # Sin sustituir, el marcador empieza por «@»; una etiqueta publicada, por
        # «v». Comparar contra el marcador no sirve: el propio paso de release
        # lo sustituiría también aquí y el instalador se quedaría sin versión.
        VERSION="$BAKED_VERSION"
        return
    fi
    die "no sé qué versión instalar: usa el instalador publicado en el release o pasa «--version vX.Y.Z»"
}

choose_paths() {
    if [ -n "$PREFIX" ]; then
        PREFIX="${PREFIX%/}"
        [ -n "$PREFIX" ] || usage_error "«--prefix» no puede ser la raíz vacía"
        BIN_PATH="$PREFIX/bin/$PROGRAM"
        RULES_PATH="$PREFIX/etc/udev/rules.d/$RULES_NAME"
        MODULE_PATH="$PREFIX/etc/modules-load.d/$MODULE_NAME"
        AUTOSTART_PATH="$PREFIX/etc/xdg/autostart/$PROGRAM.desktop"
        # Una instalación escalonada no escribe en tu home: el enlace del panel
        # va bajo el prefijo, donde lo pondría un paquete, y el resumen lo dice.
        PANEL_PATH="$PREFIX/etc/omarchy/plugins/$PANEL_NAME"
        STAGED=1
    else
        BIN_PATH="$DEFAULT_PREFIX/bin/$PROGRAM"
        RULES_PATH="/etc/udev/rules.d/$RULES_NAME"
        MODULE_PATH="/etc/modules-load.d/$MODULE_NAME"
        AUTOSTART_PATH="$(config_home)/autostart/$PROGRAM.desktop"
        PANEL_PATH="$(omarchy_plugins_directory)/$PANEL_NAME"
        STAGED=0
    fi
}

# El directorio de configuración del usuario, con la misma caída que usa el
# servidor para `config.toml` y los layouts.
config_home() {
    printf '%s' "${XDG_CONFIG_HOME:-$HOME/.config}"
}

# Donde Omarchy guarda sus plugins: la mitad de la señal de que Omarchy está
# instalado (la otra es su comando).
omarchy_plugins_directory() {
    printf '%s/omarchy/plugins' "$(config_home)"
}

check_prerequisites() {
    if [ -n "$BINARY" ] && [ -z "$SUMS" ]; then
        usage_error "«--binary» exige «--sums»: el instalador no se salta la verificación SHA-256"
    fi
    if [ "$STAGED" -eq 1 ]; then
        return
    fi
    if ! command -v udevadm >/dev/null 2>&1; then
        die "este sistema no tiene «udevadm»: instala udev (parte de systemd) y vuelve a intentarlo"
    fi
    if ! command -v modprobe >/dev/null 2>&1; then
        warn "no se encontró «modprobe»; el fichero de modules-load.d queda instalado y la prueba funcional dirá si uinput está disponible"
    fi
    ESCALATION=""
    if command -v pkexec >/dev/null 2>&1; then
        ESCALATION="pkexec"
    elif command -v sudo >/dev/null 2>&1; then
        ESCALATION="sudo"
    else
        die "no se encontró «pkexec» ni «sudo»: instala polkit (paquete «polkit») para que el instalador pueda pedir la contraseña solo para los pasos que la necesitan"
    fi
}

temporary_dir() {
    local base="${TMPDIR:-/tmp}"
    printf '%s' "${base%/}"
}

ensure_tmp() {
    if [ -n "$TMP_DIR" ]; then
        return
    fi
    local base
    base="$(temporary_dir)"
    [ -d "$base" ] || die "el directorio temporal «$base» no existe"
    TMP_DIR="$(mktemp -d "$base/mando-installer.XXXXXXXX")"
}

simulated_tmp() {
    printf '%s/mando-installer-simulacion' "$(temporary_dir)"
}

fetch() {
    local url="$1"
    local destination="$2"
    if ! command -v curl >/dev/null 2>&1 && ! command -v wget >/dev/null 2>&1; then
        die "para descargar el release hace falta «curl» o «wget»; instala uno de los dos"
    fi
    download "$url" "$destination" ||
        die "no se pudo descargar $url: comprueba la conexión y que el release $VERSION existe"
}

# La descarga sin el `die`: devuelve lo que diga el cliente (o 127 sin cliente).
# El binario usa `fetch`, porque sin binario no hay instalación; el panel usa esta,
# porque un activo que falta deja la instalación en pie y el panel sin instalar.
download() {
    local url="$1"
    local destination="$2"
    # Tiempos acotados: sin `--max-time`/`--timeout` una conexión colgada deja el
    # instalador esperando para siempre.
    if command -v curl >/dev/null 2>&1; then
        curl --fail --silent --show-error --location \
            --connect-timeout 15 --max-time 300 --retry 3 --retry-delay 2 \
            --output "$destination" "$url"
    elif command -v wget >/dev/null 2>&1; then
        wget --quiet --timeout=30 --tries=3 --waitretry=2 \
            --output-document="$destination" "$url"
    else
        return 127
    fi
}

sha256_of() {
    local file="$1"
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum -- "$file" | awk '{ print $1 }'
    elif command -v shasum >/dev/null 2>&1; then
        shasum --algorithm 256 -- "$file" | awk '{ print $1 }'
    else
        die "no hay «sha256sum» ni «shasum»: sin una herramienta SHA-256 no se puede verificar la descarga"
    fi
}

verify_checksum() {
    local file="$1"
    local name="$2"
    local sums="$3"
    local expected actual
    [ -f "$sums" ] || die "no existe el archivo de sumas «$sums»"
    if ! expected="$(expected_checksum "$name" "$sums")"; then
        die "«$sums» no contiene la suma SHA-256 de $name: sin ella no se puede verificar la descarga y la instalación se cancela"
    fi
    actual="$(sha256_of "$file")"
    if [ "$expected" != "$actual" ]; then
        die "el SHA-256 de $name no coincide con SHA256SUMS (esperado $expected, obtenido $actual): el archivo está corrupto o manipulado y la instalación se cancela"
    fi
    say "SHA-256 correcto: $name ($actual)"
}

# La suma que `sums` declara para `name`, o nada si el archivo no la trae.
expected_checksum() {
    local name="$1"
    local sums="$2"
    local expected
    [ -f "$sums" ] || return 1
    expected="$(awk -v name="$name" '$2 == name || $2 == "*" name { print $1; exit }' "$sums")"
    [ -n "$expected" ] || return 1
    printf '%s' "$expected"
}

rules_content() {
    cat <<'MANDO_RULES'
# TAG+="uaccess" is deliberate: logind grants the ACL to the user of the
# active session, so nobody has to be added anywhere and daily use needs no
# root at all. OPTIONS+="static_node=uinput" creates the node even before the
# module has been autoloaded.
KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"
MANDO_RULES
}

module_content() {
    cat <<'MANDO_MODULE'
uinput
MANDO_MODULE
}

autostart_content() {
    local tray=""
    if [ "$PANEL_STATE" = "enabled" ]; then
        tray=" --no-tray"
    fi
    cat <<MANDO_AUTOSTART
[Desktop Entry]
Type=Application
Name=Mando
Comment=Mandos Xbox 360 virtuales sobre Wi-Fi
Exec="$BIN_PATH" serve$tray
Terminal=false
NoDisplay=false
X-GNOME-Autostart-enabled=true
MANDO_AUTOSTART
}

banner() {
    say "Mando $VERSION — instalador para Linux x86_64"
    if [ "$STAGED" -eq 1 ]; then
        say "Modo escalonado: todo se escribe bajo $PREFIX; no se pide root ni se toca el sistema."
    elif [ "$DRY_RUN" -eq 1 ]; then
        say "Simulación: se imprime el plan completo y no se toca nada."
    else
        say "Instalación del sistema: binario en $BIN_PATH, configuración udev en /etc."
    fi
}

acquire_binary() {
    local base="$RELEASE_BASE/$VERSION"
    if [ -n "$BINARY" ]; then
        step "usar el binario local $BINARY (se omite la descarga)"
        [ -f "$BINARY" ] || die "no existe el binario indicado en «--binary»: $BINARY"
        STAGED_BINARY="$BINARY"
    else
        step "descargar el binario estático $ASSET del release $VERSION"
        cmd "curl -fsSL -o $(simulated_tmp)/$ASSET $base/$ASSET"
        STAGED_BINARY="$(simulated_tmp)/$ASSET"
        if [ "$DRY_RUN" -eq 0 ]; then
            ensure_tmp
            fetch "$base/$ASSET" "$TMP_DIR/$ASSET"
            STAGED_BINARY="$TMP_DIR/$ASSET"
        fi
    fi
    if [ -z "$SUMS" ]; then
        cmd "curl -fsSL -o $(simulated_tmp)/SHA256SUMS $base/SHA256SUMS"
        SUMS_FILE="$(simulated_tmp)/SHA256SUMS"
        if [ "$DRY_RUN" -eq 0 ]; then
            ensure_tmp
            fetch "$base/SHA256SUMS" "$TMP_DIR/SHA256SUMS"
            SUMS_FILE="$TMP_DIR/SHA256SUMS"
        fi
    else
        step "usar el SHA256SUMS local $SUMS (se omite la descarga)"
        SUMS_FILE="$SUMS"
    fi
}

verify_binary() {
    step "verificar el SHA-256 del binario contra SHA256SUMS"
    note "comparar la suma de $STAGED_BINARY con la línea $ASSET de $SUMS_FILE"
    if [ "$DRY_RUN" -eq 1 ]; then
        note "la verificación se ejecuta antes de instalar nada"
        return
    fi
    verify_checksum "$STAGED_BINARY" "$ASSET" "$SUMS_FILE"
}

run_direct() {
    local command="$1"
    cmd "$command"
    if [ "$DRY_RUN" -eq 1 ]; then
        return
    fi
    sh -c "$command" || die "falló el paso «$command»"
}

run_root() {
    local command="$1"
    if [ "$STAGED" -eq 1 ]; then
        run_direct "$command"
        return
    fi
    if [ -n "$ESCALATION" ]; then
        cmd "$ESCALATION $command"
    else
        cmd "$command"
    fi
    ROOT_SCRIPT="${ROOT_SCRIPT}${command}"$'\n'
}

install_system_files() {
    step "instalar el binario en $BIN_PATH"
    local rules_source module_source
    if [ "$DRY_RUN" -eq 0 ]; then
        ensure_tmp
        rules_content >"$TMP_DIR/$RULES_NAME"
        module_content >"$TMP_DIR/$MODULE_NAME"
        rules_source="$TMP_DIR/$RULES_NAME"
        module_source="$TMP_DIR/$MODULE_NAME"
    else
        rules_source="$(simulated_tmp)/$RULES_NAME"
        module_source="$(simulated_tmp)/$MODULE_NAME"
    fi
    run_root "install -D -m 0755 $(quote "$STAGED_BINARY") $(quote "$BIN_PATH")"
    step "instalar la regla udev en $RULES_PATH"
    run_root "install -D -m 0644 $(quote "$rules_source") $(quote "$RULES_PATH")"
    step "instalar el módulo en $MODULE_PATH"
    run_root "install -D -m 0644 $(quote "$module_source") $(quote "$MODULE_PATH")"
}

load_and_reload() {
    step "cargar el módulo uinput y recargar udev"
    if [ "$STAGED" -eq 1 ]; then
        note "omitido: instalación escalonada, no se toca el sistema"
        return
    fi
    if command -v modprobe >/dev/null 2>&1; then
        run_root "modprobe uinput"
    else
        note "sin modprobe: el módulo lo cargará el arranque o el kernel ya lo tiene"
    fi
    run_root "udevadm control --reload-rules"
    run_root "udevadm trigger --name-match=uinput"
}

# El bloque del cortafuegos se ejecuta dentro del único `sh -c` con privilegios,
# porque la decisión de si hay un cortafuegos activo solo la puede tomar root:
# «ufw status» contesta «ERROR: You need to be root to run this script» a
# cualquier otro usuario, y /etc/ufw/user.rules suele estar a 0640. El bloque no
# instala nada: pregunta, y solo si la respuesta es «hay uno activo» añade una
# regla para el puerto de Mando.
#
# Las dos preguntas son idempotentes: si la regla ya está, no se añade otra. Lo
# que aun así se vuelve a escribir es el resultado, en $FIREWALL_RESULT, para que
# el resumen final diga exactamente qué ha pasado y con qué puerto. Un fallo del
# cortafuegos no tumba la instalación —el servidor y el panel siguen funcionando en
# localhost—: se informa con su comando y se sigue.
firewall_script() {
    local result
    result="$(quote "$FIREWALL_RESULT")"
    # Tres respuestas, no dos: un ufw o un firewalld que no contesta no es un
    # cortafuegos ausente. Decir «sin cortafuegos activo» cuando el programa no
    # llegó a ejecutarse (o murió antes de imprimir) promete un puerto que nadie
    # miró, que es la mentira silenciosa que este paso existe para cerrar; el
    # diagnóstico de `mando doctor` ya tiene ese tercer estado. Solo «Status:
    # inactive» y «not running» son la ausencia observada. La pregunta se hace
    # una vez y se lee de la respuesta guardada: no hay dos ejecuciones que
    # puedan contestar cosas distintas.
    cat <<MANDO_FIREWALL
note_firewall() { printf '%s\n' "\$1" >> $result || true; }
if command -v ufw >/dev/null 2>&1; then
    ufw_answer="\$(ufw status 2>/dev/null || true)"
    if printf '%s\n' "\$ufw_answer" | grep -q '^Status: active'; then
        if printf '%s\n' "\$ufw_answer" | grep -Eq '^($SERVE_PORT|$SERVE_PORT/tcp)[[:space:]]+(ALLOW|LIMIT)([[:space:]]|\$)'; then
            note_firewall "ufw ya permitía el puerto $SERVE_PORT/tcp: no se ha añadido ninguna regla"
        elif ufw allow $SERVE_PORT/tcp >/dev/null 2>&1; then
            note_firewall "ufw permite ahora el puerto $SERVE_PORT/tcp (regla nueva)"
        else
            note_firewall "no se pudo añadir la regla en ufw: ejecuta «sudo ufw allow $SERVE_PORT/tcp» cuando puedas"
        fi
    elif printf '%s\n' "\$ufw_answer" | grep -q '^Status: inactive'; then
        note_firewall "sin cortafuegos activo: el puerto $SERVE_PORT no necesita permiso"
    else
        note_firewall "no se pudo comprobar si ufw tiene un cortafuegos activo: no ha contestado; si el móvil no conecta, ejecuta «sudo ufw allow $SERVE_PORT/tcp»"
    fi
elif command -v firewall-cmd >/dev/null 2>&1; then
    firewalld_state="\$(firewall-cmd --state 2>/dev/null || true)"
    if [ "\$firewalld_state" = "running" ]; then
        if firewall-cmd --query-port=$SERVE_PORT/tcp >/dev/null 2>&1; then
            note_firewall "firewalld ya permitía el puerto $SERVE_PORT/tcp: no se ha añadido ninguna regla"
        elif firewall-cmd --permanent --add-port=$SERVE_PORT/tcp >/dev/null 2>&1 && firewall-cmd --reload >/dev/null 2>&1; then
            note_firewall "firewalld permite ahora el puerto $SERVE_PORT/tcp, en la zona por defecto y de forma permanente"
        else
            note_firewall "no se pudo añadir la regla en firewalld: ejecuta «sudo firewall-cmd --permanent --add-port=$SERVE_PORT/tcp && sudo firewall-cmd --reload» cuando puedas"
        fi
    elif [ "\$firewalld_state" = "not running" ]; then
        note_firewall "sin cortafuegos activo: el puerto $SERVE_PORT no necesita permiso"
    else
        note_firewall "no se pudo comprobar si firewalld tiene un cortafuegos activo: no ha contestado; si el móvil no conecta, ejecuta «sudo firewall-cmd --permanent --add-port=$SERVE_PORT/tcp && sudo firewall-cmd --reload»"
    fi
else
    note_firewall "sin cortafuegos activo: el puerto $SERVE_PORT no necesita permiso"
fi
MANDO_FIREWALL
}

open_firewall() {
    step "permitir el puerto $SERVE_PORT en el cortafuegos, si hay uno activo"
    if [ "$STAGED" -eq 1 ]; then
        note "omitido: instalación escalonada, no se toca el sistema"
        FIREWALL_NOTE="staged"
        return
    fi
    if [ -n "${MANDO_PORT:-}" ] && [ "${MANDO_PORT}" != "$SERVE_PORT" ]; then
        warn "«MANDO_PORT» dice $MANDO_PORT, pero el servidor que instala este script escucha en $SERVE_PORT: se abre $SERVE_PORT; si sirves en $MANDO_PORT, ábrelo tú"
    fi
    # Sin ninguno de los dos instalado no hay nada que preguntar y no se pide
    # ninguna contraseña: el puerto no lo filtra nadie.
    if ! command -v ufw >/dev/null 2>&1 && ! command -v firewall-cmd >/dev/null 2>&1; then
        say "   no hay ufw ni firewalld instalados: el puerto $SERVE_PORT no necesita permiso"
        FIREWALL_NOTE="none"
        return
    fi
    if [ "$DRY_RUN" -eq 1 ]; then
        FIREWALL_RESULT="$(simulated_tmp)/cortafuegos"
    else
        ensure_tmp
        FIREWALL_RESULT="$TMP_DIR/cortafuegos"
    fi
    run_root "$(firewall_script)"
}

apply_root() {
    if [ "$STAGED" -eq 1 ] || [ "$DRY_RUN" -eq 1 ] || [ -z "$ROOT_SCRIPT" ]; then
        return
    fi
    step "aplicar los pasos que necesitan privilegios (una sola solicitud)"
    [ -n "$ESCALATION" ] ||
        die "no se encontró «pkexec» ni «sudo»: sin uno de los dos no se pueden aplicar los pasos que necesitan privilegios"
    say "Se pedirá autorización una vez con «$ESCALATION»."
    "$ESCALATION" sh -c "set -e
$ROOT_SCRIPT" || die "un paso con privilegios falló: la instalación no se ha completado (el mensaje está arriba)"
}

write_file() {
    local target="$1"
    local content="$2"
    local current=""
    local parent
    if [ -f "$target" ]; then
        current="$(cat "$target")"
    fi
    if [ "$current" = "$content" ]; then
        say "   sin cambios: $target"
        return
    fi
    parent="$(dirname "$target")"
    mkdir -p "$parent"
    printf '%s\n' "$content" >"$target.mando-tmp"
    mv -f -- "$target.mando-tmp" "$target"
    chmod 0644 "$target"
    say "   escrito: $target"
}

install_autostart() {
    step "instalar la entrada de autostart en $AUTOSTART_PATH"
    cmd "escribir $AUTOSTART_PATH"
    if [ "$PANEL_STATE" = "enabled" ]; then
        note "arranca con «--no-tray»: la barra ya dibuja el casco con el panel, y dos iconos con medio menú cada uno se leen como una bandeja rota"
    fi
    if [ "$DRY_RUN" -eq 0 ]; then
        write_file "$AUTOSTART_PATH" "$(autostart_content)"
    fi
}

# --- El panel de la barra de Omarchy -----------------------------------------
#
# Mando tiene dos caras posibles en la barra: el plugin de Quickshell
# (`packaging/omarchy-plugin/mando-panel`, que dibuja el casco y abre los mandos)
# y el icono de bandeja del servidor. Con las dos puestas la barra enseña dos
# cascos, y cada uno responde a un botón distinto: eso es lo que se leía como una
# bandeja rota.
#
# **La decisión de un solo icono vive aquí, y se escribe en el `Exec` del
# autostart.** Este script es el único sitio que sabe las dos cosas que la
# deciden: si hay Omarchy (su directorio de plugins y su comando) y si la shell
# ha aceptado el plugin. Un servidor que mirase si el enlace existe apagaría la
# bandeja en la máquina donde la shell rechazó el plugin —o donde el enlace
# quedó de una instalación anterior— y esa máquina se quedaría sin ningún icono,
# que es peor que dos. Y el panel no puede decidirlo: es un cliente de un
# servidor que ya está en marcha cuando el panel carga, así que cuando el
# servidor elige si dibuja su icono el panel todavía no ha dicho nada. El
# resultado es un fichero que el usuario puede leer y editar, y `--no-tray`
# sigue siendo la anulación explícita que era.
#
# El plugin viaja de dos formas, y la diferencia importa. En el árbol está en
# `packaging/omarchy-plugin/mando-panel`, al lado de este script, y se enlaza: el
# enlace es lo que lo mantiene en paso con la copia que se está editando, y guardar
# un fichero del plugin lo recarga en la barra. Pero el instalador publicado es un
# solo fichero y no puede llevar dentro una carpeta de QML, Python y JSON, así que
# el release publica el plugin como su propio activo (`mando-panel.tar.gz`). Cuando
# el plugin no está al lado, se descarga **del release que se está instalando**, se
# verifica contra el mismo `SHA256SUMS` que el binario y se descomprime en una copia
# que sobrevive al instalador: el directorio temporal se borra al salir, y un
# enlace a lo que ya no existe deja la barra con un plugin roto.

# Dónde se queda esa copia. Es la misma ruta en cada instalación para que una
# actualización no acumule versiones; `mando uninstall` borra el enlace y no la
# copia, que es dato del programa instalado y no del usuario.
data_home() {
    printf '%s' "${XDG_DATA_HOME:-$HOME/.local/share}"
}

panel_home() {
    if [ "$STAGED" -eq 1 ]; then
        printf '%s/share/mando' "$PREFIX"
    else
        printf '%s/mando' "$(data_home)"
    fi
}

# El plugin que hay que instalar: el que indique el entorno, el que está al lado de
# este script, o el del release. Devuelve 1 —con `PANEL_STATE` y una frase ya
# puestas— cuando no hay ninguno, y en ese caso la bandeja se queda.
resolve_panel_payload() {
    PANEL_PAYLOAD_DIR=""
    if [ -n "${MANDO_PANEL_SOURCE:-}" ]; then
        if [ -d "$MANDO_PANEL_SOURCE" ]; then
            PANEL_PAYLOAD_DIR="$MANDO_PANEL_SOURCE"
            return 0
        fi
        PANEL_STATE="no-payload"
        say "   Omarchy sí está, pero la carpeta que indica «MANDO_PANEL_SOURCE» no existe ($MANDO_PANEL_SOURCE): no se instala nada del panel y el icono de la bandeja se queda."
        warn "quita «MANDO_PANEL_SOURCE» para que el panel se descargue del release, o apunta la variable a una copia del plugin"
        return 1
    fi
    local beside
    beside="$(cd -- "$(dirname -- "${BASH_SOURCE[0]:-$0}")" && pwd)/$PANEL_PAYLOAD"
    if [ -d "$beside" ]; then
        PANEL_PAYLOAD_DIR="$beside"
        return 0
    fi
    staged_panel_from_release
}

# El activo del release: descarga, verificación y descompresión en la copia que
# sobrevive al instalador. Un activo que falta, o que no cuadra con su suma, no es
# un fallo de la instalación: es un panel que no se instala, dicho en una frase y
# con la bandeja como único icono. Lo que no pasa nunca es instalar algo sin
# verificar, ni pedirle a la shell que cargue lo que no llegó a verificarse.
staged_panel_from_release() {
    local base="$RELEASE_BASE/$VERSION"
    local artifact extracted target expected actual
    target="$(panel_home)/$PANEL_NAME"
    step "descargar el panel de la barra ($PANEL_ASSET) del release $VERSION y verificarlo"
    artifact="$(simulated_tmp)/$PANEL_ASSET"
    cmd "curl -fsSL -o $(quote "$artifact") $base/$PANEL_ASSET"
    if [ "$DRY_RUN" -eq 1 ]; then
        note "se comprueba su SHA-256 contra SHA256SUMS antes de descomprimir nada"
        cmd "tar -xzf $(quote "$artifact") -C $(quote "$(simulated_tmp)/panel")"
        cmd "cp -R $(quote "$(simulated_tmp)/panel/$PANEL_NAME/.") $(quote "$target/")"
        PANEL_PAYLOAD_DIR="$target"
        return 0
    fi
    ensure_tmp
    artifact="$TMP_DIR/$PANEL_ASSET"
    if ! download "$base/$PANEL_ASSET" "$artifact"; then
        PANEL_STATE="no-artifact"
        say "   el release $VERSION no trae $PANEL_ASSET o no se pudo descargar: no se instala nada del panel y el icono de la bandeja se queda."
        return 1
    fi
    if ! expected="$(expected_checksum "$PANEL_ASSET" "$SUMS_FILE")"; then
        PANEL_STATE="no-artifact"
        say "   $SUMS_FILE no nombra $PANEL_ASSET, así que no hay con qué verificarlo: no se instala nada del panel y el icono de la bandeja se queda."
        return 1
    fi
    actual="$(sha256_of "$artifact")"
    if [ "$expected" != "$actual" ]; then
        PANEL_STATE="bad-checksum"
        say "   el SHA-256 de $PANEL_ASSET no coincide con el del release (esperado $expected, obtenido $actual): el archivo está corrupto o manipulado, y nada del panel se instala sin verificar; el icono de la bandeja se queda."
        return 1
    fi
    say "SHA-256 correcto: $PANEL_ASSET ($actual)"
    extracted="$TMP_DIR/panel"
    mkdir -p -- "$extracted"
    if ! tar -xzf "$artifact" -C "$extracted" || [ ! -f "$extracted/$PANEL_NAME/manifest.json" ]; then
        PANEL_STATE="no-artifact"
        say "   $PANEL_ASSET no trae el plugin dentro (le falta $PANEL_NAME/manifest.json): no se instala nada del panel y el icono de la bandeja se queda."
        return 1
    fi
    mkdir -p -- "$target"
    cp -R -- "$extracted/$PANEL_NAME/." "$target/"
    say "   descomprimido en $target"
    PANEL_PAYLOAD_DIR="$target"
}

install_panel() {
    step "instalar el panel de la barra de Omarchy, si este equipo tiene Omarchy"
    local plugins payload
    plugins="$(omarchy_plugins_directory)"
    PANEL_STATE="absent"
    # Las dos mitades, no una: el comando puede estar instalado sin el escritorio
    # (o al revés), y enlazar un plugin en una shell que no está no instala nada.
    if [ ! -d "$plugins" ] || ! command -v omarchy >/dev/null 2>&1; then
        say "   no hay Omarchy en este equipo (su directorio de plugins y el comando «omarchy»): no se instala el panel de la barra; el servidor y su bandeja funcionan igual."
        return
    fi
    # Resolver el plugin después de saber que hay Omarchy, no antes: en un equipo
    # sin la shell no se descarga nada de esto, porque nadie lo va a usar.
    if ! resolve_panel_payload; then
        return
    fi
    payload="$PANEL_PAYLOAD_DIR"
    [ "$STAGED" -eq 1 ] &&
        note "instalación escalonada: el enlace se escribe bajo $PREFIX y no en tu home; la activación sí se le pide a tu shell, que es lo que hace una instalación de verdad"
    cmd "ln -sfn $(quote "$payload") $(quote "$PANEL_PATH")"
    if [ "$DRY_RUN" -eq 0 ]; then
        mkdir -p -- "$(dirname -- "$PANEL_PATH")"
        if ! ln -sfn -- "$payload" "$PANEL_PATH"; then
            PANEL_STATE="not-linked"
            warn "no se pudo enlazar el panel en $PANEL_PATH: la barra no lo verá y el icono de la bandeja se queda"
            return
        fi
        say "   enlazado: $PANEL_PATH -> $payload"
    fi
    if command -v omarchy-shell >/dev/null 2>&1; then
        cmd "omarchy-shell shell rescanPlugins"
        if [ "$DRY_RUN" -eq 0 ] && ! omarchy-shell shell rescanPlugins >/dev/null 2>&1; then
            warn "«omarchy-shell shell rescanPlugins» falló: el enlace está hecho y la shell lo verá al recargar sus plugins"
        fi
    fi
    cmd "omarchy plugin enable $PANEL_ID --before omarchy.clock"
    if [ "$DRY_RUN" -eq 1 ]; then
        PANEL_STATE="enabled"
        note "si la shell acepta la activación, el autostart arrancará el servidor con «--no-tray»: un solo icono en la barra"
        return
    fi
    if omarchy plugin enable "$PANEL_ID" --before omarchy.clock; then
        PANEL_STATE="enabled"
        say "   el casco de la barra sustituye al icono de la bandeja: un solo Mando."
    else
        # Un panel que la shell no ha cargado no puede ser el único icono.
        PANEL_STATE="refused"
        warn "Omarchy no ha aceptado «omarchy plugin enable $PANEL_ID»: el panel queda enlazado pero sin activar, así que el icono de la bandeja se queda encendido y no te quedas sin ninguno de los dos. Actívalo cuando puedas con «omarchy plugin enable $PANEL_ID»"
    fi
}

panel_summary() {
    case "$PANEL_STATE" in
        enabled)
            say "Panel de la barra: instalado y activo en Omarchy; la entrada de autostart arranca el servidor con «--no-tray», así que la barra lleva un solo icono de Mando, el casco del panel."
            ;;
        refused)
            say "Panel de la barra: enlazado, pero Omarchy no lo activó; el icono de la bandeja se queda para que no te quedes sin ninguno. Actívalo con «omarchy plugin enable $PANEL_ID»."
            ;;
        no-payload)
            say "Panel de la barra: no instalado, porque la carpeta que indica «MANDO_PANEL_SOURCE» no existe; quita la variable para que el panel se descargue del release."
            ;;
        no-artifact)
            say "Panel de la barra: no instalado, porque el release $VERSION no trae $PANEL_ASSET o no se pudo descargar; el icono de la bandeja sigue siendo el único icono de Mando."
            ;;
        bad-checksum)
            say "Panel de la barra: no instalado, porque el SHA-256 de $PANEL_ASSET no coincide con el del release: nada del panel se instala sin verificar y el icono de la bandeja sigue siendo el único icono de Mando."
            ;;
        not-linked)
            say "Panel de la barra: no se pudo enlazar; el icono de la bandeja se queda."
            ;;
        *)
            say "Panel de la barra: no instalado, porque este equipo no tiene Omarchy; el servidor y su bandeja funcionan sin él."
            ;;
    esac
}

run_probe() {
    step "comprobar que se puede crear un mando real (mando doctor --probe-pad)"
    cmd "$BIN_PATH doctor --probe-pad"
    if [ "$DRY_RUN" -eq 1 ]; then
        note "la prueba funcional se ejecuta al final y bloquea la instalación si falla"
        return
    fi
    if ! "$BIN_PATH" doctor --probe-pad; then
        die "la prueba funcional del mando NO ha pasado: la instalación no se puede dar por buena y no se ha registrado el autostart. El diagnóstico en español está justo arriba."
    fi
    say "Prueba funcional superada."
}

summary() {
    step "terminado"
    if [ "$DRY_RUN" -eq 1 ]; then
        say "Simulación completada: al ejecutarlo de verdad, Mando $VERSION quedará en $BIN_PATH."
        return
    fi
    say "Mando $VERSION está instalado en $BIN_PATH."
    say "Abre http://localhost:$SERVE_PORT/ en el PC y conecta el móvil con la IP o el QR del panel admin."
    if [ "$STAGED" -eq 1 ]; then
        say "Modo escalonado: no se ha registrado ninguna entrada de autostart, así que el servidor no arrancará solo; nada se ha escrito fuera de $PREFIX."
    else
        say "El servidor arranca al entrar en el escritorio por la entrada XDG de autostart, sin root, y solo por ella: no se instala ninguna unidad de systemd, así que no puede arrancar dos veces."
    fi
    say "Tu configuración de ~/.config/mando no se ha tocado."
    if [ "$STAGED" -eq 1 ]; then
        say "Para deshacerlo: mando uninstall --prefix $(quote "$PREFIX") (borra esas rutas bajo el prefijo y no toca nada más)."
    else
        say "Para deshacerlo: mando uninstall (borra el binario, la regla de udev, el fichero del módulo, la entrada de autostart y el enlace del panel; tu configuración se conserva salvo que añadas --purge)."
    fi
    panel_summary
    firewall_summary
}

# Lo que el resumen dice del cortafuegos es lo que el bloque con privilegios
# escribió, no lo que se planeó: si la regla ya estaba, se lee que ya estaba.
firewall_summary() {
    case "$FIREWALL_NOTE" in
        staged)
            say "Cortafuegos: no se ha tocado (instalación escalonada)."
            ;;
        none)
            say "Cortafuegos: este equipo no tiene ufw ni firewalld; el puerto $SERVE_PORT no necesita permiso."
            ;;
        *)
            if [ -s "$FIREWALL_RESULT" ]; then
                while IFS= read -r line; do
                    say "Cortafuegos: $line"
                done <"$FIREWALL_RESULT"
            else
                say "Cortafuegos: revisado, y el puerto $SERVE_PORT queda permitido si había uno activo (el detalle está arriba)."
            fi
            ;;
    esac
}

main() {
    parse_args "$@"
    refuse_root
    check_release_repository
    check_platform
    resolve_version
    choose_paths
    check_prerequisites
    banner
    step "comprobar la plataforma (Linux x86_64)"
    note "este equipo cumple los requisitos"
    acquire_binary
    verify_binary
    install_system_files
    load_and_reload
    open_firewall
    apply_root
    run_probe
    install_panel
    install_autostart
    summary
}

# `bash install.sh` instala; cargarlo con `source` solo define las funciones, que
# es como el test del cortafuegos llama a `open_firewall` sin instalar nada.
if [ "${BASH_SOURCE[0]:-$0}" = "$0" ]; then
    main "$@"
fi
