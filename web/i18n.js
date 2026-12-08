// The product's one dictionary.
//
// Two locales: `es-ES` is the product's voice and the words the user wrote, and
// `en` is a faithful translation of the same sentences — never a rewrite. Every
// user-facing string of `admin.html`, `layout-builder.js`, the preview component
// and the touch app goes through this module, either as a `data-i18n*` attribute
// the markup carries or as a `t('key')` call the script makes. A key that is
// missing in one column falls back to `es-ES`, so a half-written locale shows
// Spanish instead of a bare identifier.
//
// The phone app (`index.html`, `mando-gamepad.js` and the rest of the touch
// frontend) carries the `phone.*` keys and nothing else: the words it shows are
// its connection state. It does not own a second dictionary and it does not
// translate anything the server says — the sentences the *server* produces, a
// route's `error` or a card's `notice`, are written in Rust
// (`mando-server::messages`) and painted here exactly as they arrive.
//
// Both pages read the language from the same place: the `language` the server
// stores, served by `/api/settings`. The panel writes it; the phone only reads it.
//
// The shape is deliberately plain — one key per line, four spaces in — so the file
// can be reviewed by a person and read by the suite, which asserts that both
// columns carry exactly the same keys.

/** Locale used when the server has none stored, and the fallback for a missing key. */
export const DEFAULT_LOCALE = 'es-ES'

/** The locales this dictionary speaks, in the order the settings modal offers them. */
export const LOCALES = ['es-ES', 'en']

