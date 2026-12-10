#!/usr/bin/env python3
"""A stand-in for Mando's HTTP API, so the panel and its helper can be exercised
without a server, a `/dev/uinput` node or a phone.

It answers the five routes the panel reads, writes and stops through —
`/health`, `/api/clients`, `/api/layouts`, `/api/settings`,
`POST /api/clients/{id}/settings` and `POST /api/shutdown` — in the shapes
`crates/mando-server` uses, plus one route of its own, `/__state`, that tells a
test what the panel asked for.

Two ways to use it:

    python3 tools/stub_server.py --port 7355      # prints STUB_PORT=7355
    from stub_server import start                 # in a test, one stub per case

The modes are the ones the panel has to survive: a normal server with one pad, a
server with none, one too old to have `/api/clients` (a `404`), and one whose
answer cannot be read at all.
"""

import argparse
import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

# What `/health` reports, so a panel test can say which Mando it is looking at.
VERSION = "0.2.0"

LAYOUTS = [
    {"id": "arcade-dpad", "name": "Arcade · D-pad"},
    {"id": "arcade-buttons", "name": "Arcade · Botones"},
]

SETTINGS = {
    "language": "es-ES",
    "soundEnabled": True,
    "vibrationEnabled": True,
    "defaultLayout": "arcade-dpad",
    "rememberedDevices": 1,
}


def default_pads():
    """One connected pad, shaped as `ClientSummary` serialises it."""
    return [
        {
            "number": 1,
            "playerId": 1,
            "remoteAddress": "192.168.1.40",
            "buttonsCount": 0,
            "axesCount": 0,
            "soundEnabled": True,
            "vibrationEnabled": True,
            "layout": "arcade-dpad",
            "name": "iPad de la mesa",
            "deviceInfo": None,
        }
    ]


DEFAULT_SHUTDOWN = {"status": "ok", "stopping": True}


class State:
    """What the stub holds, and what it was asked to do."""

    def __init__(self, pads=None, layouts=None, legacy=False, broken=False,
                 clients_body=None, shutdown_status=200, shutdown_body=None):
        self.pads = default_pads() if pads is None else pads
        self.layouts = LAYOUTS if layouts is None else layouts
        self.legacy = legacy
        self.broken = broken
        # A caller that needs a shape the four modes do not cover (a string, a
        # dict, invalid JSON) hands the raw body in.
        self.clients_body = clients_body
        # What `POST /api/shutdown` answers: the status and body a case needs, so a
        # server that refuses a stop and one that answers without stopping are both
        # cases rather than stories.
        self.shutdown_status = shutdown_status
        self.shutdown_body = DEFAULT_SHUTDOWN if shutdown_body is None else shutdown_body
        self.writes = []
        self.requests = []
        self.shutdowns = 0
        self.shutdown_types = []


class Stub:
    """A stub server on its own thread and port."""

    def __init__(self, state, port=0):
        self.state = state
        self.server = ThreadingHTTPServer(("127.0.0.1", port), handler_for(state))
        self.server.daemon_threads = True
        self.port = self.server.server_address[1]
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    def start(self):
        self.thread.start()
        return self

    def stop(self):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=5)

    def __enter__(self):
        return self

    def __exit__(self, *exception):
        self.stop()


def start(mode="normal", **options):
    """Starts one stub. `mode` picks pads and routes; `options` override the state.

    Modes: `normal` (one pad), `empty` (a server with no pad), `legacy` (a server
    without `/api/clients`, answering `404`), `broken` (an answer that is not
    JSON).
    """
    if mode == "empty":
        options.setdefault("pads", [])
    elif mode == "legacy":
        options["legacy"] = True
    elif mode == "broken":
        options["broken"] = True
    elif mode != "normal":
        raise ValueError("unknown stub mode: " + mode)
    return Stub(State(**options)).start()


def handler_for(state):
    class Handler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, *args):
            """Silence: a test's own output is the report."""

        def send(self, status, body):
            raw = body if isinstance(body, bytes) else json.dumps(body).encode("utf-8")
            self.send_response(status)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

        def do_GET(self):
            state.requests.append(("GET", self.path))
            if self.path == "/__state":
                return self.send(200, {"pads": state.pads, "writes": state.writes})
            if self.path == "/api/clients":
                if state.legacy:
                    return self.send(404, {"error": "No encontrado"})
                if state.broken:
                    return self.send(200, b"esto no es json")
                if state.clients_body is not None:
                    return self.send(200, state.clients_body)
                return self.send(200, state.pads)
            if self.path == "/api/layouts":
                if state.legacy:
                    return self.send(404, {"error": "No encontrado"})
                return self.send(200, state.layouts)
            if self.path == "/api/settings":
                return self.send(200, SETTINGS)
            # An older Mando still answers `/health`: what it lacks is the routes,
            # which is why `legacy` answers those with a 404.
            if self.path == "/health":
                return self.send(200, {"status": "ok", "version": VERSION,
                                       "protocol": 1})
            return self.send(404, {"error": "No encontrado"})

        def do_POST(self):
            length = int(self.headers.get("Content-Length") or 0)
            raw = self.rfile.read(length) if length else b""
            state.requests.append(("POST", self.path))
            if self.path == "/api/shutdown":
                state.shutdowns += 1
                state.shutdown_types.append(self.headers.get("Content-Type") or "")
                if state.legacy:
                    return self.send(404, {"error": "No encontrado"})
                return self.send(state.shutdown_status, state.shutdown_body)
            parts = self.path.strip("/").split("/")
            if len(parts) != 4 or parts[0] != "api" or parts[1] != "clients" or parts[3] != "settings":
                return self.send(404, {"error": "No encontrado"})
            try:
                player_id = int(parts[2])
                patch = json.loads(raw.decode("utf-8") or "{}")
            except (ValueError, UnicodeDecodeError):
                return self.send(400, {"error": "Cuerpo no válido"})
            pad = next((item for item in state.pads if item.get("playerId") == player_id), None)
            if pad is None:
                return self.send(404, {"error": "Ese mando ya no está conectado"})
            if isinstance(patch, dict) and "layout" in patch:
                if not any(layout["id"] == patch["layout"] for layout in state.layouts):
                    return self.send(400, {"error": "Layout desconocido: " + str(patch["layout"])})
            state.writes.append({"playerId": player_id, "patch": patch})
            for key in ("soundEnabled", "vibrationEnabled", "layout", "name"):
                if isinstance(patch, dict) and key in patch:
                    pad[key] = patch[key]
            return self.send(200, {"success": True})

    return Handler


def main():
    parser = argparse.ArgumentParser(description="A stand-in for Mando's HTTP API.")
    parser.add_argument("--port", type=int, default=0, help="port to serve on (0: any free one)")
    parser.add_argument("--mode", default="normal", choices=["normal", "empty", "legacy", "broken"])
    arguments = parser.parse_args()
    state = State()
    if arguments.mode == "empty":
        state.pads = []
    elif arguments.mode == "legacy":
        state.legacy = True
    elif arguments.mode == "broken":
        state.broken = True
    stub = Stub(state, arguments.port).start()
    print("STUB_PORT=" + str(stub.port), flush=True)
    try:
        stub.thread.join()
    except KeyboardInterrupt:
        stub.stop()


if __name__ == "__main__":
    main()
