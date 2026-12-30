#!/usr/bin/env python3
"""Compares our Cardigann engine with a real Prowlarr, which is the reference.

Starts a throwaway Prowlarr, gives both engines Prowlarr's own definitions and the same pages,
and lists where they differ. Everything it started is removed at the end. See README.md.
"""

import argparse
import collections
import concurrent.futures
import copy
import json
import os
import pathlib
import re
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from datetime import datetime
from email.utils import parsedate_to_datetime

HERE = pathlib.Path(__file__).parent
OUT = HERE.parent.parent / "target" / "parity"
PROWLARR = "http://127.0.0.1:9700"
KEY = "0123456789abcdef0123456789abcdef"
NEWZNAB = "{http://www.newznab.com/DTD/2010/feeds/attributes/}attr"
TORZNAB = "{http://torznab.com/schemas/2015/feed}attr"
AT_ONCE = 32
SEARCHES = [
    {"t": "search", "q": "the matrix 1999"},
    {"t": "search", "q": ""},
    {"t": "tvsearch", "q": "the matrix", "season": "2", "ep": "3"},
    {"t": "movie", "q": "the matrix", "imdbid": "tt0133093"},
    {"t": "search", "q": "matrix: 1999 – bluray & [1080p]/x264, amélie!"},
]
OWN_HEADERS = {"user-agent", "accept", "accept-encoding", "accept-language", "connection", "host",
               "proxy-connection", "content-length", "content-type", "traceparent"}


# When Prowlarr was asked. We are minutes later, which moves every "2 hours ago".
asked_at = 0


def compose(*args, **kwargs):
    env = {**os.environ, "OUT": str(OUT), "OWNER": f"{os.getuid()}:{os.getgid()}"}
    return subprocess.run(["docker", "compose", "-f", HERE / "compose.yml", *args], env=env, check=True, **kwargs)


class Stay(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_):
        return None


OPENER = urllib.request.build_opener(Stay, urllib.request.ProxyHandler({}))


def call(method, url, body=None, timeout=120):
    data = json.dumps(body).encode() if body is not None else None
    request = urllib.request.Request(url, data, {"X-Api-Key": KEY, "Content-Type": "application/json"}, method=method)
    try:
        with OPENER.open(request, timeout=timeout) as answer:
            return answer.status, answer.read(), answer.headers
    except urllib.error.HTTPError as error:
        return error.code, error.read(), error.headers
    except TimeoutError:
        return 504, b"", {}


def api(method, path, body=None):
    status, said, _ = call(method, f"{PROWLARR}/api/v1/{path}", body)
    if status >= 300:
        raise RuntimeError(f"{path}: HTTP {status} {said[:300].decode(errors='replace')}")
    return json.loads(said) if said else None


def wait(what, ready, seconds=180):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        try:
            if found := ready():
                return found
        except (OSError, RuntimeError, ValueError, subprocess.CalledProcessError):
            pass
        time.sleep(1)
    raise SystemExit(f"{what} didn't happen in {seconds} s")


def setting(field):
    # One that narrows the results to a single uploader would leave none.
    if field["type"] not in ("textbox", "password") or field.get("value") or field["name"] == "uploader":
        return None
    return "uid=7; pass=abc" if "cookie" in field["name"].lower() else "my" + field["name"].lower()


def add(site):
    """Saved switched off, as Prowlarr otherwise tries each one first."""
    site, ours = copy.deepcopy(site), {}
    for field in site["fields"]:
        if field["name"] == "baseUrl":
            field["value"] = f"http://{site['definitionName'].lower()}.test/"
            ours["sitelink"] = field["value"]
        elif "." not in field["name"] and field["name"] != "definitionFile" and (text := setting(field)):
            field["value"] = ours[field["name"]] = text
    saved = api("POST", "indexer?forceSave=true", {**site, "enable": False, "appProfileId": 1})
    return saved["id"], ours, searches_for(site)


def attrs(item):
    held = collections.defaultdict(list)
    for tag in (NEWZNAB, TORZNAB):
        for a in item.findall(tag):
            held[a.get("name")].append(a.get("value"))
    return held


def number(text):
    return int(float(text)) if text not in (None, "") else None