const DICTIONARY = {
  'es-ES': {
    'header.demo': 'Demo',
    'header.demoTitle': 'Abrir la demo del juego en una pestaña nueva',
    'header.add': 'Añadir',
    'header.addAria': 'Añadir un dispositivo',
    'header.settings': 'Ajustes de Mando',
    'header.source': 'Abrir el repositorio de Mando en GitHub en una pestaña nueva',
    'header.sourceTitle': 'Abrir el repositorio del proyecto',
    'header.sourceLabel': 'GitHub',
    'status.connecting': 'Conectando...',
    'status.online': 'En línea',
    'status.offline': 'Sin conexión',
    'status.devices': 'Dispositivos',
    'common.address': 'Dirección',
    'common.close': 'Cerrar',
    'empty.title': 'Ningún dispositivo conectado.',
    'empty.offline': 'Sin conexión con el servidor. Reintentando...',
    'connect.title': 'Conectar un dispositivo',
    'connect.body': 'Abre esta dirección en el navegador del dispositivo.',
    'connect.loading': 'Cargando QR...',
    'connect.qrAlt': 'Código QR',
    'connect.copy': 'Copiar',
    'connect.recommended': 'Recomendada para dispositivos',
    'connect.alternative': 'Alternativa (mDNS)',
    'connect.unreachable': 'No se pudo consultar el servidor.',
    'connect.note': '<code>mando.local</code> también funciona si el dispositivo tiene un resolvedor Bonjour.',
    'device.platform': 'Plataforma',
    'device.pending': 'El dispositivo aún no ha enviado sus datos.',
    'device.info': 'Información del dispositivo',
    'device.infoTitle': 'Qué sabemos de este dispositivo',
    'card.padNumber': 'Mando {number}',
    'card.sound': 'Sonido al pulsar los botones',
    'card.soundHint': 'Activar o desactivar el sonido al pulsar los botones',
    'card.vibration': 'Vibración al pulsar los botones',
    'card.vibrationHint': 'Activar o desactivar la vibración al pulsar los botones',
    'card.layout': 'Elegir la disposición de los botones',
    'card.settingFailed': 'No se pudo actualizar el ajuste',
    'settings.title': 'Ajustes',
    'settings.body': 'Los valores que recibe un mando nuevo. Un mando que ya eligió lo suyo lo conserva.',
    'settings.language': 'Idioma',
    'settings.layout': 'Disposición por defecto',
    'settings.layoutHint': 'La disposición que recibe un mando nuevo',
    'settings.version': 'Versión {version}',
    'settings.firewall': 'Cortafuegos',
    'settings.firewallAllowed': 'Permitido',
    'settings.firewallBlocked': 'Bloqueado',
    'settings.firewallNone': 'Sin cortafuegos',
    'settings.firewallUnknown': 'Sin comprobar',
    'settings.firewallAllowedHint': 'El cortafuegos deja entrar a los móviles por el puerto {port}.',
    'settings.firewallBlockedHint': 'Los móviles no pueden llegar al puerto {port} hasta que lo permitas.',
    'settings.firewallNoneHint': 'Este equipo no tiene un cortafuegos activo: el puerto {port} no necesita permiso.',
    'settings.firewallUnknownHint': 'No se pudo leer la configuración de {firewall} sin privilegios: el puerto {port} puede estar cerrado.',
    'settings.firewallFix': 'Ejecútalo en el PC, o «mando doctor --fix-firewall»:',
    'settings.firewallCopy': 'Copiar',
    'settings.firewallCopied': 'Copiado',
    'settings.firewallPanelNote': 'El panel no pide privilegios: el comando lo ejecutas tú.',
    'settings.firewallFailed': 'No se pudo consultar el cortafuegos.',
    'settings.diagnostics': 'Diagnóstico',
    'settings.diagnosticsCopy': 'Copiar informe',
    'settings.diagnosticsCopied': 'Copiado',
    'settings.diagnosticsRunning': 'Comprobando el equipo...',
    'settings.diagnosticsReady': 'Sin nada bloqueante: Mando puede ejecutarse en este equipo.',
    'settings.diagnosticsBlocking': 'Hay comprobaciones bloqueantes: cada frase dice el comando que lo resuelve.',
    'settings.diagnosticsFailed': 'No se pudo completar la comprobación.',
    'settings.diagnosticsNote': 'Son las mismas comprobaciones que hace <code>mando doctor</code>. El panel solo lee: el comando lo ejecutas tú en el PC.',
    'settings.reset': 'Restablecer',
    'settings.resetBody': 'Dos acciones distintas, y ninguna se puede deshacer desde el panel.',
    'settings.forget': 'Olvidar los dispositivos',
    'settings.forgetConfirm': 'Se olvidarán los dispositivos recordados ({count}): su nombre y el layout que eligieron. El resto de ajustes no cambia. No se puede deshacer.',
    'settings.forgetDone': 'Olvidados {count} dispositivos. Los mandos conectados siguen como están y el resto de ajustes no ha cambiado.',
    'settings.factory': 'Volver a los valores de fábrica',
    'settings.factoryConfirm': 'Se olvidarán los dispositivos recordados ({count}) y volverán el idioma, el sonido, la vibración y el layout por defecto. Los layouts que hayas creado no se tocan. No se puede deshacer.',
    'settings.factoryDone': 'Valores de fábrica restaurados y {count} dispositivos olvidados. Los layouts que hayas creado siguen ahí.',
    'settings.resetFailed': 'No se pudo completar el restablecimiento.',
    'diagnostics.ok': 'Correcto',
    'diagnostics.warn': 'Aviso',
    'diagnostics.fail': 'Fallo',
    'language.es': 'Español (España)',
    'language.en': 'English',
    'builder.title': 'Editor de layouts',
    'builder.import': 'Importar',
    'builder.export': 'Exportar',
    'builder.name': 'Nombre:',
    'builder.namePlaceholder': 'Mi Layout',
    'builder.layouts': 'Layouts',
    'builder.new': '+ Nuevo layout',
    'builder.cancel': 'Cancelar',
    'builder.save': 'Guardar',
    'builder.use': 'Usar en este mando',
    'builder.inUse': 'En uso',
    'builder.editing': 'Editando',
    'builder.empty': 'No hay layouts guardados.',
    'builder.deleteArea': 'Borrar esta área',
    'builder.loadFailed': 'No se pudo cargar el layout',
    'builder.useFailed': 'No se pudo usar el layout',
    'builder.badJson': 'JSON inválido',
    'builder.saveError': 'Error: {message}',
    'builder.unknownError': 'desconocido',
    'control.dpad': 'D-Pad',
    'control.abxy': 'ABXY',
    'control.aPlusB': 'A+B',
    'control.abx': 'ABX',
    'control.buttonA': 'Botón A',
    'control.buttonB': 'Botón B',
    'control.buttonX': 'Botón X',
    'control.buttonY': 'Botón Y',
    'control.triggerLeft': 'Gatillo Izquierdo',
    'control.bumperLeft': 'Hombro Izquierdo',
    'control.bumperRight': 'Hombro Derecho',
    'control.triggerRight': 'Gatillo Derecho',
    'control.stickLeftPress': 'Pulsar Joystick Izquierdo',
    'control.stickRightPress': 'Pulsar Joystick Derecho',
    'control.select': 'SELECT',
    'control.start': 'START',
    'control.stickLeft': 'Joystick Izquierdo',
    'control.stickRight': 'Joystick Derecho',
    'preview.loadFailed': 'No se pudo cargar la vista previa.',
    // The touch app. Four sentences, and the only text it ever puts on screen.
    'phone.connecting': 'Conectando...',
    'phone.connected': 'Conectado',
    'phone.disconnected': 'Desconectado. Reconectando...',
    'phone.error': 'Error de conexión'
  },
  'en': {
    'header.demo': 'Demo',
    'header.demoTitle': 'Open the demo game in a new tab',
    'header.add': 'Add',
    'header.addAria': 'Add a device',
    'header.settings': 'Mando settings',
    'header.source': 'Open the Mando repository on GitHub in a new tab',
    'header.sourceTitle': 'Open the project repository',
    'header.sourceLabel': 'GitHub',
    'status.connecting': 'Connecting...',
    'status.online': 'Online',
    'status.offline': 'Offline',
    'status.devices': 'Devices',
    'common.address': 'Address',
    'common.close': 'Close',
    'empty.title': 'No device connected.',
    'empty.offline': 'Cannot reach the server. Retrying...',
    'connect.title': 'Connect a device',
    'connect.body': 'Open this address in the device browser.',
    'connect.loading': 'Loading QR...',
    'connect.qrAlt': 'QR code',
    'connect.copy': 'Copy',
    'connect.recommended': 'Recommended for devices',
    'connect.alternative': 'Alternative (mDNS)',
    'connect.unreachable': 'The server could not be reached.',
    'connect.note': '<code>mando.local</code> also works if the device has a Bonjour resolver.',
    'device.platform': 'Platform',
    'device.pending': 'The device has not reported itself yet.',
    'device.info': 'Device information',
    'device.infoTitle': 'What we know about this device',
    'card.padNumber': 'Pad {number}',
    'card.sound': 'Sound when pressing the buttons',
    'card.soundHint': 'Turn the sound on or off when pressing the buttons',
    'card.vibration': 'Vibration when pressing the buttons',
    'card.vibrationHint': 'Turn the vibration on or off when pressing the buttons',
    'card.layout': 'Choose the button layout',
    'card.settingFailed': 'The setting could not be updated',
    'settings.title': 'Settings',
    'settings.body': 'The values a new pad receives. A pad that already chose its own keeps them.',
    'settings.language': 'Language',
    'settings.layout': 'Default layout',
    'settings.layoutHint': 'The layout a new pad receives',
    'settings.version': 'Version {version}',
    'settings.firewall': 'Firewall',
    'settings.firewallAllowed': 'Allowed',
    'settings.firewallBlocked': 'Blocked',
    'settings.firewallNone': 'No firewall',
    'settings.firewallUnknown': 'Not checked',
    'settings.firewallAllowedHint': 'The firewall lets phones in on port {port}.',
    'settings.firewallBlockedHint': 'Phones cannot reach port {port} until you allow it.',
    'settings.firewallNoneHint': 'This machine has no active firewall: port {port} needs no permission.',
    'settings.firewallUnknownHint': 'The {firewall} rules could not be read without privileges: port {port} may be closed.',
    'settings.firewallFix': 'Run it on the PC, or «mando doctor --fix-firewall»:',
    'settings.firewallCopy': 'Copy',
    'settings.firewallCopied': 'Copied',
    'settings.firewallPanelNote': 'The panel asks for no privileges: you run the command.',
    'settings.firewallFailed': 'The firewall could not be checked.',
    'settings.diagnostics': 'Diagnosis',
    'settings.diagnosticsCopy': 'Copy report',
    'settings.diagnosticsCopied': 'Copied',
    'settings.diagnosticsRunning': 'Checking this machine...',
    'settings.diagnosticsReady': 'Nothing blocking: Mando can run on this machine.',
    'settings.diagnosticsBlocking': 'Some checks are blocking: each sentence names the command that fixes it.',
    'settings.diagnosticsFailed': 'The check could not be completed.',
    'settings.diagnosticsNote': 'These are the same checks <code>mando doctor</code> runs. The panel only reads: you run the command on the PC.',
    'settings.reset': 'Reset',
    'settings.resetBody': 'Two different actions, and neither can be undone from the panel.',
    'settings.forget': 'Forget the devices',
    'settings.forgetConfirm': 'The remembered devices ({count}) will be forgotten: their name and the layout they chose. The other settings stay. This cannot be undone.',
    'settings.forgetDone': '{count} devices forgotten. Connected pads keep what they hold and the other settings did not change.',
    'settings.factory': 'Back to factory values',
    'settings.factoryConfirm': 'The remembered devices ({count}) will be forgotten and the language, sound, vibration and default layout go back to a fresh install. Layouts you created are not touched. This cannot be undone.',
    'settings.factoryDone': 'Factory values restored and {count} devices forgotten. The layouts you created are still there.',
    'settings.resetFailed': 'The reset could not be completed.',
    'diagnostics.ok': 'OK',
    'diagnostics.warn': 'Warning',
    'diagnostics.fail': 'Failure',
    'language.es': 'Español (España)',
    'language.en': 'English',
    'builder.title': 'Layout editor',
    'builder.import': 'Import',
    'builder.export': 'Export',
    'builder.name': 'Name:',
    'builder.namePlaceholder': 'My Layout',
    'builder.layouts': 'Layouts',
    'builder.new': '+ New layout',
    'builder.cancel': 'Cancel',
    'builder.save': 'Save',
    'builder.use': 'Use on this pad',
    'builder.inUse': 'In use',
    'builder.editing': 'Editing',
    'builder.empty': 'No saved layouts.',
    'builder.deleteArea': 'Delete this area',
    'builder.loadFailed': 'The layout could not be loaded',
    'builder.useFailed': 'The layout could not be used',
    'builder.badJson': 'Invalid JSON',
    'builder.saveError': 'Error: {message}',
    'builder.unknownError': 'unknown',
    'control.dpad': 'D-Pad',
    'control.abxy': 'ABXY',
    'control.aPlusB': 'A+B',
    'control.abx': 'ABX',
    'control.buttonA': 'A button',
    'control.buttonB': 'B button',
    'control.buttonX': 'X button',
    'control.buttonY': 'Y button',
    'control.triggerLeft': 'Left trigger',
    'control.bumperLeft': 'Left bumper',
    'control.bumperRight': 'Right bumper',
    'control.triggerRight': 'Right trigger',
    'control.stickLeftPress': 'Press left stick',
    'control.stickRightPress': 'Press right stick',
    'control.select': 'SELECT',
    'control.start': 'START',
    'control.stickLeft': 'Left stick',
    'control.stickRight': 'Right stick',
    'preview.loadFailed': 'The preview could not be loaded.',
    'phone.connecting': 'Connecting...',
    'phone.connected': 'Connected',
    'phone.disconnected': 'Disconnected. Reconnecting...',
    'phone.error': 'Connection error'
  }
}

