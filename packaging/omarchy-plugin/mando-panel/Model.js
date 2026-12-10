// What the panel decides on its own: what an answer means, which colour a pad
// number takes, and which sentence a missing server becomes. No QML here, so the
// decisions can be read and argued with without a compositor.

// The tones the admin panel paints the pad number with, in its own order, copied
// from `web/styles-input.css` (`--color-pad-1..8`) exactly as the tray copies
// them: a bar widget cannot read the sheet, so the palette travels as values and
// `tests/status_contract.py` is what keeps the copy equal to the sheet's.
var COLOURS = [
  "#8fdfa4",
  "#f6a3a3",
  "#9dc7f5",
  "#f2dd92",
  "#c6b0ec",
  "#8ddcd6",
  "#f7bd8f",
  "#f2a9cf"
];

// The colour of a pad's number: the palette by position, cycling past the
// eighth, as the panel and the tray both do.
function padColour(number) {
  var index = Math.floor(Number(number)) - 1;
  if (!isFinite(index) || index < 0) index = 0;
  return COLOURS[index % COLOURS.length];
}

// Two lists are the same when they would draw the same. Reassigning a list
// rebuilds every delegate drawn from it, so a snapshot that says nothing new has
// to leave it alone: the panel polls while it is open, and a menu rebuilt every
// three seconds never sits still.
function same(a, b) {
  return JSON.stringify(a) === JSON.stringify(b);
}

function clean(value, limit) {
  if (typeof value !== "string") return "";
  var out = "";
  for (var i = 0; i < value.length; i++) {
    if (value.charCodeAt(i) >= 0x20) out += value.charAt(i);
  }
  out = out.trim();
  return out.length > limit ? out.slice(0, limit).trim() : out;
}

function whole(value) {
  var number = Number(value);
  return isFinite(number) && Math.floor(number) === number ? number : null;
}

// The pads, as the panel draws them. The helper has already reduced them; this
// is the same reduction again, because a bar widget must not trust what a file
// on its own PATH says either.
function padsFrom(list) {
  var pads = [];
  if (!list || typeof list.length !== "number") return pads;
  for (var i = 0; i < list.length && pads.length < 32; i++) {
    var entry = list[i];
    if (!entry || typeof entry !== "object") continue;
    var playerId = whole(entry.playerId);
    var number = whole(entry.number);
    if (playerId === null || number === null) continue;
    pads.push({
      playerId: playerId,
      number: number,
      name: clean(entry.name, 60),
      layout: clean(entry.layout, 60),
      soundEnabled: entry.soundEnabled === true,
      vibrationEnabled: entry.vibrationEnabled === true
    });
  }
  return pads;
}

function layoutsFrom(list) {
  var layouts = [];
  if (!list || typeof list.length !== "number") return layouts;
  for (var i = 0; i < list.length && layouts.length < 200; i++) {
    var entry = list[i];
    if (!entry || typeof entry !== "object") continue;
    var id = clean(entry.id, 60);
    if (id === "") continue;
    layouts.push({ id: id, name: clean(entry.name, 60) });
  }
  return layouts;
}

// The helper's answer, as the panel's state. A helper that is not there, or one
// that answers nonsense, is the same thing to the panel: no snapshot.
function parseSnapshot(raw) {
  var parsed = null;
  try {
    parsed = JSON.parse(String(raw || "").trim());
  } catch (e) {
    return { ok: false, reason: "helper", detail: "" };
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    return { ok: false, reason: "helper", detail: "" };
  }
  if (parsed.ok !== true) {
    return {
      ok: false,
      reason: clean(parsed.reason, 40),
      detail: clean(parsed.detail, 200)
    };
  }
  return {
    ok: true,
    port: whole(parsed.port) || 0,
    baseUrl: clean(parsed.baseUrl, 200),
    version: clean(parsed.version, 40),
    pads: padsFrom(parsed.pads),
    layouts: layoutsFrom(parsed.layouts),
    defaultLayout: clean(parsed.defaultLayout, 60)
  };
}

// The answer to a write, which only needs to say whether it was accepted.
function parseWrite(raw) {
  var parsed = null;
  try {
    parsed = JSON.parse(String(raw || "").trim());
  } catch (e) {
    return { ok: false, reason: "helper" };
  }
  if (parsed && typeof parsed === "object" && parsed.ok === true) return { ok: true };
  return {
    ok: false,
    reason: parsed && typeof parsed === "object" ? clean(parsed.reason, 40) : "helper"
  };
}

// The answer to a stop request. `stopping` is the server's own word for it, so an
// answer that says `ok` without it is not a stop anyone asked for and is refused.
function parseShutdown(raw) {
  var parsed = null;
  try {
    parsed = JSON.parse(String(raw || "").trim());
  } catch (e) {
    return { ok: false, reason: "helper" };
  }
  if (parsed && typeof parsed === "object" && parsed.ok === true && parsed.stopping === true) {
    return { ok: true };
  }
  return {
    ok: false,
    reason: parsed && typeof parsed === "object" ? clean(parsed.reason, 40) : "helper"
  };
}

function padById(pads, playerId) {
  for (var i = 0; i < (pads || []).length; i++) {
    if (pads[i].playerId === playerId) return pads[i];
  }
  return null;
}

function layoutName(layouts, id) {
  for (var i = 0; i < (layouts || []).length; i++) {
    if (layouts[i].id === id) return layouts[i].name !== "" ? layouts[i].name : layouts[i].id;
  }
  return "";
}

function layoutIndex(layouts, id) {
  for (var i = 0; i < (layouts || []).length; i++) {
    if (layouts[i].id === id) return i;
  }
  return -1;
}

// Which sentence the panel shows when it cannot draw pads. A key, not a
// sentence: the strings live in `i18n/`, one file per language.
function stateKey(ok, reason, loading) {
  if (ok) return "";
  if (loading || reason === "") return "state.loading";
  if (reason === "no-route") return "state.noRoute";
  if (reason === "bad-answer") return "state.badAnswer";
  if (reason === "error") return "state.error";
  if (reason === "helper") return "state.helper";
  // `unreachable` and `timeout` are the same thing to a person: nothing answered.
  return "state.noServer";
}

// Which sentence a refused change shows. The server's own words are in the
// language stored in its config; the panel speaks the shell's, so it says its own.
function flashKeyFor(reason) {
  if (reason === "refused") return "flash.refused";
  if (reason === "gone") return "flash.gone";
  return "flash.offline";
}

// Which sentence a stop that did not happen shows. A server that does not know the
// route is older than this panel, and one that refused a local client is answering
// a rule of its own; neither is «sin conexión», which is why they are told apart.
function stopFlashFor(reason) {
  if (reason === "no-route") return "flash.older";
  if (reason === "not-local") return "flash.notLocal";
  if (reason === "refused") return "flash.refused";
  return "flash.offline";
}

if (typeof module !== "undefined") {
  module.exports = {
    COLOURS: COLOURS,
    padColour: padColour,
    same: same,
    padsFrom: padsFrom,
    layoutsFrom: layoutsFrom,
    parseSnapshot: parseSnapshot,
    parseWrite: parseWrite,
    parseShutdown: parseShutdown,
    padById: padById,
    layoutName: layoutName,
    layoutIndex: layoutIndex,
    stateKey: stateKey,
    flashKeyFor: flashKeyFor,
    stopFlashFor: stopFlashFor
  };
}
