"""Local review server for the book.

Serves the book that `mdbook watch` builds into BUILD_DIR, adds the comment
widget (review.js) to every page, and appends each comment the widget sends
as one JSON line to comments.jsonl. A Claude Code session follows that file
and revises the book; `mdbook watch` rebuilds and the widget reloads the page.

Usage, from the repository root:

    mdbook build book -d tools/review/.build        # `mdbook watch` only builds on a change
    mdbook watch book -d tools/review/.build --watcher native &
    python3 tools/review/server.py [port]           # default port 3001

Then open http://127.0.0.1:3001/ and follow comments.jsonl, for example with
`tail -F tools/review/comments.jsonl`.
"""

import http.server
import json
import pathlib
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
BUILD_DIR = HERE / ".build"
COMMENTS = HERE / "comments.jsonl"
WIDGET = HERE / "review.js"
SCRIPT_TAG = b'<script src="/__review/review.js"></script>'


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(BUILD_DIR), **kwargs)

    def do_GET(self):
        path = self.path.split("?", 1)[0]
        if path == "/__review/review.js":
            self.send_bytes(WIDGET.read_bytes(), "text/javascript")
        elif path == "/__review/version":
            # mdbook rewrites index.html on every build, so its mtime tells
            # the widget that a new build is ready.
            version = str((BUILD_DIR / "index.html").stat().st_mtime_ns)
            self.send_bytes(version.encode(), "text/plain")
        elif path.endswith("/") or path.endswith(".html"):
            self.send_page(path)
        else:
            super().do_GET()

    def do_POST(self):
        if self.path != "/__review/comment":
            self.send_error(404)
            return
        length = int(self.headers.get("Content-Length", 0))
        try:
            comment = json.loads(self.rfile.read(length))
        except json.JSONDecodeError as e:
            self.send_error(400, f"Comment is not valid JSON: {e}")
            return
        comment["time"] = time.strftime("%Y-%m-%dT%H:%M:%S")
        with COMMENTS.open("a") as f:
            f.write(json.dumps(comment, ensure_ascii=False) + "\n")
        self.send_bytes(b"ok", "text/plain")

    def send_page(self, path):
        file = BUILD_DIR / path.lstrip("/")
        if path.endswith("/"):
            file = file / "index.html"
        if not file.is_file():
            self.send_error(404)
            return
        html = file.read_bytes().replace(b"</body>", SCRIPT_TAG + b"</body>", 1)
        self.send_bytes(html, "text/html; charset=utf-8")

    def send_bytes(self, body, content_type):
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, format, *args):
        pass


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 3001
    print(f"Review server on http://127.0.0.1:{port}/", flush=True)
    http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