let currentLocale = DEFAULT_LOCALE

/** The locale in force right now. */
export function getLocale() {
  return currentLocale
}

/**
 * Sets the language of the page.
 *
 * A value outside `LOCALES` falls back to `es-ES` instead of leaving the page
 * without strings: the server refuses an unknown language, and a stale tab that
 * somehow holds one still paints. `<html lang>` follows, so a screen reader
 * pronounces what it reads.
 */
export function setLocale(locale) {
  currentLocale = LOCALES.includes(locale) ? locale : DEFAULT_LOCALE
  if (typeof document !== 'undefined' && document.documentElement) {
    document.documentElement.lang = currentLocale
  }
  return currentLocale
}

/**
 * Puts the page in the language the server stores, and answers with it.
 *
 * The touch app asks the same route the panel writes: the language is a setting of
 * the server, so a phone that opens the pad speaks what the panel chose — and the
 * greeting the server sends on the socket, written by `mando-server::messages`, is
 * in that same language instead of the browser's.
 *
 * A failed read leaves the page in `es-ES` instead of leaving it without words: the
 * pad is usable with no settings at all, and the default is not a guess.
 */
export async function loadStoredLocale() {
  try {
    const response = await fetch('/api/settings')
    if (!response.ok) return currentLocale
    const settings = await response.json()
    return setLocale(settings.language)
  } catch {
    return currentLocale
  }
}

