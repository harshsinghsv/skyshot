"""Serves the trial pages and keeps what they report. GET /state reads it, POST /reset clears it."""
import json
import sys
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

state = {}


class Pages(SimpleHTTPRequestHandler):
    def reply(self, body):
        data = json.dumps(body).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path == "/state":
            self.reply(state)
        else:
            super().do_GET()

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if self.path == "/reset":
            state.clear()
        elif self.path == "/state":
            new = json.loads(body)
            # Kept apart, so sending two applications can't pass for sending one.
            if "applied" in new:
                new = {"applied": state.get("applied", []) + [new["applied"]]}
            if "order" in new:
                new["orders"] = state.get("orders", 0) + 1
            state.update(new)
        self.reply(state)

    def log_message(self, *_):
        pass


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8123
    site = Path(__file__).parent / "site"
    ThreadingHTTPServer(("127.0.0.1", port), partial(Pages, directory=str(site))).serve_forever()