def torznab(xml):
    root = ET.fromstring(xml)
    if root.tag == "error":
        return {"error": root.get("description")}
    results = []
    for item in root.iter("item"):
        a = attrs(item)
        one = lambda name: (a.get(name) or [None])[0]
        enclosure = item.find("enclosure")
        seeders, peers = number(one("seeders")), number(one("peers"))
        results.append({
            "title": item.findtext("title"),
            "size": number(item.findtext("size")),
            "seeders": seeders,
            "leechers": peers - (seeders or 0) if peers is not None else None,
            "date": item.findtext("pubDate"),
            "infohash": one("infohash"),
            "categories": [int(c) for c in a.get("category", [])],
            "details": item.findtext("comments"),
            "files": number(item.findtext("files") or one("files")),
            "grabs": number(item.findtext("grabs") or one("grabs")),
            "imdb": one("imdbid") or one("imdb"),
            "downloadvolumefactor": one("downloadvolumefactor"),
            "uploadvolumefactor": one("uploadvolumefactor"),
            "link": enclosure.get("url") if enclosure is not None else item.findtext("link"),
        })
    return {"results": results}


def ask_prowlarr(number_, searches):
    answers = []
    for search in searches:
        query = urllib.parse.urlencode({**search, "limit": 100, "extended": 1})
        status, said, _ = call("GET", f"{PROWLARR}/{number_}/api?{query}")
        try:
            answer = torznab(said)
        except ET.ParseError:
            answer = {"error": f"HTTP {status} {said[:200].decode(errors='replace')}"}
        answers.append(answer)
    # Last, as Prowlarr leaves a site alone for a while after a grab that failed.
    grab = None
    if links := [r["link"] for a in answers for r in a.get("results", [])[:1] if r["link"]]:
        status, _, headers = call("GET", links[0])
        grab = headers.get("Location") or f"HTTP {status}"
    return {"searches": answers, "grab": grab}


def ask_us(definitions, sites):
    subprocess.run(["cargo", "build", "-q", "-p", "cardigann", "--example", "parity"], cwd=HERE.parent, check=True)
    given = {"proxy": "http://127.0.0.1:9701", "definitions": str(definitions),
             "sites": [{"id": name, "settings": ours, "searches": searches} for name, (_, ours, searches) in sites.items()]}
    done = subprocess.run(["cargo", "run", "-q", "-p", "cardigann", "--example", "parity"], cwd=HERE.parent,
                          input=json.dumps(given).encode(), stdout=subprocess.PIPE, check=True)
    return json.loads(done.stdout)


def moment(text):
    if not text:
        return None
    try:
        return datetime.fromisoformat(text)
    except ValueError:
        return parsedate_to_datetime(text)


def factor(text):
    found = re.search(r"\d+(\.\d+)?", text or "")
    return float(found[0]) if found else 1.0


def hash_of(release):
    found = re.search(r"btih:(\w+)", release["magnet"] or "")
    return (release["infohash"] or (found[1] if found else "")).lower()


def same_date(theirs, ours):
    if not ours:
        # Prowlarr dates a release it can't date now; we leave it open.
        return not theirs or abs(moment(theirs).timestamp() - asked_at) < 1200
    return abs((moment(theirs) - moment(ours)).total_seconds()) < 1200


def differing(theirs, ours):
    """The fields in which one release differs, as (field, Prowlarr's, ours)."""
    extra, ids = ours["extra"], ours["ids"]
    digits = lambda text: (re.sub(r"\D", "", text or "") or "0").lstrip("0")
    known = lambda categories: sorted({c for c in categories if c < 100000})
    pairs = {
        "size": (theirs["size"] or 0, ours["size"] or 0),
        "seeders": (theirs["seeders"] or 0, ours["seeders"] or 0),
        "leechers": (theirs["leechers"] or 0, ours["leechers"] or 0),
        "files": (theirs["files"] or 0, ours["files"] or 0),
        "grabs": (theirs["grabs"] or 0, ours["grabs"] or 0),
        "infohash": ((theirs["infohash"] or "").lower(), hash_of(ours)),
        "categories": (known(theirs["categories"]), known(ours["categories"])),
        "details": (urllib.parse.unquote(theirs["details"] or ""), urllib.parse.unquote(ours["details"] or "")),
        "imdb": (digits(theirs["imdb"]), digits(ids.get("imdbid"))),
        "downloadvolumefactor": (factor(theirs["downloadvolumefactor"]), factor(extra.get("downloadvolumefactor"))),
        "uploadvolumefactor": (factor(theirs["uploadvolumefactor"]), factor(extra.get("uploadvolumefactor"))),
    }
    out = [(name, a, b) for name, (a, b) in pairs.items() if a != b]
    if not same_date(theirs["date"], ours["date"]):
        out.append(("date", theirs["date"], ours["date"]))
    return out


