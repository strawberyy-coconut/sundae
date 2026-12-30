#!/usr/bin/env python3
"""Headless Chromium smoke checks for the generated web starter and capabilities.

Kept dependency-free (stdlib only): starts two localhost static servers and
drives chromedriver through its WebDriver HTTP API. Prints one compact JSON
object prefixed with ``RESULT=`` and exits non-zero if any check fails.
"""

import argparse
import functools
import http.server
import json
import os
import shutil
import socket
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass


def serve_directory(directory):
    handler = functools.partial(QuietHandler, directory=directory)
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server, server.server_address[1]


def free_port():
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


class WebDriver:
    def __init__(self, port):
        self.base = f"http://127.0.0.1:{port}"

    def _request(self, method, path, payload=None):
        data = None if payload is None else json.dumps(payload).encode("utf-8")
        req = urllib.request.Request(
            self.base + path,
            data=data,
            method=method,
            headers={"Content-Type": "application/json; charset=utf-8"},
        )
        try:
            with urllib.request.urlopen(req, timeout=60) as response:
                body = response.read().decode("utf-8")
        except urllib.error.HTTPError as error:
            body = error.read().decode("utf-8", errors="replace")
            raise RuntimeError(f"WebDriver {method} {path} failed: {body}") from error
        return json.loads(body)

    def wait_ready(self, timeout=30):
        deadline = time.time() + timeout
        while time.time() < deadline:
            try:
                self._request("GET", "/status")
                return
            except Exception:
                time.sleep(0.1)
        raise RuntimeError("chromedriver did not become ready")

    def new_session(self, browser):
        response = self._request(
            "POST",
            "/session",
            {
                "capabilities": {
                    "alwaysMatch": {
                        "browserName": "chrome",
                        "pageLoadStrategy": "normal",
                        "goog:chromeOptions": {
                            "binary": browser,
                            "args": [
                                "--headless=new",
                                "--no-sandbox",
                                "--disable-dev-shm-usage",
                                "--disable-gpu-sandbox",
                                "--ignore-gpu-blocklist",
                                "--use-gl=angle",
                                "--use-angle=swiftshader",
                                "--enable-unsafe-swiftshader",
                                "--window-size=1024,768",
                            ],
                        },
                    }
                }
            },
        )
        return response["value"]["sessionId"]

    def delete_session(self, session_id):
        try:
            self._request("DELETE", f"/session/{session_id}")
        except Exception:
            pass

    def navigate(self, session_id, url):
        self._request("POST", f"/session/{session_id}/url", {"url": url})

    def execute(self, session_id, script, *args):
        response = self._request(
            "POST",
            f"/session/{session_id}/execute/sync",
            {"script": script, "args": list(args)},
        )
        return response.get("value")

    def grant_permissions(self, session_id, origin):
        try:
            self._request(
                "POST",
                f"/session/{session_id}/goog/cdp/execute",
                {
                    "cmd": "Browser.grantPermissions",
                    "params": {
                        "origin": origin,
                        "permissions": [
                            "clipboardReadWrite",
                            "clipboardSanitizedWrite",
                        ],
                    },
                },
            )
        except Exception:
            # Permission granting is best-effort; the capability result still
            # reports whether the browser clipboard actually worked.
            pass

    def wait_for(self, session_id, description, script, timeout=30):
        deadline = time.time() + timeout
        last = None
        while time.time() < deadline:
            last = self.execute(session_id, script)
            if last:
                return last
            time.sleep(0.2)
        raise RuntimeError(f"timed out waiting for {description}; last={last!r}")


