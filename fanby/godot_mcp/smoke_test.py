# -*- coding: utf-8 -*-
"""MCP stdio 冒烟测试：initialize -> tools/list -> 选一个只读工具调用。"""
import json, os, subprocess, sys, time, threading

SERVER = r'E:\f2\fanby\godot_mcp\node_modules\godot-mcp\build\index.js'
NODE = os.environ.get('MCP_NODE') or r'D:\nvm\v24.5.0\node.exe'
GODOT = r'E:\ly\ly\godot_cn.exe'
PROJ = r'E:\f2\fanby\khd'

env = dict(os.environ, GODOT_PATH=GODOT)
p = subprocess.Popen([NODE, SERVER], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                     stderr=subprocess.PIPE, env=env, text=True, encoding='utf-8', bufsize=1)


def send(obj):
    p.stdin.write(json.dumps(obj) + '\n')
    p.stdin.flush()


def recv(timeout=30):
    t0 = time.time()
    while time.time() - t0 < timeout:
        line = p.stdout.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            continue
        try:
            return json.loads(line)
        except Exception:
            print('RAW', line[:200], file=sys.stderr)


send({'jsonrpc': '2.0', 'id': 1, 'method': 'initialize',
      'params': {'protocolVersion': '2024-11-05', 'capabilities': {},
                 'clientInfo': {'name': 'smoke', 'version': '0'}}})
r = recv()
print('initialize ->', json.dumps(r.get('result', {}).get('serverInfo'), ensure_ascii=False))
send({'jsonrpc': '2.0', 'method': 'notifications/initialized', 'params': {}})

send({'jsonrpc': '2.0', 'id': 2, 'method': 'tools/list', 'params': {}})
r = recv()
tools = r.get('result', {}).get('tools', [])
print('tools(%d):' % len(tools))
for t in tools:
    req = (t.get('inputSchema') or {}).get('required') or []
    print('  - %-26s required=%s' % (t['name'], req))

want = sys.argv[1] if len(sys.argv) > 1 else None
if want:
    args = json.loads(sys.argv[2]) if len(sys.argv) > 2 else {'projectPath': PROJ}
    send({'jsonrpc': '2.0', 'id': 3, 'method': 'tools/call',
          'params': {'name': want, 'arguments': args}})
    r = recv(120)
    print('call %s ->' % want, json.dumps(r.get('result', r), ensure_ascii=False)[:1500])

p.terminate()
try:
    err = p.stderr.read()
    if err.strip():
        print('--- stderr ---')
        print(err[-1500:])
except Exception:
    pass
