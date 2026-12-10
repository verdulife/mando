#!/usr/bin/env python3
"""The panel's own decisions, checked without a compositor and without Mando.

A toggle that jumps back, a pad that leaves behind an open page, a server that is
not there: none of these are visible in a screenshot and none of them should rest
on somebody trying it. `tests/qml/shell.qml` drives the real `Panel.qml` against
stub servers this file starts, and this reports what it found.

Needs quickshell and Omarchy's `qs.Commons` / `qs.Ui`, which the harness links in;
a check that cannot run fails rather than passing quietly.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
# CI or another machine can point this at a checkout of Omarchy's `shell/`.
SHELL = Path(os.environ.get("OMARCHY_SHELL", "/usr/share/omarchy/shell"))

sys.path.insert(0, str(ROOT / "tools"))
import stub_server  # noqa: E402  (the path above is what makes this importable)

if shutil.which("quickshell") is None:
    raise SystemExit("quickshell is not installed; the panel's logic cannot be checked")
if not SHELL.is_dir():
    raise SystemExit("Omarchy's shell modules are not at " + str(SHELL) + "; set OMARCHY_SHELL")

# The harness cannot end its own process — Quickshell does not wire Qt.exit — so
# it is given a moment and then read, exactly as the reference plugin does.
env = dict(os.environ, QT_QPA_PLATFORM="offscreen")
env.pop("WAYLAND_DISPLAY", None)
env.pop("DISPLAY", None)
# Omarchy sets QT_QPA_PLATFORMTHEME=gtk3, and that theme opens a GTK display of
# its own even under offscreen; with no display it fails before the first check.
env.pop("QT_QPA_PLATFORMTHEME", None)

# ---- The servers the panel has to survive ----------------------------------
# One stub per case, each on its own port: a server with a pad, one with none,
# one too old to have /api/clients, one whose answer is not JSON. The last port
# is the one that answered here once and is closed by the time the panel reads it.
stubs = {
    "PORT": stub_server.start("normal"),
    "EMPTY_PORT": stub_server.start("empty"),
    "LEGACY_PORT": stub_server.start("legacy"),
    "BROKEN_PORT": stub_server.start("broken"),
}
gone = stub_server.start("normal")
dead_port = gone.port
gone.stop()

try:
    for name, stub in stubs.items():
        env["MANDO_TEST_" + name] = str(stub.port)
    env["MANDO_TEST_DEAD_PORT"] = str(dead_port)

    # Built here rather than committed: `qs.Commons` and `qs.Ui` resolve against
    # the config root, and a published plugin must carry no link into /usr/share.
    with tempfile.TemporaryDirectory(prefix="mando-panel-qml-") as directory:
        harness = Path(directory)
        shutil.copy(ROOT / "tests/qml/shell.qml", harness / "shell.qml")
        for name in ("Service.qml", "Model.js", "Helmet.qml", "mando_status.py",
                     "mando-symbolic.svg"):
            shutil.copy(ROOT / name, harness / name)
        shutil.copytree(ROOT / "i18n", harness / "i18n")
        # The panel under another name: `Panel.qml` extends qs.Ui's Panel, and a
        # Panel.qml beside it would resolve that name to itself.
        shutil.copy(ROOT / "Panel.qml", harness / "BarPanel.qml")
        (harness / "Commons").symlink_to(SHELL / "Commons")
        # qs.Ui as Omarchy ships it, but for KeyboardPanel: the panel's popup is a
        # layer shell window, which has no backend offscreen, so a plain Item with
        # the same properties takes its place.
        shutil.copytree(SHELL / "Ui", harness / "Ui", symlinks=True)
        shutil.copy(ROOT / "tests/qml/KeyboardPanel.qml", harness / "Ui/KeyboardPanel.qml")
        # And for PopupCard, the menu's window: a popup window and a Hyprland focus
        # grab have no backend offscreen either, and the rows do not need one.
        shutil.copy(ROOT / "tests/qml/PopupCard.qml", harness / "Ui/PopupCard.qml")
        # Quickshell keeps per-instance state in the runtime directory; a private
        # one also works where the session has none.
        runtime = harness / "runtime"
        runtime.mkdir(mode=0o700)
        env["XDG_RUNTIME_DIR"] = str(runtime)

        shell = subprocess.Popen(
            ["quickshell", "-p", str(harness), "--no-color"],
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            env=env,
        )
        timer = threading.Timer(60, shell.kill)
        timer.start()
        lines = []
        try:
            for line in shell.stdout:
                lines.append(line)
                if re.search(r"qml:\s+(ALL OK|\d+ FAILED)", re.sub(r"\x1b\[[0-9;]*m", "", line)):
                    break
        finally:
            timer.cancel()
            shell.kill()
            shell.wait()
        output = "".join(lines)
finally:
    for stub in stubs.values():
        stub.stop()

plain = re.sub(r"\x1b\[[0-9;]*m", "", output)
# Quickshell prefixes each line with its own level and category.
checks = re.findall(r"qml:\s+(ok|FAIL)\s+(.*?)\s*$", plain, re.MULTILINE)
failed = [name for state, name in checks if state == "FAIL"]

assert checks, "the harness produced no checks:\n" + plain[-3000:]
# Name what broke before complaining that the run was incomplete: a failed check
# is the useful message, and it is also why the run did not reach "ALL OK".
assert not failed, "failed: " + "; ".join(failed) + "\n" + plain[-3000:]
assert "ALL OK" in plain, "the harness did not finish:\n" + plain[-3000:]

# The panel's side of the round-trip is the answer it draws; the stub's side is
# what actually arrived. Both, or it is not a round-trip.
writes = [write for stub in (stubs["PORT"],) for write in stub.state.writes]
assert {"playerId": 1, "patch": {"soundEnabled": False}} in writes, writes
assert {"playerId": 1, "patch": {"soundEnabled": True}} in writes, writes
assert {"playerId": 1, "patch": {"layout": "arcade-buttons"}} in writes, writes

# «Salir» really left the widget: one stop arrived at the stub, as a POST with the
# JSON body the route only accepts, and no second one followed it.
assert stubs["PORT"].state.shutdowns == 1, stubs["PORT"].state.shutdowns
assert ("POST", "/api/shutdown") in stubs["PORT"].state.requests, stubs["PORT"].state.requests
assert stubs["PORT"].state.shutdown_types[-1].startswith("application/json"), (
    stubs["PORT"].state.shutdown_types
)

print(json.dumps({"qml_checks": len(checks), "failed": 0, "writes": len(writes),
                  "shutdowns": stubs["PORT"].state.shutdowns}))