def check_starter(driver, session_id, starter_url):
    driver.navigate(session_id, starter_url)
    result = driver.wait_for(
        session_id,
        "starter WebGL2 canvas",
        r"""
        const canvas = document.getElementById('sundae-canvas');
        if (!canvas) return null;
        if (document.readyState !== 'complete' || canvas.width === 0 || canvas.height === 0) {
            return null;
        }
        let gl = null;
        try { gl = canvas.getContext('webgl2'); } catch (_) {}
        if (!gl) return null;
        const version = gl.getParameter(gl.VERSION) || '';
        return {
            title: document.title,
            width: canvas.width,
            height: canvas.height,
            webglVersion: /WebGL 2/.test(version) ? 'webgl2' : 'webgl',
        };
        """,
    )
    gl_version = driver.execute(
        session_id,
        r"""
        const canvas = document.getElementById('sundae-canvas');
        const gl = canvas && canvas.getContext('webgl2');
        return gl ? (gl.getParameter(gl.VERSION) || '') : '';
        """,
    )
    result["webglVersion"] = (
        "webgl2" if "WebGL 2" in (gl_version or "") else result.get("webglVersion")
    )
    return result


def check_capabilities(driver, session_id, caps_url):
    driver.navigate(session_id, caps_url)
    driver.wait_for(
        session_id,
        "capability fixture ready",
        "return window.__ready !== undefined && window.__ping === 'pong';",
    )
    driver.execute(session_id, "document.getElementById('run').click(); return true;")
    raw = driver.wait_for(
        session_id,
        "capability run result",
        "return window.__capResult || null;",
    )
    try:
        capabilities = json.loads(raw)
    except Exception:
        capabilities = {"error": f"invalid capability result: {raw!r}"}
    return capabilities


def compact(value):
    return json.dumps(value, separators=(",", ":"), sort_keys=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--starter-dist", required=True)
    parser.add_argument("--caps-dist", required=True)
    parser.add_argument("--chromium", default=shutil.which("chromium"))
    parser.add_argument("--chromedriver", default=shutil.which("chromedriver"))
    args = parser.parse_args()

    if not args.chromium:
        print("RESULT=" + compact({"ok": False, "error": "chromium not found"}))
        return 1
    if not args.chromedriver:
        print("RESULT=" + compact({"ok": False, "error": "chromedriver not found"}))
        return 1

    starter_server, starter_port = serve_directory(os.path.abspath(args.starter_dist))
    caps_server, caps_port = serve_directory(os.path.abspath(args.caps_dist))
    driver_port = free_port()
    driver_process = subprocess.Popen(
        [args.chromedriver, f"--port={driver_port}", "--log-level=WARNING"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
    )
    driver = WebDriver(driver_port)
    session_id = None
    result = {"ok": False}
    try:
        driver.wait_ready()
        session_id = driver.new_session(args.chromium)
        starter_origin = f"http://127.0.0.1:{starter_port}"
        caps_origin = f"http://127.0.0.1:{caps_port}"
        driver.grant_permissions(session_id, starter_origin)
        driver.grant_permissions(session_id, caps_origin)

        starter = check_starter(driver, session_id, starter_origin + "/")
        capabilities = check_capabilities(driver, session_id, caps_origin + "/index.html")

        result = {**starter, **capabilities}
        webgl_ok = result.get("webglVersion") == "webgl2"
        clock_ok = (
            isinstance(result.get("clock_before"), (int, float))
            and isinstance(result.get("clock_after"), (int, float))
            and result["clock_after"] >= result["clock_before"]
        )
        http_ok = (
            result.get("http_status") == 200
            and "browser-http" in (result.get("http_body") or "")
        )
        result["clock_ok"] = clock_ok
        result["http_ok"] = http_ok
        result["ok"] = bool(
            webgl_ok
            and result.get("storage_ok") is True
            and result.get("clipboard_read_ok") is True
            and clock_ok
            and http_ok
        )
    except Exception as error:
        result = {"ok": False, "error": str(error)}
    finally:
        if session_id is not None:
            driver.delete_session(session_id)
        try:
            driver_process.terminate()
            driver_process.wait(timeout=5)
        except Exception:
            driver_process.kill()
        starter_server.shutdown()
        caps_server.shutdown()

    print("RESULT=" + compact(result))
    return 0 if result.get("ok") else 1


if __name__ == "__main__":
    sys.exit(main())
