#!/usr/bin/env python3
"""One snapshot of Mando for the Omarchy bar panel, the writes it asks for, and
the one way it can be stopped.

Self-contained on purpose: Omarchy loads this plugin on its own, so nothing here
imports from the Mando tree. It speaks the five HTTP routes the panel needs over
loopback and nothing else, with a deadline on every read and a ceiling on every
answer, because what the server says is data the panel will draw.

    mando_status.py snapshot [--port P]
    mando_status.py set [--port P] --player-id N (--sound V | --vibration V | --layout ID)
    mando_status.py shutdown [--port P]

One JSON object goes to stdout and nothing else; diagnostics go to stderr. A
failed read is a snapshot with `"ok": false` and a `reason` the panel turns into
a sentence — `unreachable`, `timeout`, `no-route`, `bad-answer`, `error` — and a
refused write carries `refused` (the server said no) or `gone` (that pad is not
connected any more). A stop the server would not take carries `not-local` (it only
stops for a client of its own machine), `no-route` (older than this plugin) or
`refused`. The process exits 0 whenever it produced an answer.
"""

import json
import os
import socket
import sys
import urllib.error
import urllib.request

# Every request is local: a server that needs longer than this is a server the
# panel should say it cannot reach rather than wait for.
TIMEOUT = 1.5
# Ceilings on what a server can hand a bar widget. Both are far above anything
# Mando answers and far below anything that would tie the shell up.
MAX_BYTES = 64 * 1024
MAX_PADS = 32
MAX_LAYOUTS = 200
MAX_TEXT = 60
DEFAULT_PORT = 7355


def answer(failure, **fields):
    """One answer for stdout: the fields, or the failure that stopped the read."""
    if failure is not None:
        failure = dict(failure)
        failure["ok"] = False
        return failure
    payload = {"ok": True}
    payload.update(fields)
    return payload


def fail(reason, port, detail):
    return {"ok": False, "reason": reason, "port": port, "detail": detail}


def text(value):
    """A string the panel can draw: no control characters, and never a novel."""
    if not isinstance(value, str):
        return ""
    cleaned = "".join(character for character in value if ord(character) >= 0x20)
    return cleaned.strip()[:MAX_TEXT].strip()


def integer(value):
    """A whole number the panel can address a pad by, or `None`."""
    if isinstance(value, bool) or not isinstance(value, int):
        return None
    return value


def read_json(port, path, body=None):
    """(payload, failure). The failure names what stopped the read, never a guess."""
    url = "http://127.0.0.1:" + str(port) + path
    data = None
    headers = {"Accept": "application/json"}
    if body is not None:
        data = json.dumps(body).encode("utf-8")
        headers["Content-Type"] = "application/json"
    request = urllib.request.Request(
        url, data=data, headers=headers, method="POST" if data is not None else "GET"
    )
    try:
        with urllib.request.urlopen(request, timeout=TIMEOUT) as response:
            raw = response.read(MAX_BYTES + 1)
    except urllib.error.HTTPError as error:
        try:
            detail = error.read(MAX_BYTES + 1).decode("utf-8", "replace")
        except OSError:
            detail = ""
        return None, {"reason": "http", "status": error.code, "detail": detail}
    except urllib.error.URLError as error:
        return None, transport_failure(port, path, error.reason)
    except (socket.timeout, TimeoutError):
        return None, fail("timeout", port, path + " no contestó en " + str(TIMEOUT) + " s")
    except OSError as error:
        return None, transport_failure(port, path, error)
    if len(raw) > MAX_BYTES:
        return None, fail("bad-answer", port, path + " contestó más de " + str(MAX_BYTES) + " bytes")
    try:
        return json.loads(raw.decode("utf-8")), None
    except (UnicodeDecodeError, ValueError):
        return None, fail("bad-answer", port, path + " no devolvió JSON")


def transport_failure(port, path, reason):
    """No answer at all: refused, timed out mid-read, or a name that does not resolve."""
    if isinstance(reason, (socket.timeout, TimeoutError)):
        return fail("timeout", port, path + " no contestó en " + str(TIMEOUT) + " s")
    return fail("unreachable", port, "No se pudo conectar con 127.0.0.1:" + str(port))


def route_failure(failure, port, path, missing, refused="error"):
    """A read that did not answer, in the words the panel needs.

    `missing` is what a `404` means for this route: a server too old to know it
    when reading, and a pad that is no longer connected when writing. `refused`
    is what a `400` means: a change the server would not take.
    """
    if failure["reason"] != "http":
        return fail(failure["reason"], port, failure.get("detail", ""))
    status = failure["status"]
    if status == 404:
        return fail(missing, port, path + " contestó 404")
    if status == 400:
        return fail(refused, port, path + " contestó 400")
    return fail("error", port, path + " contestó " + str(status))


def pads_from(clients):
    """The pads `/api/clients` reported, reduced to what the panel draws."""
    if not isinstance(clients, list):
        return None
    pads = []
    for entry in clients[:MAX_PADS]:
        if not isinstance(entry, dict):
            continue
        player_id = integer(entry.get("playerId"))
        number = integer(entry.get("number"))
        if player_id is None or number is None:
            continue
        pads.append(
            {
                "playerId": player_id,
                "number": number,
                "name": text(entry.get("name")),
                "layout": text(entry.get("layout")),
                "soundEnabled": entry.get("soundEnabled") is True,
                "vibrationEnabled": entry.get("vibrationEnabled") is True,
            }
        )
    return pads