def requests_by_site(notes, engine):
    held = collections.defaultdict(list)
    for note in notes:
        if note["engine"] == engine and note["site"]:
            url = urllib.parse.urlsplit(note["url"])
            query = sorted(urllib.parse.parse_qsl(url.query, keep_blank_values=True, encoding="latin-1"))
            sent = sorted(urllib.parse.parse_qsl(note["body"], keep_blank_values=True, encoding="latin-1"))
            headers = {k: v for k, v in note["headers"].items() if k not in OWN_HEADERS}
            if "cookie" in headers:
                headers["cookie"] = "; ".join(sorted(c.strip() for c in headers["cookie"].split(";") if c.strip()))
            path = urllib.parse.unquote(url.path, "latin-1")
            held[note["site"]].append(json.dumps([note["method"], path, query, sent, headers], sort_keys=True))
    return held


def compare(theirs, ours, asked_theirs, asked_ours):
    found = []
    for search, a, b in zip(SEARCHES, theirs["searches"], ours["searches"]):
        name = f"{search['t']} {search['q']}".strip()
        if "error" in a or "error" in b:
            if ("error" in a) != ("error" in b):
                found.append(("outcome", name, a.get("error", f"{len(a.get('results', []))} results"),
                              b.get("error", f"{len(b.get('results', []))} results")))
            continue
        a_titles = [r["title"] for r in a["results"]]
        # Prowlarr drops a release it has no category for.
        b = {"results": [r for r in b["results"] if r["categories"]]}
        b_titles = [r["title"].strip() for r in b["results"]][: max(100, len(a_titles))]
        if a_titles != b_titles:
            kind_ = "order" if sorted(a_titles) == sorted(b_titles) else "count" if len(a_titles) != len(b_titles) else "title"
            found.append((kind_, name, a_titles[:3] + [len(a_titles)], b_titles[:3] + [len(b_titles)]))
            continue
        seen = set()
        for x, y in zip(a["results"], b["results"]):
            for field, p, q in differing(x, y):
                if field not in seen:
                    seen.add(field)
                    found.append((field, name, p, q))
    missing = [r for r in dict.fromkeys(asked_theirs) if not any(covers(ours_, r) for ours_ in asked_ours)]
    if missing:
        extra = [r for r in dict.fromkeys(asked_ours) if r not in asked_theirs]
        found.append(("requests", "", missing, extra))
    return found


def covers(ours, theirs):
    """The same request, if perhaps with more headers and cookies."""
    if ours == theirs:
        return True
    *ours, ours_headers = json.loads(ours)
    *theirs, their_headers = json.loads(theirs)
    cookies = lambda headers: set(headers.get("cookie", "").split("; ")) - {""}
    return (ours == theirs and cookies(their_headers) <= cookies(ours_headers)
            and all(ours_headers.get(k) == v for k, v in their_headers.items() if k != "cookie"))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("sites", nargs="*", help="definition names; all of them by default")
    parser.add_argument("--live", action="store_true", help="use public sites' real pages, fetched once and kept")
    parser.add_argument("--ours", action="store_true", help="ask only our engine, and use Prowlarr's answers of last time")
    parser.add_argument("--keep", action="store_true", help="leave Prowlarr running at " + PROWLARR)
    args = parser.parse_args()
    (OUT / "pages").mkdir(parents=True, exist_ok=True)
    if args.live:
        os.environ["LIVE"] = "1"
    try:
        report((ours_again if args.ours else run)(args))
    finally:
        if not args.keep:
            compose("down", "--volumes", "--rmi", "local", "--remove-orphans", stderr=subprocess.DEVNULL)


def in_prowlarr(command):
    return compose("exec", "-T", "prowlarr", "sh", "-c", command, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL).stdout


def cardigann_sites():
    return [s for s in api("GET", "indexer/schema") if s["implementation"] == "Cardigann"]


def searches_for(site):
    """Prowlarr doesn't search at all by an id a site can't look up."""
    if "imdbId" in (site["capabilities"].get("movieSearchParams") or []):
        return SEARCHES
    return [{k: v for k, v in s.items() if k != "imdbid"} for s in SEARCHES]


