"""Every way a model's connection goes wrong, one at a time, with a made-up model instead of a real one.

    RUNNER=target/release/examples/task python3 trials/faults.py

Each fault hits the first request or two. SkyShot passes when it still gets to the end.
"""
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

TASK = os.environ["RUNNER"]
PORT = 8125
LIMIT = 90
DONE = '{"a":"done","say":"All fine."}\n'
asked, lock = {}, threading.Lock()


class Model(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def do_HEAD(self):
        self.send_response(200)
        self.send_header("content-length", "0")
        self.end_headers()

    def start(self):
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.send_header("transfer-encoding", "chunked")
        self.end_headers()

    def put(self, text):
        b = text.encode()
        self.wfile.write(b"%x\r\n%s\r\n" % (len(b), b))
        self.wfile.flush()

    def say(self, text, key="content"):
        self.put("data: " + json.dumps({"choices": [{"delta": {key: text}}]}) + "\n\n")

    def refuse(self, status, text):
        b = text.encode()
        self.send_response(status)
        self.send_header("content-length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)

    def silence(self, seconds):
        for _ in range(seconds):
            time.sleep(1)
            self.put(": ping\n\n")

    def do_POST(self):
        self.rfile.read(int(self.headers.get("content-length", 0)))
        self.close_connection = True
        kind = self.path.split("/")[1]
        with lock:
            n = asked[kind] = asked.get(kind, 0) + 1
        try:
            self.answer(kind, n)
        except OSError:
            pass

    def answer(self, kind, n):
        if kind == "freezes" and n == 1:
            self.start(); self.say('{"a":"type","t":"I would li'); return self.silence(200)
        if kind == "silent" and n == 1:
            time.sleep(200); return
        if kind == "silent-twice" and n <= 2:
            time.sleep(200); return
        if kind == "thinks-then-freezes" and n == 1:
            self.start(); self.say("Let me see", "reasoning_content"); return self.silence(200)
        if kind == "rambles" and n == 1:
            self.start()
            for _ in range(200):
                self.say("I wonder. "); time.sleep(1)
            return
        if kind == "drops" and n <= 2:
            return
        if kind == "cut" and n == 1:
            self.start(); self.say('{"a":"thi'); return
        if kind == "busy" and n <= 3:
            return self.refuse(503, '{"error":{"message":"overloaded"}}')
        if kind == "crowded" and n <= 12:
            return self.refuse(429, '{"status":429,"title":"Too Many Requests"}')
        if kind == "says-nothing" and n == 1:
            self.start(); self.put("data: [DONE]\n\n"); self.wfile.write(b"0\r\n\r\n"); return
        if kind == "missing-quote" and n == 1:
            self.start(); self.say('{"a":"think",t":"Hello."}\n' + DONE); self.wfile.write(b"0\r\n\r\n"); return
        self.start(); self.say(DONE); self.put("data: [DONE]\n\n"); self.wfile.write(b"0\r\n\r\n")


KINDS = ["fine", "freezes", "silent", "silent-twice", "thinks-then-freezes", "rambles", "drops", "cut", "busy", "crowded", "says-nothing", "missing-quote"]


def run(kind, results):
    folder = tempfile.mkdtemp()
    with open(folder + "/settings.json", "w") as f:
        json.dump({"bases": {"nvidia": f"http://models.test:{PORT}/{kind}/v1"}}, f)
    t = time.time()
    try:
        r = subprocess.run([TASK, "nvidia", "made-up", "Say hello"], capture_output=True, text=True, timeout=LIMIT, env={**os.environ, "SKYSHOT_CONFIG_DIR": folder, "NVIDIA_API_KEY": "none", "SKYSHOT_DEBUG": ""})
        last = (r.stdout.strip().splitlines() or [r.stderr[-200:]])[-1].strip() if " done:" in r.stdout else " | ".join(r.stdout.split("\n"))[-300:]
    except subprocess.TimeoutExpired:
        last = "still stuck"
    results[kind] = (" done:" in last, time.time() - t, last)


def main():
    with open("/etc/hosts", "a") as f:
        f.write("127.0.0.1 models.test\n")
    server = ThreadingHTTPServer(("127.0.0.1", PORT), Model)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    results = {}
    jobs = [threading.Thread(target=run, args=(k, results)) for k in (sys.argv[1:] or KINDS)]
    [j.start() for j in jobs]
    [j.join() for j in jobs]
    for k in sys.argv[1:] or KINDS:
        ok, took, last = results[k]
        print("RIGHT" if ok else "WRONG", f"{k:20} {took:5.1f} s  {last[:300]}", flush=True)
    sys.exit(not all(r[0] for r in results.values()))


if __name__ == "__main__":
    main()
