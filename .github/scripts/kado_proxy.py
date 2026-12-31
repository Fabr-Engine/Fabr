#!/usr/bin/env python3
"""Loopback OpenAI-compatible proxy for Kado.

Kado's commercial keys require a stable `safety_identifier` in every inference
request body. PR-Agent talks to an OpenAI-compatible endpoint through LiteLLM,
which does not expose that field, so this proxy forwards /v1 requests to
https://api.kado.so and injects the identifier into chat/responses bodies.
"""

import http.client
import json
import os
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

UPSTREAM_HOST = "api.kado.so"
PORT = int(os.environ.get("KADO_PROXY_PORT", "7878"))
SAFETY_IDENTIFIER = os.environ.get("KADO_SAFETY_IDENTIFIER", "pr-agent-fabr")
HOP_HEADERS = {
    "host",
    "content-length",
    "connection",
    "transfer-encoding",
    "expect",
    "keep-alive",
    "proxy-connection",
}


class KadoProxy(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, fmt, *args):
        sys.stderr.write("kado-proxy: " + (fmt % args) + "\n")

    def _send(self, status, body, headers=()):
        self.send_response(status)
        for key, value in headers:
            self.send_header(key, value)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def _forward(self, method):
        length = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(length) if length else b""
        if body and (
            self.path.endswith("/chat/completions") or self.path.endswith("/responses")
        ):
            try:
                payload = json.loads(body)
            except ValueError:
                payload = None
            if isinstance(payload, dict) and "safety_identifier" not in payload:
                payload["safety_identifier"] = SAFETY_IDENTIFIER
                body = json.dumps(payload).encode("utf-8")
        headers = {
            key: value
            for key, value in self.headers.items()
            if key.lower() not in HOP_HEADERS
        }
        headers["Host"] = UPSTREAM_HOST
        headers["Content-Length"] = str(len(body))
        conn = http.client.HTTPSConnection(UPSTREAM_HOST, timeout=900)
        try:
            conn.request(method, self.path, body=body if body else None, headers=headers)
            resp = conn.getresponse()
            data = resp.read()
            forwarded = [
                (key, value)
                for key, value in resp.getheaders()
                if key.lower() not in HOP_HEADERS
            ]
            self._send(resp.status, data, forwarded)
        except Exception as exc:
            error = json.dumps(
                {"error": {"message": f"kado proxy: {exc}", "type": "proxy_error"}}
            ).encode("utf-8")
            self._send(502, error, [("Content-Type", "application/json")])
        finally:
            conn.close()

    def do_GET(self):
        if self.path == "/health":
            self._send(200, b"ok", [("Content-Type", "text/plain")])
            return
        self._forward("GET")

    def do_POST(self):
        self._forward("POST")

    def do_OPTIONS(self):
        self.send_response(204)
        self.end_headers()


def main():
    server = ThreadingHTTPServer(("127.0.0.1", PORT), KadoProxy)
    print(f"kado-proxy listening on 127.0.0.1:{PORT}", flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
