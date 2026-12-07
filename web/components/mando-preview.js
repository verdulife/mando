// Live preview of one pad for the admin panel.
//
// The artwork in `web/preview/gamepad.svg` carries fixed ids (`BBottom`, `L1`,
// `LeftStick`…) that the component looks up. Two copies in one document would
// collide — the second pad would paint the first one's buttons — so every
// instance renders the same markup inside its own shadow root, where ids are
// scoped to that root. That is what lets several pads be on screen at once
// without touching the artwork.
//
// The component knows nothing about sockets: the panel assigns `state` and the
// component paints. It shows the visual only — no numbers, no labels, no text.

import { t } from '../i18n.js'

const ARTWORK_URL = '/preview/gamepad.svg'

// How far a stick travels from its resting position, in the artwork's user units.
const STICK_TRAVEL = 18

// Layout code → id in the artwork.
//
// Exactly one code per element, on purpose. `_paint` walks this table and asks of
// each entry whether its code is held, so two codes claiming one element would let
// the order of these lines decide the picture: the entry nobody is holding would
// repaint the element off right after the entry that lit it.
//
// The second family of names — the refs `mando-pad` dispatches — is folded into
// these codes by `canonicalCode` before anything is looked up here; it never gets
// a line of its own.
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

// The other spelling of the four face buttons: `A`/`B`/`X`/`Y` are the refs
// `mando-pad` dispatches in `abxy`/`ab`/`abx` mode.
//
// The catalogue codes are canonical because they are the ones a layout can name:
// `web/layouts/diccionario.js` declares `BA`/`BB`/`BX`/`BY` and gives them the face
// button labels, and `grid-engine.js` hands that code to a `mando-button` as its
// name, while a ref is an internal detail of one component that no layout ever
// spells. Both reach the panel — a layout the builder wrote sends the codes, a
// shipped one sends the refs — so the ref has to be spelled the canonical way
// before the table above can answer with its element.
const CANONICAL_CODES = { A: 'BA', B: 'BB', X: 'BX', Y: 'BY' }

function canonicalCode(code) {
  return CANONICAL_CODES[code] || code
}

// Buttons that are an outline only: they light up their stroke, not their fill.
const OUTLINE_TARGETS = new Set(['LStickOutline', 'RStickOutline'])

// Triggers show pressure, so they get their own treatment.
const TRIGGER_TARGETS = new Set(['L2', 'R2'])

const PRESSED_FILL = 'rgba(96, 165, 250, 0.9)'
const PRESSED_STROKE = '#93c5fd'
const PRESSED_STROKE_WIDTH = '5'

// One shared copy of the artwork for every instance on the page.
let _artwork = null

function artwork() {
  if (!_artwork) {
    _artwork = fetch(ARTWORK_URL)
      .then((response) => {
        if (!response.ok) throw new Error(`No se pudo cargar ${ARTWORK_URL}`)
        return response.text()
      })
      .catch((error) => {
        // A cached failure would poison every later card, so the next attempt
        // really fetches again instead of reusing the rejection.
        _artwork = null
        throw error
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
    this._retryAfter = 0
  }

  connectedCallback() {
    this._start()
  }

  // `{ buttons: ['BA', …], axes: { leftX, leftY, rightX, rightY, leftTrigger, rightTrigger } }`
  set state(state) {
    this._state = state || { buttons: [], axes: {} }
    // A card whose artwork failed gets another chance as soon as the panel sends
    // the next state, which happens the moment that pad moves again.
    this._start()
    this._paint()
  }

  get state() {
    return this._state
  }

  // Starts the one build this card needs, unless it already succeeded, is on its
  // way, or failed too recently to try again.
  _start() {
    if (this._ready || this._building || Date.now() < this._retryAfter) return
    this._building = true
    this._build().catch(() => {
      // The failure is shown in the card and the flag is cleared, so a later
      // attempt can still succeed instead of leaving an empty box forever. Five
      // seconds is the cooldown: the panel sends state at up to 30 Hz, and a broken
      // fetch must not become thirty requests per second while it stays broken.
      this._building = false
      this._retryAfter = Date.now() + 5000
      this._showFailure()
    })
  }

  _showFailure() {
    const style = document.createElement('style')
    style.textContent = `
      :host {
        display: block;
        border-radius: 0.75rem;
        padding: 0.75rem;
        color: #e6e9ef;
      }
      p { color: #f87171; font-size: 0.8rem; text-align: center; }
    `
    const message = document.createElement('p')
    message.textContent = t('preview.loadFailed')
    this._root.replaceChildren(style, message)
  }

  async _build() {
    const markup = await artwork()
    // The artwork draws its strokes with `currentColor`, so `color` here is what
    // makes the controller light on the dark panel; there is no card behind it by
    // design, the panel is the background.
    const style = document.createElement('style')
    style.textContent = `
      :host {
        display: block;
        border-radius: 0.75rem;
        padding: 0.5rem;
        color: #e6e9ef;
        min-height: 0;
      }
      .frame { display: block; height: 100%; min-height: 0; }
      /* The preview fills the box it is given and lets preserveAspectRatio fit
         the artwork inside it. With no definite height around — the component on
         its own — the percentage resolves to auto and the drawing scales by
         width exactly as before. */
      svg { display: block; width: 100%; height: 100%; }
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
    // One spelling per button before anything is looked up: the panel receives
    // whatever the layout emitted, and the table above only knows the canonical
    // code of each element.
    const pressed = new Set((this._state.buttons || []).map(canonicalCode))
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
        stroke: on ? PRESSED_STROKE : '',
        // The D-pad and the face buttons carry a `fill-opacity` so their resting
        // body is a hint instead of a block. `fill-opacity` multiplies whatever
        // `fill` is, it is not replaced by it, so a press has to lift it back to
        // opaque or the blue would arrive at a tenth of its strength.
        fillOpacity: on ? '1' : ''
      })
    }

    this._stick('LeftStick', 'LStickDot', axes.leftX, axes.leftY)
    this._stick('RightStick', 'RStickDot', axes.rightX, axes.rightY)
  }

  _paintElement(id, element, { fill, stroke, strokeWidth, fillOpacity }) {
    const painted = this._painted.get(id) || {}
    // The face buttons, the D-pad and the two centre buttons are `<g>` in the
    // artwork, and their child carries its own `stroke` and `fill`. A presentation
    // attribute on the child beats a value inherited from the group, so painting
    // the group alone lit nothing: the change has to reach every painted
    // descendant, and inline style is what outranks those attributes.
    const targets = [
      element,
      ...element.querySelectorAll('path, circle, rect, ellipse, line, polygon')
    ]
    if (fill !== undefined && painted.fill !== fill) {
      for (const target of targets) target.style.fill = fill
      painted.fill = fill
    }
    if (stroke !== undefined && painted.stroke !== stroke) {
      for (const target of targets) target.style.stroke = stroke
      painted.stroke = stroke
    }
    if (strokeWidth !== undefined && painted.strokeWidth !== strokeWidth) {
      for (const target of targets) target.style.strokeWidth = strokeWidth
      painted.strokeWidth = strokeWidth
    }
    if (fillOpacity !== undefined && painted.fillOpacity !== fillOpacity) {
      for (const target of targets) target.style.fillOpacity = fillOpacity
      painted.fillOpacity = fillOpacity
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
