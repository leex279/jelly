#!/usr/bin/env python3
"""LAN media companion for Jelly. Python 3.10+, standard library only."""
import argparse
import hashlib
import http.client
import json
import logging
import os
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
from contextlib import closing, contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, quote, urlencode, urlsplit
from urllib.request import urlopen

LIMIT = 5 * 1024**3
GRACE = 7 * 86400
VIDEO = {".mp4", ".mov", ".webm"}
OBJECT = re.compile(r"[0-9a-f]{64}\.(?:mp4|mov|webm|bin)")
HERE = Path(__file__).resolve().parent


class Problem(Exception):
    def __init__(self, message, status=400):
        super().__init__(message)
        self.status = status


def listing(origin):
    with urlopen(origin + "/api/jellies", timeout=15) as response:
        rows = json.load(response)
    if not isinstance(rows, list) or not all(
        isinstance(r, dict) and isinstance(r.get("name"), str) and r["name"]
        and type(r.get("archived")) is bool and type(r.get("created_ms")) is int
        for r in rows
    ) or len({r["name"] for r in rows}) != len(rows):
        raise Problem("Invalid Jelly inventory. Cleanup stopped.", 503)
    return {r["name"]: r for r in rows}


class Library:
    def __init__(self, root, origin, limit=LIMIT):
        self.root, self.origin, self.limit = Path(root), origin, limit
        self.objects = self.root / "objects"
        self.objects.mkdir(parents=True, exist_ok=True)
        self.staging = self.root / "staging"
        self.staging.mkdir(exist_ok=True, mode=0o700)
        with self.transaction() as db:
            db.execute("""CREATE TABLE IF NOT EXISTS links(
                object TEXT, jelly TEXT, created INTEGER, filename TEXT,
                PRIMARY KEY(object,jelly,created))""")
            db.execute("CREATE TABLE IF NOT EXISTS idle(object TEXT PRIMARY KEY, since INTEGER)")

    @contextmanager
    def transaction(self):
        # Serialize uploads and the timer across processes. A competing writer
        # fails quickly instead of accepting more bytes than will fit.
        with closing(sqlite3.connect(self.root / "library.sqlite", timeout=1)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            yield db

    def files(self):
        return {p.name: p.stat().st_size for p in self.objects.iterdir()
                if OBJECT.fullmatch(p.name) and not p.is_symlink() and p.is_file()}

    def status(self):
        used = sum(self.files().values())
        free = shutil.disk_usage(self.root).free
        return dict(service="jelly-media", used=used, limit=self.limit,
                    available=max(0, min(self.limit - used, free - 1024**2)))

    def upload(self, name, filename, stream, size, reuse=None):
        row = listing(self.origin).get(name)
        if not row or row["archived"]:
            raise Problem("Choose an existing active Jelly.", 409)
        if not filename or len(filename) > 255 or any(c in filename for c in "/\\\r\n\0"):
            raise Problem("Invalid file name.")
        with self.transaction() as db:
            if reuse:
                if not OBJECT.fullmatch(reuse) or reuse not in self.files():
                    raise Problem("Unknown media ID.", 404)
                key = reuse
            else:
                key = self.store(filename, stream, size)
            db.execute("INSERT OR REPLACE INTO links VALUES(?,?,?,?)",
                       (key, name, row["created_ms"], filename))
            db.execute("DELETE FROM idle WHERE object=?", (key,))
            return dict(id=key, url="/media/" + key, filename=filename,
                        bytes=(self.objects / key).stat().st_size, jelly=name)

    def store(self, filename, stream, size):
        if not 0 < size <= self.limit:
            raise Problem("Empty file or larger than the media volume.", 413)
        # Only one writer holds the database lock. These are interrupted uploads.
        for partial in self.staging.glob("upload-*.part"):
            partial.unlink()
        if size > self.status()["available"]:
            raise Problem("Not enough media space. Reuse an existing ID or free space.", 507)
        digest = hashlib.sha256()
        tmp = tempfile.NamedTemporaryFile(dir=self.staging, prefix="upload-", suffix=".part", delete=False)
        path = Path(tmp.name)
        try:
            with tmp:
                remaining = size
                while remaining:
                    chunk = stream.read(min(1024**2, remaining))
                    if not chunk:
                        raise Problem("Upload interrupted.")
                    digest.update(chunk)
                    tmp.write(chunk)
                    remaining -= len(chunk)
                tmp.flush()
                os.fsync(tmp.fileno())
            ext = Path(filename).suffix.lower()
            key = digest.hexdigest() + (ext if ext in VIDEO else ".bin")
            dest = self.objects / key
            if not dest.exists():
                # A rename from staging does not inherit the setgid directory's group.
                if hasattr(os, "chown"):
                    os.chown(path, -1, self.objects.stat().st_gid)
                path.chmod(0o640)
                path.replace(dest)
            return key
        finally:
            path.unlink(missing_ok=True)

    def cleanup(self, dry_run=False, now=None):
        now = int(time.time()) if now is None else now
        with self.transaction() as db:
            rows = listing(self.origin)
            active = {n: r for n, r in rows.items() if not r["archived"]}
            objects = self.files()
            # A move/project rename preserves created_ms. Resolve ambiguous
            # timestamps conservatively. Never use a Jelly name as a disk path.
            stamps = {r["created_ms"] for r in active.values() if r["created_ms"]}
            live = {key for key, n, stamp in db.execute("SELECT object,jelly,created FROM links")
                    if stamp in stamps or (n in active and stamp == active[n]["created_ms"])}
            # Protect copied Jellies and manually embedded URLs as well.
            candidates = objects.keys() - live
            if candidates:
                for name in active:
                    with urlopen(self.origin + "/api/jellies/" + quote(name, safe=""), timeout=15) as response:
                        doc = json.load(response)
                    if doc.get("name") != name or "state" not in doc or not isinstance(doc.get("view"), str):
                        raise Problem("Incomplete Jelly document. Cleanup stopped.", 503)
                    live.update(OBJECT.findall(doc["view"] + json.dumps(doc["state"])))
            idle = dict(db.execute("SELECT object,since FROM idle"))
            expired = []
            for key in objects:
                if key in live:
                    if not dry_run:
                        db.execute("DELETE FROM idle WHERE object=?", (key,))
                elif key not in idle:
                    logging.info("Start seven-day grace period for %s", key)
                    if not dry_run:
                        db.execute("INSERT INTO idle VALUES(?,?)", (key, now))
                elif now - idle[key] >= GRACE:
                    expired.append(key)
            if expired and not dry_run:
                # An interrupted or changing inventory must not trigger deletion.
                if listing(self.origin) != rows:
                    raise Problem("Jelly inventory changed. Retry later.", 503)
                for key in expired:
                    (self.objects / key).unlink()
                    db.execute("DELETE FROM links WHERE object=?", (key,))
                    db.execute("DELETE FROM idle WHERE object=?", (key,))
                    logging.info("Removed expired media %s", key)
            return expired

class Handler(BaseHTTPRequestHandler):
    def reply(self, body, status=200):
        html = isinstance(body, bytes)
        if not html:
            body = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "text/html; charset=utf-8" if html else "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        path = urlsplit(self.path).path
        if path == "/files/":
            self.reply((HERE / "upload.html").read_bytes())
        elif path == "/files/status":
            self.reply(self.server.library.status())
        else:
            self.reply({"error": "Not found"}, 404)

    def do_POST(self):
        url = urlsplit(self.path)
        params = dict(parse_qs(url.query, strict_parsing=False))
        try:
            if url.path not in ("/files/upload", "/files/link"):
                raise Problem("Unknown endpoint.", 404)
            if self.headers.get("X-Jelly-Media") != "1":
                raise Problem("Missing media upload header.", 403)
            if self.headers.get("Transfer-Encoding") or not self.headers.get("Content-Length", "").isdigit():
                raise Problem("Send a known file size.", 411)
            self.connection.settimeout(300)
            key = None
            if url.path == "/files/link":
                key = params.get("id", [""])[0]
                if not key:
                    raise Problem("Missing media ID.")
            result = self.server.library.upload(params.get("jelly", [""])[0],
                                                params.get("name", [key or ""])[0],
                                                self.rfile, int(self.headers["Content-Length"]), key)
        except Problem as exc:
            self.reply({"error": str(exc)}, exc.status)
        except (sqlite3.Error, OSError, ValueError):
            logging.exception("Upload failed")
            self.reply({"error": "Media storage busy or unavailable. Check space and retry."}, 503)
        else:
            self.reply(result, 201)


def send(origin, name, path=None, reuse=None):
    url = urlsplit(origin)
    connection = http.client.HTTPSConnection if url.scheme == "https" else http.client.HTTPConnection
    conn = connection(url.netloc, timeout=300)
    headers = {"X-Jelly-Media": "1", "Content-Type": "application/octet-stream"}
    try:
        if reuse:
            conn.request("POST", "/files/link?" + urlencode(dict(jelly=name, id=reuse)), b"", headers)
        else:
            size = path.stat().st_size
            if not 0 < size <= LIMIT:
                raise Problem("Choose a non-empty file up to 5 GiB.")
            headers["Content-Length"] = str(size)
            endpoint = "/files/upload?" + urlencode(dict(jelly=name, name=path.name))
            with path.open("rb") as stream:
                conn.request("POST", endpoint, stream, headers)
        response = conn.getresponse()
        try:
            result = json.load(response)
        except ValueError:
            raise Problem(f"Media proxy returned HTTP {response.status}. Check /files/ and nginx upload limits.")
        if response.status != 201 or not OBJECT.fullmatch(result.get("id", "")):
            raise Problem(result.get("error", "Unexpected media response."))
        return result
    finally:
        conn.close()


def client(args):
    binary = os.environ.get("JELLY_BIN", "jelly")
    origin = (args.url or os.getenv("JELLY_URL") or
              subprocess.check_output([binary, "use"], text=True).split()[0]).rstrip("/")
    if urlsplit(origin).scheme not in ("http", "https") or urlsplit(origin).path:
        raise Problem("Specify a Jelly origin such as https://jelly.example.com")
    name = args.jelly
    if not name:
        slug = re.sub("[^a-z0-9]+", "-", (args.title or args.file.stem).lower()).strip("-")
        name = "youtube:" + (slug or "review")
    if not re.fullmatch(r"[\w.-]+:[\w.-]+", name):
        raise Problem("Specify the full project:name with --jelly.")

    def cli(*command):
        return subprocess.check_output([binary, "--url", origin, *command], text=True, encoding="utf-8")

    review = args.command == "review"
    if review:
        if args.file.suffix.lower() not in VIDEO or not args.file.is_file():
            raise Problem("Choose an existing MP4, MOV or WebM video.")
        with urlopen(origin + "/files/status", timeout=10) as response:
            if json.load(response).get("service") != "jelly-media":
                raise Problem("Missing Jelly media service.")
        row = listing(origin).get(name)
        if row is None:
            recipe = HERE / "recipe" if __package__ else HERE.parent / "skill" / "recipes" / "video-review"
            cli("make", name, "--from", str(recipe), "--about", args.title or args.file.stem)
        else:
            state = json.loads(cli("state", name))
            if row["archived"] or not isinstance(state, dict) or state.get("kind") != "video-review":
                raise Problem("Choose a new ID or an active video-review Jelly. No Jelly was replaced.")
    result = send(origin, name, getattr(args, "file", None), getattr(args, "id", None))
    result["link"] = origin + "/j/" + quote(name, safe=":") + "/"
    if review:
        payload = dict(src=result["url"], title=args.title or args.file.stem)
        cli("do", name, "addVersion", json.dumps(payload))
    print(json.dumps(result) if args.json else result["link"] if review else result["url"])


def main():
    parser = argparse.ArgumentParser(prog="jelly-media")
    commands = parser.add_subparsers(dest="command", required=True)
    for action in ("upload", "review", "link"):
        p = commands.add_parser(action)
        p.add_argument("--url")
        p.add_argument("--jelly", required=action != "review")
        p.add_argument("--json", action="store_true")
        if action == "link":
            p.add_argument("id")
        else:
            p.add_argument("file", type=Path)
        if action == "review":
            p.add_argument("--title")
    commands.add_parser("serve")
    commands.add_parser("cleanup").add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    logging.basicConfig(level=logging.INFO)
    try:
        if args.command not in ("serve", "cleanup"):
            return client(args)
        root = Path(os.getenv("JELLY_MEDIA_ROOT", "/srv/jelly-media"))
        if not root.is_mount():
            raise Problem(f"Refusing to start without a dedicated mount at {root}")
        library = Library(root, os.getenv("JELLY_URL", "http://127.0.0.1:7878").rstrip("/"))
        if args.command == "cleanup":
            print(json.dumps({"dry_run": args.dry_run, "expired": library.cleanup(args.dry_run)}))
        else:
            with ThreadingHTTPServer(("127.0.0.1", 7880), Handler) as server:
                server.library = library
                server.serve_forever()
    except (Problem, OSError, sqlite3.Error, ValueError, http.client.HTTPException, subprocess.CalledProcessError) as exc:
        parser.exit(1, f"jelly-media: {exc}\n")


if __name__ == "__main__":
    main()
