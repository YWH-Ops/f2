"""递归打印 cocos UI json 里的控件名/文本/位置/尺寸，用于定位点击坐标。"""
import json
import sys

path = sys.argv[1]
d = json.load(open(path, encoding="utf-8"))


def walk(n, depth=0):
    if not isinstance(n, dict):
        return
    name = n.get("Name") or n.get("name") or ""
    txt = n.get("Text") or n.get("text") or ""
    if name or txt:
        pos = n.get("Position") or {}
        size = n.get("Size") or {}
        print("  " * depth
              + f"{name} text={txt!r} pos=({pos.get('X')},{pos.get('Y')}) "
              + f"size=({size.get('Width')}x{size.get('Height')})")
    for key in ("children", "Children", "Content", "ObjectData"):
        v = n.get(key)
        if isinstance(v, dict):
            walk(v, depth + 1)
        elif isinstance(v, list):
            for c in v:
                walk(c, depth + 1)


walk(d)
