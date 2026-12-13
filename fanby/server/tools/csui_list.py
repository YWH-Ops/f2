"""列出指定目录下所有 csui JSON 的根名称与尺寸。

用法: python csui_list.py <dir>
"""
import glob
import json
import os
import sys

d = sys.argv[1]
for p in sorted(glob.glob(os.path.join(d, "*.json"))):
    try:
        with open(p, encoding="utf-8") as f:
            data = json.load(f)
    except Exception as e:
        print(os.path.basename(p), "ERR", e)
        continue
    name = data.get("Name", "?")
    size = data.get("Size", {})
    print("%-42s %-30s size=%sx%s" % (
        os.path.basename(p)[:42], name[:30],
        size.get("X"), size.get("Y")))
