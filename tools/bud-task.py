#!/usr/bin/env python3
"""Submit a coding task to the local BUD API and follow its activity."""
import argparse
import getpass
from http.cookiejar import CookieJar
import json
import sys
from urllib.error import HTTPError
from urllib.request import HTTPCookieProcessor, Request, build_opener

ORIGIN = "http://127.0.0.1:3210"
HTTP = build_opener(HTTPCookieProcessor(CookieJar()))


def request(path, payload=None, extra_headers=None):
    headers = dict(extra_headers or {})
    data = None
    if payload is not None:
        data = json.dumps(payload).encode()
        headers.update({"Origin": ORIGIN, "Content-Type": "application/json"})
    return HTTP.open(Request(ORIGIN + "/api/" + path, data=data, headers=headers), timeout=60)


def api(path, payload=None):
    with request(path, payload) as response:
        return json.load(response)


def follow(run):
    terminal = {"answer", "completed", "failed", "cancelled", "interrupted", "paused"}
    cursor = "0"
    path = "runs/" + run
    while True:
        try:
            with request(path + "/events", extra_headers={"Last-Event-ID": cursor}) as stream:
                event_id = cursor
                for raw in stream:
                    line = raw.decode().rstrip("\r\n")
                    if line.startswith("id:"):
                        event_id = line[3:].strip()
                    if not line.startswith("data:"):
                        continue
                    entry = json.loads(line[5:])
                    cursor = event_id
                    kind, body = entry["kind"], entry["body"]
                    print(f"[{kind}] {body}", flush=True)
                    if kind == "delegation":
                        details = api(path)
                        if details["status"] == "waiting_approval":
                            print(f"Project: {details['project'] or '(fresh workspace)'}", flush=True)
                            answer = input("Approve this coding task? [y/N] ").strip().lower()
                            api(path + "/decision", {"decision": "approve" if answer == "y" else "decline"})
                    if kind in terminal:
                        return 0 if kind in {"answer", "completed"} else 1
        except TimeoutError:
            continue


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--email", required=True)
    parser.add_argument("--provider", default="kilo")
    parser.add_argument("--model", required=True)
    parser.add_argument("--project", required=True)
    parser.add_argument("prompt")
    args = parser.parse_args()
    api("login", {"email": args.email, "password": getpass.getpass("BUD password: ")})
    try:
        run = api("runs", {"provider": args.provider, "model": args.model,
                           "project": args.project, "prompt": args.prompt})["id"]
        print(f"Run: {run}", flush=True)
        return follow(run)
    finally:
        try:
            api("logout", {})
        except OSError:
            pass


if __name__ == "__main__":
    try:
        sys.exit(main())
    except HTTPError as exc:
        try:
            error = json.load(exc)["error"]
        except (ValueError, KeyError):
            error = exc.reason
        sys.exit(str(error))
    except (OSError, KeyboardInterrupt) as exc:
        sys.exit(str(exc) or "Disconnected. Check the web UI for the run status.")
