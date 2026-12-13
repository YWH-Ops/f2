"""Decrypt all APK CSB json, find by Name, print node tree."""
import os
import sys
import zipfile
import zlib

sys.path.insert(0, r"E:\f2\fanby\server\tools\mumu_mcp")
from _ui import load_root, get_children, get_opts


def rc4(key, data):
    S = list(range(256))
    j = 0
    for i in range(256):
        j = (j + S[i] + key[i % len(key)]) & 255
        S[i], S[j] = S[j], S[i]
    i = j = 0
    out = bytearray()
    for b in data:
        i = (i + 1) & 255
        j = (j + S[i]) & 255
        S[i], S[j] = S[j], S[i]
        out.append(b ^ S[(S[i] + S[j]) & 255])
    return bytes(out)


import json

want = sys.argv[2]
zf = zipfile.ZipFile(sys.argv[1])
for info in zf.infolist():
    n = info.filename
    if not n.endswith(".json"):
        continue
    base = os.path.basename(n)
    key = base[0:20:2].encode()
    data = zf.read(info)
    if data[:2] != b"\xef\xfe":
        continue
    try:
        plain = zlib.decompress(rc4(key, data[3:]))
        doc = json.loads(plain.decode("utf-8"))
    except Exception:
        continue
    csb = doc.get("Name")
    if csb != want:
        continue
    print("FOUND", n, len(plain))
    root = doc
    if "Content" in root and isinstance(root["Content"], dict):
        inner = root["Content"]
        if "Content" in inner and isinstance(inner["Content"], dict):
            inner = inner["Content"]
        root = inner.get("ObjectData", inner)
    # walk and print the children trees
    def walk(node, depth=0):
        name = node.get("Name", "")
        opts = get_opts(node) or {}
        pos = opts.get("Position", "?")
        size = opts.get("Size", "?")
        text = opts.get("text", "")
        print("  " * depth + f"{name} pos={pos} size={size} text={text!r}")
        for c in get_children(node):
            walk(c, depth + 1)

    walk(root)
    break
