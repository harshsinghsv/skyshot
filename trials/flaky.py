"""A bad connection: passes model requests on to NVIDIA, but spoils about half of them.

    python3 trials/flaky.py PORT      then set FLAKY=1 for run.py
"""
import http.client
import random
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HOST = "integrate.api.nvidia.com"
CHANCE = random.Random(7)
FAULTS = [("hang", .20), ("busy", .13), ("drop", .10), ("cut", .08), ("freeze", .12)]
count = {}
lock = threading.Lock()


def fault():
    with lock:
        roll = CHANCE.random()
        kind = "fine"
        for name, share in FAULTS:
            if roll < share:
                kind = name
                break
            roll -= share
        count[kind] = count.get(kind, 0) + 1
        print(count, file=sys.stderr, flush=True)
        return kind


class Proxy(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        self.pass_on("fine", b"")

    def do_POST(self):
        self.pass_on(fault(), self.rfile.read(int(self.headers.get("content-length", 0))))

    def pass_on(self, kind, body):
        self.close_connection = True
        if kind == "hang":
            time.sleep(90)
            return
        if kind == "drop":
            return
        if kind == "busy":
            self.send_response(503)
            self.end_headers()
            self.wfile.write(b'{"error":{"message":"overloaded"}}')
            return
        up = http.client.HTTPSConnection(HOST, timeout=90)
        heads = {k: v for k, v in self.headers.items() if k.lower() in ("authorization", "content-type", "accept")}
        try:
            up.request(self.command, self.path, body or None, heads)
            r = up.getresponse()
            self.send_response(r.status)
            self.send_header("content-type", r.getheader("content-type", "application/json"))
            # Promised, so that stopping early is seen as a broken connection.
            self.send_header("transfer-encoding", "chunked")
            self.end_headers()
            sent = 0
            while part := r.read1(4096):
                self.wfile.write(b"%x\r\n%s\r\n" % (len(part), part))
                self.wfile.flush()
                sent += len(part)
                if kind == "freeze" and sent > 300:
                    # Silent, but the line stays open, with the signs of life servers send.
                    for _ in range(30):
                        time.sleep(5)
                        self.wfile.write(b"8\r\n: ping\n\n\r\n")
                        self.wfile.flush()
                    return
                if kind == "cut" and sent > 1500:
                    return
            self.wfile.write(b"0\r\n\r\n")
        except OSError:
            pass
        finally:
            up.close()


class Server(ThreadingHTTPServer):
    daemon_threads = True


if __name__ == "__main__":
    Proxy.protocol_version = "HTTP/1.1"
    Server(("127.0.0.1", int(sys.argv[1])), Proxy).serve_forever()
