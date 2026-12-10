"""Loopback UI for an OpenSSH port forward from a laptop or Termux."""
import html
import ipaddress
import os
import re
import subprocess
import sys
from pathlib import Path
from tempfile import NamedTemporaryFile
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import parse_qs

HOST = "127.0.0.1:3211"
ORIGIN = "http://" + HOST
DESTINATION = Path(__file__).with_name("destination")
process = None
current = {"host": "", "user": "", "port": "22", "key": ""}


def parse_destination(value):
    user, separator, host = value.strip().partition("@")
    if not separator or not re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_.-]{0,63}", user):
        raise ValueError("Enter a destination like dev@192.0.2.10.")
    if host.startswith("[") and host.endswith("]"):
        host = host[1:-1]
    if ":" in host:
        if "%" in host:
            raise ValueError("Enter an IPv6 address without an interface suffix.")
        try:
            ipaddress.IPv6Address(host)
        except ValueError:
            raise ValueError("Enter a valid IPv6 address.") from None
    elif not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9.-]{0,252}", host):
        raise ValueError("Enter a valid IP address or hostname.")
    return user, host


def save_destination(user, host):
    file = NamedTemporaryFile(mode="w", encoding="utf-8", dir=DESTINATION.parent, delete=False)
    temporary = Path(file.name)
    try:
        with file:
            file.write(f"{user}@{host}\n")
        os.replace(temporary, DESTINATION)
    finally:
        temporary.unlink(missing_ok=True)


def prepare_destination():
    try:
        saved = DESTINATION.read_text(encoding="utf-8")
        current["user"], current["host"] = parse_destination(saved)
        return
    except FileNotFoundError:
        pass
    except (OSError, ValueError):
        print("Could not load the saved SSH destination.", file=sys.stderr)

    if not sys.stdin.isatty():
        return
    while True:
        try:
            value = input("VPS SSH destination (user@ip, Enter to skip): ")
        except EOFError:
            return
        if not value.strip():
            return
        try:
            user, host = parse_destination(value)
        except ValueError as error:
            print(error, file=sys.stderr)
            continue
        current.update(user=user, host=host)
        try:
            save_destination(user, host)
        except OSError:
            print("Could not save the SSH destination. Using it for this session.", file=sys.stderr)
        return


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
            user, host = parse_destination(f"{user}@{host}")
            if not re.fullmatch(r"[0-9]{1,5}", port) or not 1 <= int(port) <= 65535 or "\0" in key:
                raise ValueError()
            stop()
            args = ["ssh", "-F", "/dev/null", "-N", "-T", "-o", "BatchMode=yes", "-o", "ForwardAgent=no",
                    "-o", "ExitOnForwardFailure=yes", "-o", "StrictHostKeyChecking=yes",
                    "-p", port, "-l", user, "-L", "127.0.0.1:3210:127.0.0.1:3210"]
            if key:
                args += ["-i", key]
            process = subprocess.Popen([*args, "--", host], stdin=subprocess.DEVNULL)
            current.update(proposal, user=user, host=host)
            message = "SSH starting. Check the terminal if BUD cannot be opened."
            try:
                save_destination(user, host)
            except OSError:
                message += " Could not save the SSH destination."
            self.answer(200, message)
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
    prepare_destination()
    try:
        with HTTPServer(("127.0.0.1", 3211), ConnectionUI) as server:
            print(f"BUD connection settings at {ORIGIN}", flush=True)
            server.serve_forever()
    finally:
        stop()
