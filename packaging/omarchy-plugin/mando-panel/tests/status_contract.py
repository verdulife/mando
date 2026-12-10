#!/usr/bin/env python3
"""`mando_status.py` against a stub server: the contract the panel reads.

Runs standalone, with no Mando, no phone and no compositor. If this passes, the
helper names every pad the server reports, carries a change there and back, and
turns each way the server can be missing into a reason the panel can say out
loud. Needs only Python.
"""

import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
HELPER = ROOT / "mando_status.py"
# The palette the panel paints each pad number with lives in the panel's own
# sheet; the plugin copies it, and this is what keeps the copy honest.
STYLES = ROOT.parents[2] / "web/styles-input.css"

sys.path.insert(0, str(ROOT / "tools"))
import stub_server  # noqa: E402  (the path above is what makes this importable)


def run(*arguments, env=None):
    """The helper, as the panel runs it: isolated, one JSON object on stdout."""
    out = subprocess.run(
        [sys.executable, "-I", str(HELPER), *arguments],
        capture_output=True,
        text=True,
        env=dict(os.environ, **(env or {})),
        timeout=20,
    )
    assert out.returncode == 0, (out.returncode, out.stderr)
    # Exactly one JSON object and nothing else: the panel parses stdout whole.
    assert out.stdout.count("\n") == 1, repr(out.stdout)
    return json.loads(out.stdout)


def snapshot(port, env=None):
    return run("snapshot", "--port", str(port), env=env)


def write(port, *arguments):
    return run("set", "--port", str(port), *arguments)


# ---- A server with one pad -------------------------------------------------

with stub_server.start() as stub:
    answer = snapshot(stub.port)
    assert answer["ok"] is True, answer
    assert answer["port"] == stub.port, answer
    assert answer["baseUrl"] == "http://localhost:" + str(stub.port), answer
    # The menu names the version, so the snapshot carries what `/health` says.
    assert answer["version"] == stub_server.VERSION, answer
    assert [pad["playerId"] for pad in answer["pads"]] == [1], answer
    pad = answer["pads"][0]
    assert (pad["number"], pad["name"], pad["layout"]) == (1, "iPad de la mesa", "arcade-dpad"), pad
    assert (pad["soundEnabled"], pad["vibrationEnabled"]) == (True, True), pad
    assert [layout["id"] for layout in answer["layouts"]] == ["arcade-dpad", "arcade-buttons"], answer
    assert answer["defaultLayout"] == "arcade-dpad", answer

    # A toggle goes to the server and comes back in the next snapshot: the panel
    # never reports a value the server did not accept.
    assert write(stub.port, "--player-id", "1", "--sound", "false")["ok"] is True
    assert stub.state.writes[-1] == {"playerId": 1, "patch": {"soundEnabled": False}}, stub.state.writes
    assert snapshot(stub.port)["pads"][0]["soundEnabled"] is False
    assert write(stub.port, "--player-id", "1", "--vibration", "false")["ok"] is True
    assert stub.state.writes[-1]["patch"] == {"vibrationEnabled": False}, stub.state.writes
    assert write(stub.port, "--player-id", "1", "--layout", "arcade-buttons")["ok"] is True
    assert stub.state.writes[-1]["patch"] == {"layout": "arcade-buttons"}, stub.state.writes
    assert snapshot(stub.port)["pads"][0]["layout"] == "arcade-buttons"

    # A pad that left while the panel was open, and a layout the catalogue cannot
    # serve, are different answers: the panel says a different sentence for each.
    gone = write(stub.port, "--player-id", "9", "--sound", "true")
    assert (gone["ok"], gone["reason"]) == (False, "gone"), gone
    refused = write(stub.port, "--player-id", "1", "--layout", "no-existe")
    assert (refused["ok"], refused["reason"]) == (False, "refused"), refused

# ---- Stopping the server ---------------------------------------------------
# «Salir» is the only way to stop Mando without a terminal, and the helper is what
# actually reaches the route. Every answer the server can give is a case here, so
# the menu has a sentence for each instead of a silent click.

