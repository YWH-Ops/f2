# -*- coding: utf-8 -*-
"""把 godot MCP 服务器合并进本机各 MCP 客户端配置（先备份，只增不改其它条目）。"""
import json, os, shutil, time

NODE = r'D:\nvm\v24.5.0\node.exe'
ENTRY_JS = r'E:\f2\fanby\godot_mcp\node_modules\godot-mcp\build\index.js'
GODOT = r'E:\ly\ly\godot_cn.exe'
STAMP = time.strftime('%Y%m%d-%H%M%S')

BASE = {
    'command': NODE,
    'args': [ENTRY_JS],
    'env': {'GODOT_PATH': GODOT},
}

TARGETS = [
    # (路径, 是否加 active 字段)
    (os.path.expandvars(r'%APPDATA%\Jan\data\mcp_config.json'), True),
    (os.path.expandvars(r'%APPDATA%\Lingma\SharedClientCache\mcp.json'), False),
    (os.path.expanduser(r'~\.qoder\mcp.json'), False),
    (r'E:\f2\fanby\khd\.mcp.json', False),
]


def merge(path, with_active):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    data = {}
    if os.path.isfile(path):
        try:
            data = json.load(open(path, encoding='utf-8-sig'))
        except Exception as e:
            print('!! 跳过（解析失败）', path, e)
            return
        shutil.copy2(path, path + '.bak-' + STAMP)
    servers = data.setdefault('mcpServers', {})
    ent = dict(BASE)
    if with_active:
        ent['active'] = True
    if servers.get('godot') == ent:
        print('= 已存在，未改动:', path)
        return
    servers['godot'] = ent
    with open(path, 'w', encoding='utf-8') as f:
        json.dump(data, f, ensure_ascii=False, indent=2)
    print('+ 已写入:', path, '(原有服务器 %d 个保留)' % (len(servers) - 1))


for p, a in TARGETS:
    merge(p, a)
