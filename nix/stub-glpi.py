# A stub GLPI: just enough for `glpi-inv check-config`'s two logins.
# Used by the NixOS VM test and the container install tests. Not a GLPI -
# nothing here describes what GLPI answers beyond these four shapes.
#   python3 stub-glpi.py [port]       (default 8080, 127.0.0.1)
import json
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer

ROUTES = {
    ("POST", "/api.php/token"):
        {"access_token": "stub", "token_type": "Bearer", "expires_in": 3600},
    ("GET", "/api.php/v2.3/session"): {"session": {"glpiname": "inv"}},
    ("GET", "/apirest.php/initSession"): {"session_token": "stub"},
    ("GET", "/apirest.php/killSession"): {},
}


class H(BaseHTTPRequestHandler):
    def answer(self, method):
        body = ROUTES.get((method, self.path.split("?")[0]))
        n = int(self.headers.get("Content-Length") or 0)
        self.rfile.read(n)
        self.send_response(200 if body is not None else 404)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(json.dumps(body or {"error": "stub"}).encode())

    def do_GET(self):
        self.answer("GET")

    def do_POST(self):
        self.answer("POST")

    def log_message(self, *args):
        pass


port = int(sys.argv[1]) if len(sys.argv) > 1 else 8080
HTTPServer(("127.0.0.1", port), H).serve_forever()
