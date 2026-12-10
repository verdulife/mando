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

# ---- The helmet is the tray's helmet --------------------------------------
# `Helmet.qml` carries the paths of `mando-symbolic.svg` because a bar widget has
# to paint the mark in the bar's own colour, and an SVG file cannot be tinted by
# QML. Two copies, one drawing: this is what keeps them the same shape.

helmet = (ROOT / "Helmet.qml").read_text()
built_paths = ["".join(re.findall(r'"([^"]*)"', block, re.S))
               for block in re.findall(r"path: (.*?)\n        \}", helmet, re.S)]
assert len(built_paths) == 3, "Helmet.qml no longer draws the artwork's three paths"
box = re.search(r"readonly property real artworkLeft: (\S+)\n  readonly property real artworkTop: (\S+)\n"
                r"  readonly property real artworkWidth: (\S+)\n  readonly property real artworkHeight: (\S+)", helmet)
assert box, "Helmet.qml no longer states the artwork's box"
SYMBOLIC = ROOT.parents[2] / "crates/mando-app/assets/mando-symbolic.svg"
if SYMBOLIC.is_file():
    drawn = SYMBOLIC.read_text()
    assert re.search(r'viewBox="([^"]+)"', drawn).group(1).split() == [group for group in box.groups()], box.groups()
    assert built_paths == re.findall(r'<path[^>]*\sd="([^"]+)"', drawn), (
        "Helmet.qml and crates/mando-app/assets/mando-symbolic.svg no longer draw the same helmet"
    )
else:
    print("helmet: no " + str(SYMBOLIC) + ", compared against nothing")

# ---- Pad names are data, never markup --------------------------------------
# The panel draws what the server stores, and a device name can be anything. Every
# `Text` in it therefore has to say so; `Text.AutoText` would load an <img> the
# name asked for. Counted rather than trusted, so a Text added later fails here.
panel_source = (ROOT / "Panel.qml").read_text()
typed = len(re.findall(r"^\s*Text \{", panel_source, re.MULTILINE))
plain = panel_source.count("textFormat: Text.PlainText")
assert typed == plain, ("a Text in Panel.qml does not set textFormat: Text.PlainText", typed, plain)

print(json.dumps({"contract": True, "helper": str(HELPER), "palette": len(colours),
                  "helmet_paths": len(built_paths), "plain_texts": plain}))