/**
 * The text of `key` in the locale in force.
 *
 * A key the column does not carry falls back to `es-ES`, and a key nowhere shows
 * itself: a visible identifier is a bug report, a blank is a mystery.
 *
 * `values` fills `{name}` placeholders — the pad number, the running version and
 * the server's own message are the only things that ever move.
 */
export function t(key, values) {
  const table = DICTIONARY[currentLocale] || DICTIONARY[DEFAULT_LOCALE]
  let text = table[key]
  if (text === undefined) text = DICTIONARY[DEFAULT_LOCALE][key]
  if (text === undefined) return key
  if (!values) return text
  return text.replace(/\{(\w+)\}/g, (whole, name) => (
    Object.prototype.hasOwnProperty.call(values, name) ? String(values[name]) : whole
  ))
}

/**
 * Translates the markup that is already in the page.
 *
 * The attributes are the whole contract between `admin.html` and this module:
 * `data-i18n` is the text, `data-i18n-html` a sentence that carries inline markup,
 * `data-i18n-title` the tooltip, `data-i18n-aria-label` the accessible name and
 * `data-i18n-placeholder` the hint inside a field.
 */
export function applyTranslations(root = document) {
  const targets = [
    ['[data-i18n]', (element, key) => { element.textContent = t(key) }],
    ['[data-i18n-html]', (element, key) => { element.innerHTML = t(key) }],
    ['[data-i18n-title]', (element, key) => { element.title = t(key) }],
    ['[data-i18n-aria-label]', (element, key) => { element.setAttribute('aria-label', t(key)) }],
    ['[data-i18n-placeholder]', (element, key) => { element.placeholder = t(key) }]
  ]
  for (const [selector, paint] of targets) {
    for (const element of root.querySelectorAll(selector)) {
      const attribute = selector.slice(1, -1)
      paint(element, element.getAttribute(attribute))
    }
  }
}
