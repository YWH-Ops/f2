"""MCP 服务器自检客户端（验证 stdio JSON-RPC 协议、工具列表与调用）。

用法: python selftest_client.py [工具调用...]
"""
from __future__ import annotations

import json
import os
import queue
import subprocess
import sys
import threading

HERE = os.path.dirname(os.path.abspath(__file__))
PY = os.path.join(HERE, ".venv", "Scripts", "python.exe")
SERVER = os.path.join(HERE, "server.py")


def main() -> int:
    proc = subprocess.Popen(
        [PY, "-u", SERVER],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        errors="replace",
        bufsize=1,
    )
    q: "queue.Queue[str]" = queue.Queue()

    def reader():
        try:
            for line in proc.stdout:
                q.put(line)
        except Exception:
            pass

    threading.Thread(target=reader, daemon=True).start()

    def send(obj):
        proc.stdin.write(json.dumps(obj) + "\n")
        proc.stdin.flush()

    def recv(timeout=60):
        try:
            return json.loads(q.get(timeout=timeout))
        except queue.Empty:
            return None

    def brief(res, n=600):
        if res is None:
            return "<no response>"
        s = json.dumps(res, ensure_ascii=False)
        return s[:n] + ("...(%d bytes)" % len(s) if len(s) > n else "")

    send(
        {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {"name": "selftest", "version": "1"},
            },
        }
    )
    print("== initialize ==")
    print(brief(recv(30)))

    send({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}})
    send({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}})
    res = recv(30)
    tools = (res or {}).get("result", {}).get("tools", [])
    print("== tools/list (%d) ==" % len(tools))
    print(", ".join(t.get("name", "?") for t in tools))
    for t in tools:
        props = list((t.get("inputSchema") or {}).get("properties", {}).keys())
        print("  - %s(%s)" % (t.get("name"), ", ".join(props)))

    for i, name in enumerate(sys.argv[1:], start=3):
        args = {}
        if name == "mumu_tap":
            args = {"x": 100, "y": 100}
        elif name == "mumu_screen_size":
            args = {}
        send(
            {
                "jsonrpc": "2.0",
                "id": i,
                "method": "tools/call",
                "params": {"name": name, "arguments": args},
            }
        )
        print("== call %s ==" % name)
        print(brief(recv(120), 1200))

    try:
        proc.stdin.close()
    except OSError:
        pass
    try:
        proc.wait(timeout=10)
    except subprocess.TimeoutExpired:
        proc.kill()
    err = proc.stderr.read()
    if err.strip():
        print("== server stderr ==")
        print(err[-1500:])
    return 0


if __name__ == "__main__":
    sys.exit(main())
