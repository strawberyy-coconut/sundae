#!/usr/bin/env python3
"""App-owned static server for the Guestbook validation build.

Serves `dist/` with two behaviors the deployment target must provide:

- a single-page-application fallback: extensionless paths such as `/compose`
  and `/messages/2` return `index.html` so a browser reload boots the app at
  that location;
- missing files with extensions (`.js`, `.wasm`, `.json`, `.png`, ...) stay
  real 404s, which makes asset-path mistakes obvious.

Usage: python3 serve.py [port] [directory]
"""

import functools
import http.server
import os
import sys

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8080
DIRECTORY = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.path.dirname(__file__), "dist")


class SpaHandler(http.server.SimpleHTTPRequestHandler):
    def send_head(self):
        path = self.path.split("?", 1)[0].split("#", 1)[0]
        if path != "/" and "." not in os.path.basename(path):
            candidate = self.translate_path(path)
            if not os.path.isdir(candidate):
                self.path = "/index.html"
        return super().send_head()


def main():
    if not os.path.isdir(DIRECTORY):
        sys.exit(f"error: {DIRECTORY} does not exist; run ./build.sh first")
    handler = functools.partial(SpaHandler, directory=DIRECTORY)
    server = http.server.ThreadingHTTPServer(("127.0.0.1", PORT), handler)
    print(f"serving {os.path.abspath(DIRECTORY)} at http://127.0.0.1:{PORT}/")
    print("SPA fallback: extensionless paths return index.html; missing files with extensions 404")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
