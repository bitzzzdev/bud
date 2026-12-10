"""Loopback UI for an OpenSSH port forward from a laptop or Termux."""
import html
import re
import subprocess
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import parse_qs

HOST = "127.0.0.1:3211"
ORIGIN = "http://" + HOST
process = None
current = {"host": "", "user": "", "port": "22", "key": ""}


class ConnectionUI(BaseHTTPRequestHandler):
    def answer(self, status, message=""):
        choices = "".join(
            f'<label>{label}<input name="{name}" value="{html.escape(current[name], quote=True)}"></label>'
            for name, label in [("host", "VPS address"), ("user", "SSH user"),
                                ("port", "SSH port"), ("key", "Private key path (optional)")]
        )
        active = process is not None and process.poll() is None
        page = f"""<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>BUD Connection</title>
<style>
body{{background:#151515;color:#eee;font:16px system-ui;margin:6vh auto;padding:0 18px;max-width:470px}}
form{{border:1px solid #555;padding:20px}}label{{display:block;margin:12px 0}}
input{{display:block;width:100%;box-sizing:border-box}}input,button{{background:#252525;color:#eee;border:1px solid #777;padding:8px;font:inherit}}
a{{color:#fff}}
</style>
<h1>BUD</h1><p>Connect to your VPS over SSH.</p>
<form method="post">{choices}<button name="action" value="connect">Connect</button>
<button name="action" value="disconnect">Disconnect</button></form>
<p role="status">{html.escape(message or ('SSH process running' if active else 'Disconnected'))}</p>
<a href="http://127.0.0.1:3210/">Open BUD</a>"""
        self.send_response(status)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Security-Policy", "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'")
        self.end_headers()
        self.wfile.write(page.encode())

    def do_GET(self):
        if self.headers.get("Host") != HOST or self.path != "/":
            return self.send_error(403)
        self.answer(200)

    def do_POST(self):
        global process
        if self.headers.get("Host") != HOST or self.headers.get("Origin") != ORIGIN or self.path != "/":
            return self.send_error(403)
        try:
            length = int(self.headers.get("Content-Length", "0"))
            if not 0 < length <= 8192:
                raise ValueError()
            values = parse_qs(self.rfile.read(length).decode(), keep_blank_values=True, max_num_fields=8)
            action = values["action"][0]
            if action == "disconnect":
                stop()
                return self.answer(200, "Disconnected. Runs continue on the VPS.")
            if action != "connect":
                raise ValueError()
            proposal = {name: values[name][0].strip() for name in current}
            host, user, port, key = (proposal[name] for name in current)
            if (not re.fullmatch(r"[A-Za-z0-9:][A-Za-z0-9.:-]{0,252}", host)
                    or not re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_.-]{0,63}", user)
                    or not re.fullmatch(r"[0-9]{1,5}", port)
                    or not 1 <= int(port) <= 65535 or "\0" in key):
                raise ValueError()
            stop()
            args = ["ssh", "-F", "/dev/null", "-N", "-T", "-o", "BatchMode=yes", "-o", "ForwardAgent=no",
                    "-o", "ExitOnForwardFailure=yes", "-o", "StrictHostKeyChecking=yes",
                    "-p", port, "-l", user, "-L", "127.0.0.1:3210:127.0.0.1:3210"]
            if key:
                args += ["-i", key]
            process = subprocess.Popen([*args, "--", host], stdin=subprocess.DEVNULL)
            current.update(proposal)
            self.answer(200, "SSH starting. Check the terminal if BUD cannot be opened.")
        except (ValueError, KeyError, OSError):
            self.answer(400, "Check the VPS address, SSH user, port and local OpenSSH setup.")


def stop():
    global process
    if process is not None:
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
        process = None


if __name__ == "__main__":
    print(f"BUD connection settings at {ORIGIN}", flush=True)
    try:
        with HTTPServer(("127.0.0.1", 3211), ConnectionUI) as server:
            server.serve_forever()
    finally:
        stop()