def run(args):
    compose("up", "--detach", "--build", "--quiet-pull")
    version = wait("Prowlarr's start", lambda: api("GET", "system/status"))["version"]
    # Both engines are to ask the replay, which speaks no https. Prowlarr reads a definition once,
    # so this comes before anything that makes it read them.
    wait("Prowlarr's download of its definitions", lambda: int(in_prowlarr("ls /config/Definitions/*.yml | wc -l")) > 400)
    time.sleep(3)
    in_prowlarr("sed -i '/path:/s#https://#http://#g' /config/Definitions/*.yml")
    schema = cardigann_sites()
    host = api("GET", "config/host")
    host.update(proxyEnabled=True, proxyType="http", proxyHostname="replay", proxyPort=9702, proxyBypassLocalAddresses=False)
    api("PUT", "config/host", host)
    schema = [s for s in schema if not args.sites or s["definitionName"] in args.sites]
    print(f"Prowlarr {version}, {len(schema)} sites", file=sys.stderr)
    sites, refused = {}, {}
    for site in schema:
        try:
            sites[site["definitionName"]] = add(site)
        except RuntimeError as error:
            refused[site["definitionName"]] = str(error)
    enable(sites.values())
    subprocess.run(["rm", "-rf", OUT / "definitions"], check=True)
    compose("cp", "prowlarr:/config/Definitions", str(OUT / "definitions"), stderr=subprocess.DEVNULL)
    theirs = ask_all(sites, AT_ONCE)
    # Prowlarr rests a site after any failure, one of ours included, but not one it was just given.
    for _ in range(3):
        rested = [s for s in schema if "disabled till" in json.dumps(theirs.get(s["definitionName"]))]
        if not rested:
            break
        print(f"Asking {len(rested)} sites again", file=sys.stderr)
        for site in rested:
            api("DELETE", f"indexer/{sites[site['definitionName']][0]}")
            sites[site["definitionName"]] = add(site)
        again = {s["definitionName"]: sites[s["definitionName"]] for s in rested}
        enable(again.values())
        theirs.update(ask_all(again, 4))
    raw = {"version": version, "refused": refused, "sites": sites, "at": time.time(), "prowlarr": theirs,
           "asked": [n for n in notes() if n["engine"] == "prowlarr"]}
    (OUT / "prowlarr.json").write_text(json.dumps(raw))
    return with_ours(raw, list(sites))


def enable(sites):
    api("PUT", "indexer/bulk", {"ids": [site[0] for site in sites], "enable": True})


def ask_all(sites, at_once):
    with concurrent.futures.ThreadPoolExecutor(at_once) as pool:
        return dict(zip(sites, pool.map(lambda s: ask_prowlarr(s[0], s[2]), sites.values())))


def notes():
    return json.loads(call("GET", "http://127.0.0.1:9703/")[1])


def ours_again(args):
    raw = json.loads((OUT / "prowlarr.json").read_text())
    compose("up", "--detach", "--build", "--quiet-pull", "--no-deps", "replay", stderr=subprocess.DEVNULL)
    wait("The replay's start", lambda: call("GET", "http://127.0.0.1:9703/")[0])
    return with_ours(raw, args.sites or list(raw["sites"]))


def with_ours(raw, names):
    global asked_at
    asked_at = raw["at"]
    sites = {name: raw["sites"][name] for name in names}
    theirs = raw["prowlarr"]
    ours = ask_us(OUT / "definitions", sites)
    asked = {engine: requests_by_site(raw["asked"] + [n for n in notes() if n["engine"] == "kobload"], engine)
             for engine in ("prowlarr", "kobload")}
    (OUT / "kobload.json").write_text(json.dumps({"answers": ours, "asked": asked["kobload"]}))
    return {"version": raw["version"], "refused": raw["refused"], "sites": {
        name: {"results": sum(len(a.get("results", [])) for a in theirs[name]["searches"]),
               "ours": sum(len(a.get("results", [])) for a in ours[name]["searches"]),
               "grab": [theirs[name]["grab"], ours[name].get("grab")],
               "differs": compare(theirs[name], ours[name], asked["prowlarr"][name.lower()], asked["kobload"][name.lower()])}
        for name in sites}}


def report(found):
    (OUT / "report.json").write_text(json.dumps(found, indent=1, ensure_ascii=False))
    sites = found["sites"]
    tried = {n: s for n, s in sites.items() if s["results"]}
    kinds = collections.defaultdict(list)
    for name, site in sites.items():
        for kind_, *_ in site["differs"]:
            if name not in kinds[kind_]:
                kinds[kind_].append(name)
    alike = [n for n, s in tried.items() if not s["differs"]]
    print(f"\n{len(sites)} sites. Prowlarr found releases on {len(tried)}; on {len(alike)} of those we agree entirely.")
    for kind_, names in sorted(kinds.items(), key=lambda k: -len(k[1])):
        print(f"{len(names):5} {kind_:22} {' '.join(names[:6])}")
    if found["refused"]:
        print(f"{len(found['refused']):5} not accepted by Prowlarr: {' '.join(list(found['refused'])[:6])}")
    print(f"\nEach difference: {OUT / 'report.json'}")


if __name__ == "__main__":
    main()