with stub_server.start() as stub:
    stopped = run("shutdown", "--port", str(stub.port))
    assert (stopped["ok"], stopped["stopping"]) == (True, True), stopped
    assert stub.state.shutdowns == 1, stub.state.shutdowns
    # What arrived is what the route reads: a POST, and a JSON body. Anything else
    # is refused by the server, so the helper must not send it.
    assert ("POST", "/api/shutdown") in stub.state.requests, stub.state.requests
    assert stub.state.shutdown_types[-1].startswith("application/json"), stub.state.shutdown_types

# Only a client of this machine may stop the server; one that says so is told
# apart from a server that is not there at all.
with stub_server.start(shutdown_status=403) as stub:
    answer = run("shutdown", "--port", str(stub.port))
    assert (answer["ok"], answer["reason"]) == (False, "not-local"), answer

# A server older than the route does not know it exists.
with stub_server.start("legacy") as stub:
    answer = run("shutdown", "--port", str(stub.port))
    assert (answer["ok"], answer["reason"]) == (False, "no-route"), answer

# An answer that says `ok` without `stopping` is not a stop: the menu must not
# report that Mando is going down when nothing is.
with stub_server.start(shutdown_body={"status": "ok"}) as stub:
    answer = run("shutdown", "--port", str(stub.port))
    assert (answer["ok"], answer["reason"]) == (False, "refused"), answer

# ---- A server with no pad --------------------------------------------------

with stub_server.start("empty") as stub:
    answer = snapshot(stub.port)
    assert answer["ok"] is True and answer["pads"] == [], answer

# ---- A server too old to have the routes -----------------------------------

with stub_server.start("legacy") as stub:
    answer = snapshot(stub.port)
    assert (answer["ok"], answer["reason"]) == (False, "no-route"), answer
    # One sentence per case: the panel needs to tell this from an absent server.
    assert answer["detail"] != "", answer

# ---- An answer nobody can read ---------------------------------------------

with stub_server.start("broken") as stub:
    answer = snapshot(stub.port)
    assert (answer["ok"], answer["reason"]) == (False, "bad-answer"), answer

with stub_server.start(clients_body=json.dumps({"pads": []}).encode()) as stub:
    answer = snapshot(stub.port)
    assert (answer["ok"], answer["reason"]) == (False, "bad-answer"), answer

# ---- No server at all ------------------------------------------------------
# A port that answered once and no longer does: refused, not waited out.
with stub_server.start() as stub:
    dead = stub.port
assert snapshot(dead)["reason"] in ("unreachable", "timeout"), snapshot(dead)
assert run("shutdown", "--port", str(dead))["reason"] in ("unreachable", "timeout")

# ---- Names the server was told to store ------------------------------------
# The panel draws names, so what it gets has to be bounded, plain and literal:
# markup stays text, control characters go, and a name cannot be a novel.

hostile = "<img src=x onerror=alert(1)>" + "a" * 400 + "\u0007\tfin"
with stub_server.start(pads=[dict(stub_server.default_pads()[0], name=hostile)]) as stub:
    pad = snapshot(stub.port)["pads"][0]
    assert "<img" in pad["name"], pad
    assert len(pad["name"]) <= 60, len(pad["name"])
    assert all(ord(character) >= 0x20 for character in pad["name"]), repr(pad["name"])

with stub_server.start(pads=[{"playerId": "uno", "number": None, "name": 3}]) as stub:
    assert snapshot(stub.port)["pads"] == [], snapshot(stub.port)

# ---- The port, when the caller does not give one ---------------------------

with stub_server.start() as stub:
    answer = run("snapshot", env={"MANDO_PORT": str(stub.port)})
    assert (answer["ok"], answer["port"]) == (True, stub.port), answer

# ---- The palette is the panel's --------------------------------------------
# The plugin carries the eight tones because a bar widget cannot read the sheet;
# a test is what stops the copy from drifting away from `web/styles-input.css`.

model = (ROOT / "Model.js").read_text()
copied = re.search(r"COLOURS\s*=\s*\[(.*?)\]", model, re.S)
assert copied, "Model.js no longer holds the pad palette in COLOURS"
colours = re.findall(r"#[0-9a-fA-F]{6}", copied.group(1))
assert len(colours) == 8, colours
if STYLES.is_file():
    painted = re.findall(r"--color-pad-([1-8]):\s*(#[0-9a-fA-F]{6});", STYLES.read_text())
    assert [colour.lower() for _, colour in painted] == [colour.lower() for colour in colours], (
        "the panel's pad palette and web/styles-input.css disagree",
        painted,
        colours,
    )
