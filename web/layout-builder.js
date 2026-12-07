import { buildLayout, createComponent } from './components/grid-engine.js'
import { t } from './i18n.js'
import './components/mando-button.js'
import './components/mando-joystick.js'
import './components/mando-pad.js'

// The close of the editor that is open, if any: opening a second one closes the
// first so its document listeners never outlive it.
let activeClose = null

// The layout editor, read as five bands: the header with the name and the two file
// actions, the list of saved layouts on the left, the grid in the middle, the stage
// over the palette on the right, and the footer that cancels, saves, or gives the
// layout to a device.
//
// `existing` is the layout it opens on — `{id, name, areas}`, the shape
// `/api/layouts/:id` answers with — and `device` is the pad whose card opened it:
// `{playerId, layout}`. The device decides two things and nothing else: which entry
// the left sidebar marks as in use, and whether "Usar en este mando" can be
// pressed. Without one, the editor edits the catalogue and saves.
export function openBuilder(existing, device) {
  // A second opening closes the first one completely: its listeners go with it.
  if (activeClose) activeClose()
  activeClose = null

  const model = existing
    ? { id: existing.id || '', name: existing.name || '', areas: [...existing.areas] }
    : emptyModel()

  // What the footer's third action needs: the identity the settings route takes,
  // and the layout that pad is on right now.
  const host = device && device.playerId
    ? { playerId: device.playerId, layout: device.layout || '' }
    : null

  // The overlay is the margin: 24px of it, so the dialog can never sit flush against
  // the window edge nor cover the panel's own header. The dialog centres itself in
  // what the padding leaves (`margin: auto`), which also keeps the top reachable
  // when the window is shorter than the dialog.
  const OUTER_MARGIN = 24
  const overlay = document.createElement('div')
  overlay.id = 'builder-overlay'
  overlay.setAttribute('role', 'dialog')
  overlay.setAttribute('aria-modal', 'true')
  overlay.setAttribute('aria-label', t('builder.title'))
  overlay.style.cssText = `position:fixed;inset:0;z-index:1000;background:rgba(0,0,0,0.65);display:flex;padding:${OUTER_MARGIN}px;overflow:auto`

  // The catalogue `/api/layouts` lists: `{id, name}`, nothing else. The body of one
  // is read when it is chosen, from the same route the device loads.
  let savedLayouts = []
  let selCode = null
  let selRect = null
  let dragFromRect = null
  let nameInput = null
  // The three bands that decide each other's height: the frame asks for what it
  // needs and the middle row takes it, so the modal never grows to the catalogue.
  let bodyEl = null
  let headerEl = null
  let footerEl = null
  // One controller for the listeners that outlive the build. Closing the editor
  // takes all of them with it, whether it closes by `✕`, by `Cancelar`, by saving
  // or by giving the layout to the device.
  const lifecycle = new AbortController()
  const closing = () => {
    lifecycle.abort()
    overlay.remove()
  }
  activeClose = closing

  // What each palette row reads: the short code is the identity, and these are the
  // dictionary keys of the name a person reads. The editor is translated like the
  // rest of the panel, so the control names live in the one dictionary.
  const TITLES = { PD: 'control.dpad', AY: 'control.abxy', AB: 'control.aPlusB', ABX: 'control.abx', BA: 'control.buttonA', BB: 'control.buttonB', BX: 'control.buttonX', BY: 'control.buttonY', LT: 'control.triggerLeft', LB: 'control.bumperLeft', RB: 'control.bumperRight', RT: 'control.triggerRight', L3: 'control.stickLeftPress', R3: 'control.stickRightPress', SE: 'control.select', ST: 'control.start', LS: 'control.stickLeft', RS: 'control.stickRight' }

  function emptyModel() {
    const row = '-- '.repeat(11) + '--'
    return { id: '', name: '', areas: Array(6).fill(row) }
  }

  function gridToMatrix(a) {
    return a.map(r => r.split(/\s+/))
  }

  function matrixToAreas(m) {
    return m.map(r => r.join(' '))
  }

  function cloneMatrix(m) {
    return m.map(r => [...r])
  }

  function findAreaRect(matrix, row, col) {
    const code = matrix[row][col]
    if (code === '--') return null
    const cells = []
    for (let r = 0; r < 6; r++)
      for (let c = 0; c < 12; c++)
        if (matrix[r][c] === code) cells.push([r, c])
    if (!cells.length) return null
    const minR = Math.min(...cells.map(p => p[0]))
    const maxR = Math.max(...cells.map(p => p[0]))
    const minC = Math.min(...cells.map(p => p[1]))
    const maxC = Math.max(...cells.map(p => p[1]))
    for (let r = minR; r <= maxR; r++)
      for (let c = minC; c <= maxC; c++)
        if (matrix[r][c] !== code) return { r, c, w: 1, h: 1, code }
    return { r: minR, c: minC, w: maxC - minC + 1, h: maxR - minR + 1, code }
  }

  function getValidRect(matrix, row, col) {
    const code = matrix[row][col]
    if (code === '--') return null
    let minR = row, maxR = row, minC = col, maxC = col
    for (let rr = 0; rr < 6; rr++)
      for (let cc = 0; cc < 12; cc++)
        if (matrix[rr][cc] === code) {
          minR = Math.min(minR, rr); maxR = Math.max(maxR, rr)
          minC = Math.min(minC, cc); maxC = Math.max(maxC, cc)
        }
    for (let rr = minR; rr <= maxR; rr++)
      for (let cc = minC; cc <= maxC; cc++)
        if (matrix[rr][cc] !== code) return null
    return { r: minR, c: minC, w: maxC - minC + 1, h: maxR - minR + 1, code }
  }

  function computeValidCells(matrix) {
    const valid = new Set()
    const visited = new Set()
    for (let r = 0; r < 6; r++) {
      for (let c = 0; c < 12; c++) {
        const key = r * 12 + c
        if (visited.has(key)) continue
        const code = matrix[r][c]
        if (code === '--') { visited.add(key); continue }
        visited.add(key)
        const rect = getValidRect(matrix, r, c)
        if (rect) {
          for (let rr = rect.r; rr < rect.r + rect.h; rr++)
            for (let cc = rect.c; cc < rect.c + rect.w; cc++) {
              valid.add(rr * 12 + cc)
              visited.add(rr * 12 + cc)
            }
        }
      }
    }
    return valid
  }

  function codeExists(matrix, code) {
    if (code === '--') return false
    for (let r = 0; r < 6; r++)
      for (let c = 0; c < 12; c++)
        if (matrix[r][c] === code) return true
    return false
  }

  let resizeDir = null
  let resizeStartRect = null
  let resizeValid = false

  // The width the grid is drawn at before it is scaled to the column it sits in.
  //
  // 1060 is the preview width the editor this replaced drew: twelve columns across
  // what a 1100px modal left after its own margins. The components are not fluid
  // inside — the joystick's dot, the face letters, the d-pad bars and the
  // SELECT/START icons are fixed pixels — so drawing twelve columns into whatever
  // the centre column happens to be (922px between the two 13rem sidebars at
  // 1440) changed the picture: the boxes shrank and their contents did not, and a
  // stick read as a big empty rectangle with a dot in it. Drawing at this width and
  // scaling the whole drawing keeps every proportion of the editor the user
  // approved, at any window size.
  const GRID_WIDTH = 1060
  // The composition box is 16:9 whatever the column gives it, and the drawing — two
  // squares wide by one tall, twelve columns by six rows — is fitted inside. Fitting
  // by width leaves the same room above and below: that letterbox is symmetric on
  // purpose, and it is why the modal no longer has to be as tall as the catalogue
  // beside it.
  const FRAME_RATIO = 16 / 9
  const MIN_FRAME_WIDTH = 320
  const MIN_FRAME_HEIGHT = 180

  function renderPreview() {
    const frame = document.getElementById('builder-preview')
    if (!frame) return
    const zone = frame.parentElement
    const zoneStyle = zone ? getComputedStyle(zone) : null
    const padX = zoneStyle ? parseFloat(zoneStyle.paddingLeft) + parseFloat(zoneStyle.paddingRight) : 0
    const padY = zoneStyle ? parseFloat(zoneStyle.paddingTop) + parseFloat(zoneStyle.paddingBottom) : 0

    // 16:9 from the column it sits in, and narrowed — never squashed — when the
    // window has less height to give than the box asks for. The proportion is the
    // same at either size, so the drawing never stretches.
    let width = Math.max(MIN_FRAME_WIDTH, Math.round((zone ? zone.clientWidth : GRID_WIDTH) - padX))
    let height = Math.round(width / FRAME_RATIO)
    const chrome = (headerEl ? headerEl.offsetHeight : 0) + (footerEl ? footerEl.offsetHeight : 0)
    // What the window leaves once the margin above and below and the two ends of
    // the dialog are taken: the row never asks for more, so the margin survives.
    const room = window.innerHeight - 2 * OUTER_MARGIN - chrome - padY
    if (height > room && room > MIN_FRAME_HEIGHT) {
      height = room
      width = Math.round(height * FRAME_RATIO)
    }
    frame.style.width = `${width}px`
    frame.style.height = `${height}px`
    frame.innerHTML = ''

    const scale = Math.min(1, width / GRID_WIDTH)
    const drawnHeight = Math.round(GRID_WIDTH * 0.48)
    // The height the drawing occupies once scaled, rounded before the letterbox is
    // split, so the room above and the room below come out the same. The box has a
    // one-pixel border, so the split is measured against what the border leaves.
    const outerHeight = frame.clientHeight
    const drawnVisual = Math.round(drawnHeight * scale)
    // Everything below lives in the drawing's own pixels; one transform fits it to
    // the box, so the cells and the components keep their proportion, and the box's
    // spare height is split evenly above and below.
    const container = document.createElement('div')
    container.id = 'builder-grid'
    container.style.cssText = `position:absolute;left:0;top:${Math.floor((outerHeight - drawnVisual) / 2)}px;width:${GRID_WIDTH}px;height:${drawnHeight}px;transform:scale(${scale});transform-origin:top left`
    frame.appendChild(container)

    // The middle row takes the height the box asked for, so the modal hugs the grid
    // instead of growing to the list beside it.
    if (bodyEl) bodyEl.style.height = `${height + padY}px`

    const m = gridToMatrix(model.areas)
    const areas = matrixToAreas(m)

    // Layer 1: buildLayout component preview (real components, normal flow, no pointer events)
    const config = { id: model.id, name: model.name, areas }
    const layoutEl = buildLayout(config)
    layoutEl.style.height = `${drawnHeight}px`
    layoutEl.style.pointerEvents = 'none'
    container.appendChild(layoutEl)

    // Layer 2: cell grid with borders, code text (only for invalid areas), and interaction
    const validCells = computeValidCells(m)
    const grid = document.createElement('div')
    grid.style.cssText = 'position:absolute;inset:0;display:grid;grid-template-columns:repeat(12,1fr);grid-template-rows:repeat(6,1fr)'
    for (let r = 0; r < 6; r++) {
      for (let c = 0; c < 12; c++) {
        const code = m[r][c]
        const cell = document.createElement('div')
        cell.dataset.r = r
        cell.dataset.c = c
        let cs = 'border:0.125px solid rgba(255,255,255,0.008);display:flex;align-items:center;justify-content:center;font-size:7px;font-family:monospace;position:relative;'
        if (selRect && r >= selRect.r && r < selRect.r + selRect.h && c >= selRect.c && c < selRect.c + selRect.w) {
          cs += 'outline:2px solid #4c9aff;outline-offset:-1px;z-index:1;'
        }
        cell.style.cssText = cs
        // Show code text only for invalid areas (non-rectangular). Hide empty.
        const isValid = validCells.has(r * 12 + c)
        cell.textContent = code === '--' ? '' : (isValid ? '' : code)
        if (code !== '--') cell.style.color = isValid ? 'transparent' : 'rgba(255,255,255,0.2)'
        // Draggable cells for repositioning (only valid rect areas)
        if (code !== '--' && isValid) {
          cell.draggable = true
          cell.addEventListener('dragstart', e => {
            const rect = getValidRect(m, r, c)
            if (!rect) { e.preventDefault(); return }
            dragFromRect = { ...rect, grabR: r, grabC: c }
            e.dataTransfer.effectAllowed = 'move'
            e.dataTransfer.setData('text/plain', code)
          })
        }
        cell.addEventListener('dragover', e => e.preventDefault())
        cell.addEventListener('drop', e => {
          e.preventDefault()
          const dropCode = e.dataTransfer.getData('text/plain')
          if (!dropCode) return
          const targetR = parseInt(cell.dataset.r)
          const targetC = parseInt(cell.dataset.c)

          if (dragFromRect) {
            // Move: reposition entire area
            const src = dragFromRect
            dragFromRect = null
            const dr = targetR - src.grabR
            const dc = targetC - src.grabC
            const nr = src.r + dr
            const nc = src.c + dc
            if (nr < 0 || nc < 0 || nr + src.h > 6 || nc + src.w > 12) return
            // Check overlap (exclude source cells)
            for (let rr = nr; rr < nr + src.h; rr++)
              for (let cc = nc; cc < nc + src.w; cc++)
                if (!(rr >= src.r && rr < src.r + src.h && cc >= src.c && cc < src.c + src.w) && m[rr][cc] !== '--') return
            // Apply move
            for (let rr = src.r; rr < src.r + src.h; rr++)
              for (let cc = src.c; cc < src.c + src.w; cc++)
                m[rr][cc] = '--'
            for (let rr = nr; rr < nr + src.h; rr++)
              for (let cc = nc; cc < nc + src.w; cc++)
                m[rr][cc] = src.code
            selRect = { r: nr, c: nc, w: src.w, h: src.h, code: src.code }
          } else {
            // From the palette: place / replace area (no duplicates)
            if (codeExists(m, dropCode)) return
            const area = findAreaRect(m, targetR, targetC)
            if (area && area.code !== '--') {
              for (let rr = area.r; rr < area.r + area.h; rr++)
                for (let cc = area.c; cc < area.c + area.w; cc++)
                  m[rr][cc] = dropCode
            } else {
              m[targetR][targetC] = dropCode
            }
            selCode = null; selRect = null
          }
          model.areas = matrixToAreas(m)
          renderPreview()
        })
        cell.addEventListener('click', () => {
          const targetR = parseInt(cell.dataset.r)
          const targetC = parseInt(cell.dataset.c)
          const area = findAreaRect(m, targetR, targetC)
          selRect = area
          selCode = area ? area.code : null
          renderPreview()
        })
        // A double click on an area deletes it, without going through the palette:
        // removing something is a property of the thing itself.
        cell.addEventListener('dblclick', () => {
          const area = findAreaRect(m, parseInt(cell.dataset.r), parseInt(cell.dataset.c))
          if (area) clearRect(area)
        })

        grid.appendChild(cell)
      }
    }
    container.appendChild(grid)

    // Layer 3: resize handles (4 directional bars)
    if (selRect && selRect.code) renderHandles(container, m)
  }

  function computeNewRect(e, container, dir, startRect, matrix) {
    const bbox = container.getBoundingClientRect()
    // The box the reader sees: the canvas is scaled to the column, so a cell is as
    // wide as the painted rectangle says and not as wide as the drawing is.
    const cellW = bbox.width / 12
    const cellH = bbox.height / 6
    const { r, c, w, h, code } = startRect
    const mx = e.clientX - bbox.left
    const my = e.clientY - bbox.top
    const gridR = Math.round(my / cellH)
    const gridC = Math.round(mx / cellW)
    let nr = r, nc = c, nw = w, nh = h
    switch (dir) {
      case 'top': nr = Math.max(0, Math.min(gridR, r + h - 1)); nh = r + h - nr; break
      case 'bottom': nh = Math.max(1, Math.min(gridR - r + 1, 6 - r)); break
      case 'left': nc = Math.max(0, Math.min(gridC, c + w - 1)); nw = c + w - nc; break
      case 'right': nw = Math.max(1, Math.min(gridC - c + 1, 12 - c)); break
    }
    let valid = true
    for (let rr = nr; rr < nr + nh; rr++) {
      for (let cc = nc; cc < nc + nw; cc++) {
        if (matrix[rr][cc] !== '--' && matrix[rr][cc] !== code) { valid = false; break }
      }
      if (!valid) break
    }
    return { r: nr, c: nc, w: nw, h: nh, valid, code }
  }

  function positionOverlay(el, rect, container) {
    const cellW = container.offsetWidth / 12
    const cellH = container.offsetHeight / 6
    el.style.top = `${rect.r * cellH}px`
    el.style.left = `${rect.c * cellW}px`
    el.style.width = `${rect.w * cellW}px`
    el.style.height = `${rect.h * cellH}px`
  }

  function renderHandles(container, matrix) {
    const cellW = container.offsetWidth / 12
    const cellH = container.offsetHeight / 6
    const { r, c, w, h } = selRect

    const overlay = document.createElement('div')
    overlay.id = 'resize-overlay'
    overlay.style.display = 'none'
    overlay.style.cssText = 'position:absolute;z-index:6;pointer-events:none;border:2px solid #4c9aff;background:rgba(76,154,255,0.08);border-radius:2px'
    container.appendChild(overlay)

    const dirs = [
      { d: 'top',    cursor: 'ns-resize', pos: `top:${r * cellH - 4}px;left:${c * cellW}px;width:${w * cellW}px;height:8px` },
      { d: 'bottom', cursor: 'ns-resize', pos: `top:${(r + h) * cellH - 4}px;left:${c * cellW}px;width:${w * cellW}px;height:8px` },
      { d: 'left',   cursor: 'ew-resize', pos: `left:${c * cellW - 4}px;top:${r * cellH}px;height:${h * cellH}px;width:8px` },
      { d: 'right',  cursor: 'ew-resize', pos: `left:${(c + w) * cellW - 4}px;top:${r * cellH}px;height:${h * cellH}px;width:8px` },
    ]

    for (const { d, cursor, pos } of dirs) {
      const handle = document.createElement('div')
      handle.style.cssText = `position:absolute;z-index:5;cursor:${cursor};${pos};border-radius:2px;background:rgba(76,154,255,0)`
      handle.addEventListener('pointerdown', e => {
        e.preventDefault()
        handle.setPointerCapture(e.pointerId)
        resizeDir = d
        resizeStartRect = { ...selRect }
        resizeValid = true
        overlay.style.display = 'block'
        overlay.style.border = '2px solid #4c9aff'
        overlay.style.background = 'rgba(76,154,255,0.08)'
        positionOverlay(overlay, selRect, container)
      })
      handle.addEventListener('pointermove', e => {
        if (!resizeDir || !resizeStartRect) return
        e.preventDefault()
        const r2 = computeNewRect(e, container, resizeDir, resizeStartRect, matrix)
        if (r2) {
          resizeValid = r2.valid
          positionOverlay(overlay, r2, container)
          overlay.style.border = r2.valid ? '2px solid #4c9aff' : '2px solid #ff4d4d'
          overlay.style.background = r2.valid ? 'rgba(76,154,255,0.08)' : 'rgba(255,77,77,0.08)'
        }
      })
      handle.addEventListener('pointerup', e => {
        if (!resizeDir || !resizeStartRect) return
        e.preventDefault()
        try { handle.releasePointerCapture(e.pointerId) } catch {}
        if (resizeValid) {
          const r2 = computeNewRect(e, container, resizeDir, resizeStartRect, matrix)
          if (r2 && r2.valid) {
            for (let rr = resizeStartRect.r; rr < resizeStartRect.r + resizeStartRect.h; rr++)
              for (let cc = resizeStartRect.c; cc < resizeStartRect.c + resizeStartRect.w; cc++)
                matrix[rr][cc] = '--'
            for (let rr = r2.r; rr < r2.r + r2.h; rr++)
              for (let cc = r2.c; cc < r2.c + r2.w; cc++)
                matrix[rr][cc] = resizeStartRect.code
            model.areas = matrixToAreas(matrix)
            selRect = { r: r2.r, c: r2.c, w: r2.w, h: r2.h, code: resizeStartRect.code }
          }
        }
        resizeDir = null; resizeStartRect = null; resizeValid = false
        overlay.style.display = 'none'
        renderPreview()
      })
      handle.addEventListener('pointercancel', () => {
        resizeDir = null; resizeStartRect = null; resizeValid = false
        overlay.style.display = 'none'
        renderPreview()
      })
      container.appendChild(handle)
    }

    // The ring carries its own way out: the palette no longer offers one, so the
    // control that deletes an area sits on the corner of the selection it deletes,
    // inside the drawing so it scales with it.
    const remove = document.createElement('button')
    remove.type = 'button'
    remove.id = 'builder-delete-area'
    remove.className = 'builder-delete'
    remove.title = t('builder.deleteArea')
    remove.setAttribute('aria-label', t('builder.deleteArea'))
    remove.textContent = '🗑'
    remove.style.top = `${Math.round(r * cellH - 9)}px`
    remove.style.left = `${Math.round(Math.min((c + w) * cellW - 9, container.offsetWidth - 18))}px`
    remove.addEventListener('pointerdown', e => e.stopPropagation())
    remove.addEventListener('click', e => {
      e.stopPropagation()
      deleteSelection()
    })
    container.appendChild(remove)
  }

  function applyCode(code) {
    if (!selRect) return
    const m = gridToMatrix(model.areas)
    // Prevent duplicate: code already exists outside the selected area
    if (code !== '--') {
      for (let r = 0; r < 6; r++)
        for (let c = 0; c < 12; c++)
          if (m[r][c] === code && !(r >= selRect.r && r < selRect.r + selRect.h && c >= selRect.c && c < selRect.c + selRect.w)) return
    }
    for (let r = selRect.r; r < selRect.r + selRect.h; r++)
      for (let c = selRect.c; c < selRect.c + selRect.w; c++)
        m[r][c] = code
    model.areas = matrixToAreas(m)
    selCode = code
    renderPreview()
  }

  // Deleting is a property of the selection, not an entry in the palette: the three
  // ways in — the control on the corner of the ring, a double click on the area and
  // the Delete key — all land here, and all they do is empty those cells.
  function clearRect(rect) {
    if (!rect || !rect.code) return
    const m = gridToMatrix(model.areas)
    for (let r = rect.r; r < rect.r + rect.h; r++)
      for (let c = rect.c; c < rect.c + rect.w; c++)
        m[r][c] = '--'
    model.areas = matrixToAreas(m)
    selRect = null
    selCode = null
    renderPreview()
  }

  function deleteSelection() {
    clearRect(selRect)
  }

  // The palette: one row per control, and the row draws the control itself with
  // `createComponent` — the factory the grid uses for every area — so what you drag
  // is already the thing that will land on the grid. The drawing is built at 120×75
  // and scaled into the row by the sheet; the code and the short Spanish name stay
  // beside it, because finding a control by name is why this column exists.
  // Pointing at a row shows it on the stage; it changes nothing.
  function paletteRow(code) {
    const row = document.createElement('div')
    row.className = 'builder-palette-entry'
    row.draggable = true
    row.title = t(TITLES[code] || code)
    row.setAttribute('data-palette-code', code)

    const drawing = document.createElement('span')
    drawing.className = 'builder-palette-drawing'
    const canvas = document.createElement('span')
    canvas.className = 'builder-palette-canvas'
    const control = createComponent(code)
    if (control) {
      control.style.pointerEvents = 'none'
      canvas.appendChild(control)
    }
    drawing.appendChild(canvas)

    const text = document.createElement('span')
    text.className = 'builder-palette-text'
    const short = document.createElement('span')
    short.className = 'builder-palette-code'
    short.textContent = code
    const name = document.createElement('span')
    name.className = 'builder-palette-name'
    name.textContent = t(TITLES[code] || code)
    text.append(short, name)
    row.append(drawing, text)

    row.addEventListener('dragstart', e => {
      e.dataTransfer.effectAllowed = 'copy'
      e.dataTransfer.setData('text/plain', code)
      // The thing being carried is the drawing itself, not a generic chip.
      e.dataTransfer.setDragImage(drawing, Math.round(drawing.offsetWidth / 2), Math.round(drawing.offsetHeight / 2))
    })
    row.addEventListener('click', () => applyCode(code))
    return row
  }

  function buildPalette() {
    const codes = ['PD', 'AY', 'AB', 'ABX', 'BA', 'BB', 'BX', 'BY', 'LT', 'LB', 'RB', 'RT', 'L3', 'R3', 'SE', 'ST', 'LS', 'RS']
    const list = document.createElement('div')
    list.className = 'builder-palette-list'
    for (const code of codes) list.appendChild(paletteRow(code))
    return list
  }

  // One saved layout. Two marks, said in words because colour alone would not say
  // them: "En uso" is the layout the device is on, "Editando" the one the editor
  // holds. They are not exclusive — editing the layout in use is the ordinary case,
  // and that is exactly when "Usar en este mando" is disabled.
  function layoutEntry(layout) {
    const entry = document.createElement('button')
    entry.type = 'button'
    entry.className = 'builder-layout-entry'
    entry.setAttribute('data-builder-layout', layout.id)
    const name = document.createElement('span')
    name.className = 'truncate'
    name.textContent = layout.name
    const marks = document.createElement('span')
    marks.className = 'builder-layout-marks'
    if (host && layout.id === host.layout) {
      const using = document.createElement('span')
      using.className = 'builder-mark-using'
      using.textContent = t('builder.inUse')
      marks.appendChild(using)
      entry.setAttribute('aria-current', 'true')
    }
    if (layout.id === model.id) {
      const editing = document.createElement('span')
      editing.className = 'builder-mark-editing'
      editing.textContent = t('builder.editing')
      marks.appendChild(editing)
      entry.setAttribute('data-editing', 'true')
    }
    entry.append(name, marks)
    entry.addEventListener('click', () => selectLayout(layout.id))
    return entry
  }

  // The marks depend on what the editor holds, so the list is repainted whole after
  // every change instead of being patched entry by entry.
  function paintLayouts() {
    const list = document.getElementById('builder-layouts')
    if (!list) return
    list.replaceChildren(...savedLayouts.map(layoutEntry))
    if (savedLayouts.length === 0) {
      const empty = document.createElement('p')
      empty.className = 'builder-layouts-empty'
      empty.textContent = t('builder.empty')
      list.appendChild(empty)
    }
    paintUseButton()
  }

  // The catalogue is read every time the editor opens, so a layout saved a moment
  // ago is already offered. A catalogue that cannot be read leaves the sidebar
  // empty and says so; it never takes the editor down with it.
  async function loadSaved() {
    try {
      const res = await fetch('/api/layouts')
      const list = await res.json()
      savedLayouts = Array.isArray(list) ? list : []
    } catch {
      savedLayouts = []
    }
    paintLayouts()
  }

  // Choosing an entry loads it into the editor: the same three fields the save
  // writes, from the same route the phone reads, so what is edited is what the
  // device would render. The identity is the entry that was chosen, never the `id`
  // the file happens to carry inside: the catalogue keys on the file name, so a file
  // whose content id differs would otherwise save itself somewhere the catalogue
  // answers with a `404`.
  async function selectLayout(id) {
    try {
      const res = await fetch(`/api/layouts/${encodeURIComponent(id)}`)
      if (!res.ok) throw new Error('layout')
      const data = await res.json()
      model.id = id
      model.name = data.name || ''
      model.areas = Array.isArray(data.areas) && data.areas.length === 6
        ? [...data.areas]
        : emptyModel().areas
    } catch {
      alert(t('builder.loadFailed'))
      return
    }
    if (nameInput) nameInput.value = model.name
    selCode = null
    selRect = null
    renderPreview()
    paintLayouts()
  }

  // Starting a new one: an empty board with no id and no name, so the save path
  // creates it through `POST /api/layouts` instead of rewriting something.
  function startNew() {
    const empty = emptyModel()
    model.id = empty.id
    model.name = empty.name
    model.areas = empty.areas
    if (nameInput) nameInput.value = ''
    selCode = null
    selRect = null
    renderPreview()
    paintLayouts()
  }

  // The footer's third action gives this layout to the device through the settings
  // route the card's own controls use, so the change is live and the panel repaints
  // the card from the stream. Disabled with nothing to give: no device, no saved id,
  // or the device already on this very layout.
  function paintUseButton() {
    const button = document.getElementById('builder-use-device')
    if (!button) return
    button.disabled = !host || !model.id || model.id === host.layout
  }

  async function useOnDevice() {
    if (!host || !model.id || model.id === host.layout) return
    try {
      const res = await fetch(`/api/clients/${host.playerId}/settings`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ layout: model.id })
      })
      const data = await res.json().catch(() => null)
      if (!res.ok) {
        alert((data && data.error) || t('builder.useFailed'))
        return
      }
      closing()
    } catch {
      alert(t('builder.useFailed'))
    }
  }

  function buildBody() {
    overlay.innerHTML = ''
    const modal = document.createElement('div')
    modal.className = 'builder-dialog'

    // 1. The header: the name of the layout being edited, the two file actions and
    // the way out. The name moved up here because everything under it is a zone.
    const header = document.createElement('div')
    header.style.cssText = 'display:flex;align-items:center;gap:8px;padding:10px 16px;border-bottom:1px solid rgba(255,255,255,0.06)'
    headerEl = header
    const hBtns = document.createElement('div')
    hBtns.style.cssText = 'display:flex;align-items:center;gap:6px;flex-shrink:0'
    const btnImport = document.createElement('button')
    btnImport.textContent = t('builder.import')
    btnImport.style.cssText = 'padding:4px 10px;font-size:11px;border-radius:6px;border:1px solid rgba(255,255,255,0.1);background:rgba(255,255,255,0.04);color:#bbb;cursor:pointer'
    const inputFile = document.createElement('input')
    inputFile.type = 'file'
    inputFile.accept = '.json'
    inputFile.style.display = 'none'
    btnImport.appendChild(inputFile)
    btnImport.addEventListener('click', () => inputFile.click())
    inputFile.addEventListener('change', async () => {
      const file = inputFile.files[0]
      if (!file) return
      try {
        const text = await file.text()
        const data = JSON.parse(text)
        if (data.areas && Array.isArray(data.areas) && data.areas.length === 6) {
          // An imported file is a source, not an identity: it keeps its id only when
          // the catalogue already serves that entry, so an import either restores it
          // or becomes a new layout when it is saved. Adopting an id nobody serves
          // would be the same accident as deriving one from the name.
          model.id = savedLayouts.some(layout => layout.id === data.id) ? data.id : ''
          model.name = data.name || ''
          model.areas = data.areas
          if (nameInput) nameInput.value = model.name
          selCode = null; selRect = null
          renderPreview()
          paintLayouts()
        }
      } catch { alert(t('builder.badJson')) }
    })
    const btnExport = document.createElement('button')
    btnExport.textContent = t('builder.export')
    btnExport.style.cssText = 'padding:4px 10px;font-size:11px;border-radius:6px;border:1px solid rgba(255,255,255,0.1);background:rgba(255,255,255,0.04);color:#bbb;cursor:pointer'
    btnExport.addEventListener('click', () => {
      const name = nameInput.value || t('builder.namePlaceholder')
      const blob = new Blob([JSON.stringify({ id: model.id || 'mi-layout', name, areas: model.areas }, null, 2)], { type: 'application/json' })
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url; a.download = `${model.id || 'mi-layout'}.json`; a.click()
      URL.revokeObjectURL(url)
    })
    const btnClose = document.createElement('button')
    btnClose.textContent = '✕'
    btnClose.style.cssText = 'font-size:16px;background:none;border:none;color:#888;cursor:pointer;padding:0 4px'
    btnClose.addEventListener('click', () => closing())
    hBtns.appendChild(btnImport)
    hBtns.appendChild(btnExport)
    hBtns.appendChild(btnClose)

    const nameLabel = document.createElement('label')
    nameLabel.textContent = t('builder.name')
    nameLabel.setAttribute('for', 'builder-name')
    nameLabel.style.cssText = 'font-size:12px;color:#888;white-space:nowrap'
    nameInput = document.createElement('input')
    nameInput.id = 'builder-name'
    nameInput.value = model.name
    nameInput.placeholder = t('builder.namePlaceholder')
    nameInput.style.cssText = 'flex:1;min-width:0;padding:5px 8px;font-size:13px;border-radius:6px;border:1px solid rgba(255,255,255,0.1);background:rgba(255,255,255,0.04);color:#eee;outline:none'
    header.append(nameLabel, nameInput, hBtns)
    modal.appendChild(header)

    // 2–4. The three zones of the middle, in one row.
    const body = document.createElement('div')
    body.className = 'builder-body'
    bodyEl = body

    // 2. Left: every saved layout, and an entry to start an empty one.
    const saved = document.createElement('aside')
    saved.className = 'builder-side builder-side-left'
    const savedTitle = document.createElement('p')
    savedTitle.className = 'builder-side-title'
    savedTitle.textContent = t('builder.layouts')
    const newButton = document.createElement('button')
    newButton.type = 'button'
    newButton.id = 'builder-new-layout'
    newButton.className = 'builder-new-layout'
    newButton.textContent = t('builder.new')
    newButton.addEventListener('click', startNew)
    const savedList = document.createElement('div')
    savedList.id = 'builder-layouts'
    savedList.className = 'builder-layout-list'
    saved.append(savedTitle, newButton, savedList)

    // 3. Middle: the grid, in a box that keeps its 16:9 whatever the column gives
    // it. The frame owns the height of this row; the drawing is fitted inside.
    const centre = document.createElement('section')
    centre.className = 'builder-zone-grid'
    const preview = document.createElement('div')
    preview.id = 'builder-preview'
    preview.className = 'builder-frame'
    centre.appendChild(preview)

    // 4. Right: the palette, from top to bottom. There is no stage above it: the
    // entries are the controls themselves, so drawing one again would be a second
    // representation of what the row already is.
    const right = document.createElement('aside')
    right.className = 'builder-side builder-side-right'
    const palette = document.createElement('div')
    palette.id = 'builder-palette'
    palette.className = 'builder-palette'
    palette.appendChild(buildPalette())
    right.append(palette)

    body.append(saved, centre, right)
    modal.appendChild(body)

    // 5. The footer.
    const footer = document.createElement('div')
    footer.style.cssText = 'display:flex;justify-content:flex-end;gap:8px;padding:10px 16px;border-top:1px solid rgba(255,255,255,0.06)'
    footerEl = footer
    const btnCancel = document.createElement('button')
    btnCancel.textContent = t('builder.cancel')
    btnCancel.style.cssText = 'padding:6px 14px;font-size:12px;border-radius:6px;border:1px solid rgba(255,255,255,0.1);background:transparent;color:#bbb;cursor:pointer'
    btnCancel.addEventListener('click', () => closing())
    const btnSave = document.createElement('button')
    btnSave.textContent = t('builder.save')
    btnSave.style.cssText = 'padding:6px 14px;font-size:12px;border-radius:6px;border:none;background:#4c9aff;color:#fff;cursor:pointer;font-weight:600'
    // The identity of a save is the entry the editor opened. A layout that has one is
    // rewritten where it lives — `PUT /api/layouts/{id}`, the id in the path — and the
    // only layout that invents an identity is the one that has never been saved, once,
    // from the name it is given. The name itself is data: a rename rewrites the same
    // entry, so saving never leaves a second copy beside the first.
    function derivedId(name) {
      return name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'mi-layout'
    }
    btnSave.addEventListener('click', async () => {
      const name = nameInput.value.trim()
      const creating = !model.id
      const path = creating ? '/api/layouts' : `/api/layouts/${encodeURIComponent(model.id)}`
      const draft = creating ? { id: derivedId(name), name, areas: model.areas } : { name, areas: model.areas }
      const res = await fetch(path, {
        method: creating ? 'POST' : 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(draft)
      })
      const data = await res.json().catch(() => null)
      if (res.ok) {
        // The identity the server confirmed is the one this editor holds, so a save
        // after reopening updates the entry instead of creating another one.
        if (data && data.id) model.id = data.id
        closing()
        if (typeof window._refreshLayouts === 'function') window._refreshLayouts()
      } else {
        alert(t('builder.saveError', { message: (data && data.error) || t('builder.unknownError') }))
      }
    })
    const btnUse = document.createElement('button')
    btnUse.type = 'button'
    btnUse.id = 'builder-use-device'
    btnUse.className = 'builder-use accent-fill'
    btnUse.textContent = t('builder.use')
    btnUse.addEventListener('click', useOnDevice)
    footer.append(btnCancel, btnSave, btnUse)
    modal.appendChild(footer)

    overlay.appendChild(modal)
    document.body.appendChild(overlay)

    // The third way to delete: the Delete key removes the selected area. It belongs
    // to the grid only while the grid has the key — the name field and the file
    // actions keep theirs — and the listener dies with the editor (`lifecycle`).
    document.addEventListener('keydown', (event) => {
      if (event.key !== 'Delete') return
      if (!document.getElementById('builder-overlay')) return
      if (event.target instanceof HTMLInputElement) return
      if (!selRect) return
      event.preventDefault()
      deleteSelection()
    }, { signal: lifecycle.signal })

    renderPreview()
    paintUseButton()
    loadSaved()
  }

  buildBody()
}

window.openBuilder = openBuilder