def layouts_from(catalogue):
    """The catalogue `/api/layouts` reported, reduced to what the selector shows."""
    if not isinstance(catalogue, list):
        return None
    layouts = []
    for entry in catalogue[:MAX_LAYOUTS]:
        if not isinstance(entry, dict):
            continue
        identifier = text(entry.get("id"))
        if identifier == "":
            continue
        layouts.append({"id": identifier, "name": text(entry.get("name"))})
    return layouts


def snapshot(port):
    """Everything the panel draws from, in one answer."""
    # The version and the reachability of the server, in the cheapest answer it has.
    # The menu shows both, so a widget whose panel has never been opened still knows
    # which Mando it is looking at.
    health, failure = read_json(port, "/health")
    if failure is not None:
        return route_failure(failure, port, "/health", "no-route")
    version = text(health.get("version")) if isinstance(health, dict) else ""

    clients, failure = read_json(port, "/api/clients")
    if failure is not None:
        return route_failure(failure, port, "/api/clients", "no-route")
    pads = pads_from(clients)
    if pads is None:
        return fail("bad-answer", port, "/api/clients no devolvió una lista")

    catalogue, failure = read_json(port, "/api/layouts")
    if failure is not None:
        return route_failure(failure, port, "/api/layouts", "no-route")
    layouts = layouts_from(catalogue)
    if layouts is None:
        return fail("bad-answer", port, "/api/layouts no devolvió una lista")

    # The global defaults only add a caption to the selector, so a server that
    # cannot answer for them still gets its pads drawn.
    settings, failure = read_json(port, "/api/settings")
    default_layout = ""
    if failure is None and isinstance(settings, dict):
        default_layout = text(settings.get("defaultLayout"))

    return answer(
        None,
        port=port,
        baseUrl="http://localhost:" + str(port),
        version=version,
        pads=pads,
        layouts=layouts,
        defaultLayout=default_layout,
    )


def write(port, player_id, patch):
    """One change, carried to the server and answered as it answered."""
    if not patch:
        return fail("error", port, "no hay nada que cambiar")
    path = "/api/clients/" + str(player_id) + "/settings"
    payload, failure = read_json(port, path, patch)
    if failure is not None:
        return route_failure(failure, port, path, "gone", refused="refused")
    if not isinstance(payload, dict) or payload.get("success") is not True:
        return fail("refused", port, path + " no aceptó el cambio")
    return answer(None, port=port, playerId=player_id, patch=patch)


def shutdown(port):
    """Stop the server, and answer as it answered.

    The route only answers a loopback request, only a POST, and only one carrying a
    JSON body, so a browser page and a phone on the Wi-Fi cannot stop the server of
    the person at the desk. The request is the same graceful stop a signal runs, so
    the answer says the server is going down rather than that it is gone.
    """
    path = "/api/shutdown"
    payload, failure = read_json(port, path, {})
    if failure is not None:
        if failure["reason"] != "http":
            return fail(failure["reason"], port, failure.get("detail", ""))
        status = failure["status"]
        if status == 404:
            return fail("no-route", port, path + " contestó 404")
        if status == 403:
            return fail("not-local", port, path + " contestó 403")
        return fail("refused", port, path + " contestó " + str(status))
    if not isinstance(payload, dict) or payload.get("stopping") is not True:
        return fail("refused", port, path + " no aceptó la parada")
    return answer(None, port=port, stopping=True)


def parse(argv):
    """The arguments, read by hand: three flags and three commands."""
    if len(argv) < 2 or argv[1] not in ("snapshot", "set", "shutdown"):
        raise SystemExit("mando_status.py snapshot|set|shutdown [--port N] ...")
    mode = argv[1]
    options = {"port": port_from_environment(), "player": None, "patch": {}}
    index = 2
    while index < len(argv):
        flag = argv[index]
        if index + 1 >= len(argv):
            raise SystemExit("mando_status.py: falta el valor de " + flag)
        value = argv[index + 1]
        index += 2
        if flag == "--port":
            options["port"] = port_number(value)
        elif flag == "--player-id" and mode == "set":
            options["player"] = port_number(value)
        elif flag in ("--sound", "--vibration") and mode == "set":
            key = "soundEnabled" if flag == "--sound" else "vibrationEnabled"
            options["patch"][key] = boolean(value)
        elif flag == "--layout" and mode == "set":
            options["patch"]["layout"] = text(value)
        else:
            raise SystemExit("mando_status.py: opción desconocida: " + flag)
    if mode == "set" and options["player"] is None:
        raise SystemExit("mando_status.py set: falta --player-id")
    return mode, options


def port_from_environment():
    """Mando's port can be moved; `MANDO_PORT` is where it says so."""
    try:
        return port_number(os.environ.get("MANDO_PORT") or DEFAULT_PORT)
    except SystemExit:
        return DEFAULT_PORT


def port_number(value):
    try:
        number = int(str(value).strip())
    except ValueError:
        raise SystemExit("mando_status.py: no es un número: " + str(value))
    if not 1 <= number <= 65535:
        raise SystemExit("mando_status.py: no es un puerto: " + str(value))
    return number


def boolean(value):
    if str(value).strip().lower() in ("1", "true", "si", "sí", "yes", "on"):
        return True
    if str(value).strip().lower() in ("0", "false", "no", "off"):
        return False
    raise SystemExit("mando_status.py: no es sí o no: " + str(value))


def main(argv):
    mode, options = parse(argv)
    if mode == "snapshot":
        result = snapshot(options["port"])
    elif mode == "shutdown":
        result = shutdown(options["port"])
    else:
        result = write(options["port"], options["player"], options["patch"])
    # `allow_nan` off on principle: a snapshot full of NaN is not JSON.
    sys.stdout.write(json.dumps(result, ensure_ascii=False, allow_nan=False) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
