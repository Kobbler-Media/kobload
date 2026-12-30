"""Answers both engines with the same page for the same site, and notes what each asked for.

Each engine uses it as its HTTP proxy, on a port of its own, with every site at http://<id>.test/.
LIVE=1 fetches a public site's page once and keeps it; other pages are made from the definition.
"""

import hashlib
import json
import os
import pathlib
import re
import threading
import traceback
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urljoin, urlsplit

import yaml

import pages

# Prowlarr's own while it runs, and else the copy kept of them.
DEFINITIONS = [pathlib.Path("/config/Definitions"), pathlib.Path("/out/definitions")]
KEPT = pathlib.Path("/out/pages")
AGENT = "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0"
asked = []
made = {}
hosts = {}
signed_in = set()
fetching = {}
TORRENT = b"d8:announce15:http://t.test/a4:infod6:lengthi5e4:name5:x.mkv12:piece lengthi16384e6:pieces20:" + b"a" * 20 + b"ee"
lock = threading.RLock()


class Loader(getattr(yaml, "CSafeLoader", yaml.SafeLoader)):
    """Definitions hold dates and the like as plain text."""


Loader.yaml_implicit_resolvers = {
    first: [r for r in resolvers if r[0] != "tag:yaml.org,2002:timestamp"]
    for first, resolvers in yaml.SafeLoader.yaml_implicit_resolvers.items()
}


def definition(site):
    with lock:
        if site not in made:
            path = next(p for d in DEFINITIONS if (p := d / f"{site}.yml").exists())
            made[site] = yaml.load(path.read_text("utf-8-sig"), Loader)
        return made[site]


def site_of(host):
    """Some definitions name a second host outright, which run.py has made plain http."""
    if host.endswith(".test"):
        return host.removesuffix(".test")
    with lock:
        if not hosts:
            for path in (p for d in DEFINITIONS for p in d.glob("*.yml")):
                text = path.read_text("utf-8-sig")
                for setting in yaml.load(text, Loader).get("settings") or []:
                    if "." in (default := str(setting.get("default", ""))) and " " not in default:
                        hosts.setdefault(default, path.stem)
                for found in re.findall(r"path: .*?http://([^/\s\"'{]+)", text):
                    hosts.setdefault(found, path.stem)
    return hosts.get(host, host)


def is_signed_in(engine, name, site, command, path, headers):
    login = site.get("login")
    if not login:
        return True
    method = login.get("method") or "form"
    if method == "cookie":
        return "uid=7" in headers.get("cookie", "")
    login_path = str(login.get("path") or "").split("?")[0].split("{{")[0].strip("/")
    if command == "POST" if method != "get" else login_path in path:
        signed_in.add((engine, name))
    return (engine, name) in signed_in


def kind(site):
    paths = site["search"].get("paths") or [{}]
    return (paths[0].get("response") or {}).get("type", "html")


def live(site, name, host, path):
    """The page as the site gives it, or None if it doesn't."""
    base = site["links"][0] if host.endswith(".test") else f"https://{host}/"
    key = hashlib.sha256((base + path).encode()).hexdigest()[:16]
    body, about = KEPT / f"{name}-{key}.body", KEPT / f"{name}-{key}.json"
    with lock:
        page_lock = fetching.setdefault(key, threading.Lock())
    with page_lock:
        if not about.exists():
            request = urllib.request.Request(urljoin(base, path), headers={"User-Agent": AGENT})
            try:
                with urllib.request.urlopen(request, timeout=20) as answer:
                    body.write_bytes(answer.read())
                    about.write_text(json.dumps({"type": answer.headers.get("Content-Type", "text/html")}))
            except Exception as error:
                about.write_text(json.dumps({"error": str(error)[:200]}))
        said = json.loads(about.read_text())
    return None if "error" in said else (said["type"], body.read_bytes())


def generated(site, path, member):
    encoding = site.get("encoding") or "UTF-8"
    html = f"text/html; charset={encoding}"
    login = site.get("login") or {}
    if not member:
        return html, pages.signed_out(site).encode(encoding, "xmlcharrefreplace")
    last = r"file\.torrent" if (site.get("download") or {}).get("selectors") else r"\.torrent|download|/dl"
    if re.search(last, path):
        return "application/x-bittorrent", TORRENT
    own = [str(p).strip("/") for p in (login.get("path"), (login.get("test") or {}).get("path")) if p]
    in_json = str((login.get("test") or {}).get("selector", "$")).startswith("$")
    match "html" if path.strip("/") in own and not in_json else kind(site):
        case "json":
            return "application/json", pages.json_answer(site).encode()
        case "xml":
            return "application/xml", pages.document(site, xml=True).encode()
        case _:
            return html, pages.document(site).encode(encoding, "xmlcharrefreplace")


class Site(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    engine = ""

    def log_message(self, *_):
        pass

    def reply(self, status, content_type, body):
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_CONNECT(self):
        asked.append({"engine": self.engine, "site": None, "method": "CONNECT", "url": self.path})
        self.reply(502, "text/plain", b"not replayed")

    def do_GET(self):
        length = int(self.headers.get("Content-Length") or 0)
        sent = self.rfile.read(length).decode("latin-1")
        url = urlsplit(self.path)
        host = url.hostname or ""
        name = site_of(host)
        path = url.path + (f"?{url.query}" if url.query else "")
        headers = {k.lower(): v for k, v in self.headers.items()}
        asked.append({"engine": self.engine, "site": name, "method": self.command, "url": path,
                      "body": sent, "headers": headers})
        try:
            site = definition(name)
            page = None
            if os.environ.get("LIVE") and site["type"] == "public" and self.command == "GET":
                page = live(site, name, host, path)
            member = is_signed_in(self.engine, name, site, self.command, path, headers)
            self.reply(200, *(page or generated(site, path, member)))
        except Exception:
            asked[-1]["failed"] = traceback.format_exc(limit=-2)
            self.reply(500, "text/plain", b"no page")

    do_POST = do_GET


class Notes(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        body = json.dumps(asked).encode()
        self.send_response(200)
        self.end_headers()
        self.wfile.write(body)


class Server(ThreadingHTTPServer):
    daemon_threads = True
    request_queue_size = 256


def serve(port, handler):
    server = Server(("0.0.0.0", port), handler)
    threading.Thread(target=server.serve_forever).start()


serve(9702, type("Prowlarr", (Site,), {"engine": "prowlarr"}))
serve(9703, Notes)
serve(9701, type("Kobload", (Site,), {"engine": "kobload"}))