else:
    # Said out loud rather than passed in silence: outside a Mando checkout there
    # is nothing to compare against, and claiming otherwise would be a lie.
    print("palette: no " + str(STYLES) + ", compared against nothing")

# ---- The mark is the tray's artwork, shipped ------------------------------
# The tray draws the helmet from `crates/mando-app/assets/mando-symbolic.svg`, and
# `scripts/generate-tray-icons.sh` rasterises the very same drawing out of
# `web/logo.svg` into the pixel maps it embeds. The plugin ships a copy of that file
# and draws it: not its paths, not a redrawing. Three pins keep it that mark — the
# copy is the file, the file is the drawing the maps come from, and the QML points
# at the file instead of carrying a second copy of the geometry.

MARK = ROOT / "mando-symbolic.svg"
SYMBOLIC = ROOT.parents[2] / "crates/mando-app/assets/mando-symbolic.svg"
LOGO = ROOT.parents[2] / "web/logo.svg"

assert MARK.is_file(), "the plugin no longer ships mando-symbolic.svg: " + str(MARK)
mark = MARK.read_text()
helmet = (ROOT / "Helmet.qml").read_text()

assert 'mando-symbolic.svg' in helmet, "Helmet.qml no longer draws the shipped file"
assert "Image {" in helmet, "Helmet.qml no longer draws the artwork as an image"
assert "PathSvg" not in helmet and "path:" not in helmet, (
    "Helmet.qml draws paths of its own again instead of the shipped file")
# The ink is black on purpose: it is the colour a mask and a light bar both want,
# and `Helmet.qml` decides when the bar's foreground has to replace it.
assert mark.count('fill="#000000"') == 3, mark[:200]
mark_paths = re.findall(r'<path[^>]*\sd="([^"]+)"', mark)
assert len(mark_paths) == 3, "the shipped mark no longer draws three paths"

if SYMBOLIC.is_file() and LOGO.is_file():
    # The same file the tray publishes, byte for byte, so it cannot drift.
    assert MARK.read_bytes() == SYMBOLIC.read_bytes(), (
        "the plugin's mando-symbolic.svg is not the file the tray publishes")
    # And the drawing the pixel maps are rasterised from: the same three paths,
    # inside the square canvas the generator derives from `web/logo.svg`'s box.
    logo = LOGO.read_text()
    assert mark_paths == re.findall(r'<path[^>]*\sd="([^"]+)"', logo), (
        "the shipped mark and web/logo.svg no longer draw the same helmet")
    box = re.search(r'viewBox="([-\d.]+) ([-\d.]+) ([-\d.]+) ([-\d.]+)"', logo)
    assert box, "web/logo.svg no longer states its box"
    x, y, width, height = (float(value) for value in box.groups())
    side = round(max(width, height) * 1.12)
    canvas = [round(x - (side - width) / 2), round(y - (side - height) / 2), side, side]
    drawn_box = re.search(r'viewBox="([^"]+)"', mark)
    assert drawn_box, "the shipped mark states no box"
    assert [float(value) for value in drawn_box.group(1).split()] == canvas, (
        "the shipped mark's box is not the square canvas the pixel maps are drawn in",
        drawn_box.group(1),
        canvas,
    )
else:
    print("mark: no " + str(SYMBOLIC) + " or " + str(LOGO) + ", compared against nothing")

# ---- Pad names are data, never markup --------------------------------------
# The panel draws what the server stores, and a device name can be anything. Every
# `Text` in it therefore has to say so; `Text.AutoText` would load an <img> the
# name asked for. Counted rather than trusted, so a Text added later fails here.
panel_source = (ROOT / "Panel.qml").read_text()
typed = len(re.findall(r"^\s*Text \{", panel_source, re.MULTILINE))
plain = panel_source.count("textFormat: Text.PlainText")
assert typed == plain, ("a Text in Panel.qml does not set textFormat: Text.PlainText", typed, plain)

print(json.dumps({"contract": True, "helper": str(HELPER), "palette": len(colours),
                  "mark_paths": len(mark_paths), "plain_texts": plain}))
