"""CocoStudio 布局 json 节点树打印（适配嵌套 Content 结构）。"""
import json
import sys

path = sys.argv[1]
targets = [t for t in sys.argv[2:]]
d = json.load(open(path, encoding="utf-8"))


def walk(node, depth, path_names):
    while isinstance(node, dict) and "ctype" not in node and "Content" in node and isinstance(node.get("Content"), dict) and len(node) <= 6:
        node = node["Content"]
    if not isinstance(node, dict):
        return
    name = node.get("Name", "")
    ct = node.get("ctype", "")
    pos = node.get("Position") or {}
    size = node.get("Size") or {}
    show = (not targets) or any(t in name for t in targets)
    if show:
        print("%s%-32s %-18s pos=(%s,%s) size=(%s,%s) tag=%s"
              % ("  " * depth, name, ct, pos.get("X"), pos.get("Y"),
                 size.get("X"), size.get("Y"), node.get("Tag")))
    for ch in node.get("Children", []) or []:
        walk(ch, depth + 1, path_names + [name])


walk(d, 0, [])
