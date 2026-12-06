// Live preview of one pad for the admin panel.
//
// The artwork in `web/preview/gamepad.svg` carries fixed ids (`BBottom`, `L1`,
// `LeftStick`…) and masks that reference them by id. Two copies in one document
// would collide — the second pad would paint the first one's buttons — so every
// instance renders the same markup inside its own shadow root, where ids and
// `url(#…)` references are scoped to that root. That is what lets several pads be
// on screen at once without touching the artwork.
//
// The component knows nothing about sockets: the panel assigns `state` and the
// component paints. It shows the visual only — no numbers, no labels, no text.

const ARTWORK_URL = '/preview/gamepad.svg'

// How far a stick travels from its resting position, in the artwork's user units.
const STICK_TRAVEL = 18

// Layout code → id in the artwork.
const BUTTON_TARGETS = {
  BA: 'BBottom',
  BB: 'BRight',
  BX: 'BLeft',
  BY: 'BTop',
  LB: 'L1',
  RB: 'R1',
  LT: 'L2',
  RT: 'R2',
  SE: 'LMeta',
  ST: 'RMeta',
  UP: 'DUp',
  DOWN: 'DDown',
  LEFT: 'DLeft',
  RIGHT: 'DRight',
  L3: 'LStickOutline',
  R3: 'RStickOutline'
}

// Buttons that are an outline only: they light up their stroke, not their fill.
const OUTLINE_TARGETS = new Set(['LStickOutline', 'RStickOutline'])

// Triggers show pressure, so they get their own treatment.
const TRIGGER_TARGETS = new Set(['L2', 'R2'])

const PRESSED_FILL = 'rgba(59, 130, 246, 0.85)'
const PRESSED_STROKE = '#1d4ed8'
const PRESSED_STROKE_WIDTH = '5'

// One shared copy of the artwork for every instance on the page.
let _artwork = null

function artwork() {
  if (!_artwork) {
    _artwork = fetch(ARTWORK_URL).then((response) => {
      if (!response.ok) throw new Error(`No se pudo cargar ${ARTWORK_URL}`)
      return response.text()
    })
  }
  return _artwork
}

function clampUnit(value) {
  const number = Number(value)
  if (!Number.isFinite(number)) return 0
  return Math.max(-1, Math.min(1, number))
}

function round2(value) {
  return Math.round(value * 100) / 100
}

function triggerFill(value) {
  return `rgba(59, 130, 246, ${(0.12 + 0.78 * Math.max(0, Math.min(1, value))).toFixed(3)})`
}

class MandoPreview extends HTMLElement {
  constructor() {
    super()
    this._root = this.attachShadow({ mode: 'open' })
    this._state = { buttons: [], axes: {} }
    this._elements = new Map()
    this._painted = new Map()
    this._ready = false
    this._building = false
  }

  connectedCallback() {
    if (this._ready || this._building) return
    this._building = true
    this._build()
  }

  // `{ buttons: ['BA', …], axes: { leftX, leftY, rightX, rightY, leftTrigger, rightTrigger } }`
  set state(state) {
    this._state = state || { buttons: [], axes: {} }
    this._paint()
  }

  get state() {
    return this._state
  }

  async _build() {
    const markup = await artwork()
    // The light card is part of the component: the artwork draws with dark
    // strokes and would be unreadable straight on the dark panel.
    const style = document.createElement('style')
    style.textContent = `
      :host {
        display: block;
        background: #f8fafc;
        border-radius: 0.75rem;
        padding: 0.5rem;
      }
      .frame { display: block; }
      svg { display: block; width: 100%; height: auto; }
    `
    const frame = document.createElement('div')
    frame.className = 'frame'
    frame.innerHTML = markup
    this._root.append(style, frame)
    for (const id of [
      ...new Set([...Object.values(BUTTON_TARGETS), 'LeftStick', 'LStickDot', 'RightStick', 'RStickDot'])
    ]) {
      const element = this._root.getElementById(id)
      if (element) this._elements.set(id, element)
    }
    this._ready = true
    this._paint()
  }

  _paint() {
    if (!this._ready) return
    const pressed = new Set(this._state.buttons || [])
    const axes = this._state.axes || {}

    for (const [code, id] of Object.entries(BUTTON_TARGETS)) {
      const element = this._elements.get(id)
      if (!element) continue
      const on = pressed.has(code)

      if (OUTLINE_TARGETS.has(id)) {
        this._paintElement(id, element, {
          stroke: on ? PRESSED_STROKE : '',
          strokeWidth: on ? PRESSED_STROKE_WIDTH : ''
        })
        continue
      }

      if (TRIGGER_TARGETS.has(id)) {
        // A trigger is analog when the layout sends `leftTrigger`/`rightTrigger`
        // and a plain button when it sends `LT`/`RT`; either way what is shown is
        // how far it is pressed.
        const analog = clampUnit(id === 'L2' ? axes.leftTrigger : axes.rightTrigger)
        const value = on ? 1 : analog
        this._paintElement(id, element, {
          fill: value > 0 ? triggerFill(value) : '',
          stroke: on ? PRESSED_STROKE : ''
        })
        continue
      }

      this._paintElement(id, element, {
        fill: on ? PRESSED_FILL : '',
        stroke: on ? PRESSED_STROKE : ''
      })
    }

    this._stick('LeftStick', 'LStickDot', axes.leftX, axes.leftY)
    this._stick('RightStick', 'RStickDot', axes.rightX, axes.rightY)
  }

  _paintElement(id, element, { fill, stroke, strokeWidth }) {
    const painted = this._painted.get(id) || {}
    if (fill !== undefined && painted.fill !== fill) {
      element.style.fill = fill
      painted.fill = fill
    }
    if (stroke !== undefined && painted.stroke !== stroke) {
      element.style.stroke = stroke
      painted.stroke = stroke
    }
    if (strokeWidth !== undefined && painted.strokeWidth !== strokeWidth) {
      element.style.strokeWidth = strokeWidth
      painted.strokeWidth = strokeWidth
    }
    this._painted.set(id, painted)
  }

  _stick(bodyId, dotId, x, y) {
    const body = this._elements.get(bodyId)
    const dot = this._elements.get(dotId)
    if (!body || !dot) return
    const dx = round2(clampUnit(x) * STICK_TRAVEL)
    // The browser reports `leftY` positive up; the artwork's y axis points down.
    const dy = round2(-clampUnit(y) * STICK_TRAVEL)
    const transform = dx === 0 && dy === 0 ? '' : `translate(${dx} ${dy})`
    const key = `${bodyId}:${dotId}`
    if (this._painted.get(key) === transform) return
    this._painted.set(key, transform)
    for (const element of [body, dot]) {
      if (transform) element.setAttribute('transform', transform)
      else element.removeAttribute('transform')
    }
  }
}

if (!customElements.get('mando-preview')) {
  customElements.define('mando-preview', MandoPreview)
}
