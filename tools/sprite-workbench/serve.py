#!/usr/bin/env python3
"""Local-only static server for the f2 sprite workbench (Python 3.9+)."""

from __future__ import annotations

import argparse
import functools
import http.server
import pathlib
import socketserver
import sys
import webbrowser

ROOT = pathlib.Path(__file__).resolve().parent


class WorkbenchHandler(http.server.SimpleHTTPRequestHandler):
    def end_headers(self) -> None:
        self.send_header("Cache-Control", "no-store, max-age=0")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header(
            "Content-Security-Policy",
            "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; "
            "img-src 'self' data: blob:; connect-src 'self'; font-src 'self' data:; "
            "object-src 'none'; base-uri 'none'; frame-ancestors 'none'",
        )
        super().end_headers()

    def log_message(self, fmt: str, *args: object) -> None:
        sys.stderr.write("[sprite-workbench] " + fmt % args + "\n")


class ThreadingServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


def main() -> int:
    parser = argparse.ArgumentParser(description="启动 f2 图片素材拆解工作台")
    parser.add_argument("--port", type=int, default=8765, help="本机端口，默认 8765")
    parser.add_argument("--no-browser", action="store_true", help="不自动打开浏览器")
    args = parser.parse_args()
    if not 1 <= args.port <= 65535:
        parser.error("端口必须在 1–65535 之间")

    handler = functools.partial(WorkbenchHandler, directory=str(ROOT))
    try:
        server = ThreadingServer(("127.0.0.1", args.port), handler)
    except OSError as exc:
        print(f"无法监听 127.0.0.1:{args.port}：{exc}", file=sys.stderr)
        print("可改用：python3 serve.py --port 8766", file=sys.stderr)
        return 1

    url = f"http://127.0.0.1:{args.port}/"
    print("星尘素材工坊已启动", flush=True)
    print(f"访问地址：{url}", flush=True)
    print("仅监听本机回环地址；按 Ctrl+C 停止。", flush=True)
    if not args.no_browser:
        try:
            webbrowser.open(url)
        except Exception:
            pass
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\n正在停止…", flush=True)
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
