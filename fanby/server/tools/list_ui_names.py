"""扫描目录内所有解密 json，输出顶层 Name -> 文件名 的映射。"""
import glob
import json
import os
import sys

pattern = sys.argv[1] if len(sys.argv) > 1 else "_peek/decrypted/986b02d835ef/*.json"
filt = sys.argv[2] if len(sys.argv) > 2 else ""

for f in sorted(glob.glob(pattern)):
    try:
        d = json.load(open(f, encoding="utf-8"))
    except Exception:
        continue
    if not isinstance(d, dict):
        continue
    name = str(d.get("Name") or "")
    if filt and filt.lower() not in name.lower() and filt.lower() not in f.lower():
        continue
    print(f"{name:40s} {os.path.basename(f)}")
