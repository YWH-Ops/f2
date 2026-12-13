"""CocoStudio 布局 json 节点树打印 v2（ObjectData 结构）。"""
import json
import sys

path = sys.argv[1]
targets = [t for t in sys.argv[2:]]
d = json.load(open(path, encoding="utf-8"))


def inner(node):
    while isinstance(node, dict) and "ObjectData" in node:
        node = node["ObjectData"]
    return node


root = inner(d["Content"]["Content"]) if isinstance(d.get("Content", {}).get("Content"), dict) else inner(d)
print("Layer:", root.get("Name"), "size:", root.get("Size"), "ctype:", root.get("ctype"))


def walk(node, depth):
    node = inner(node)
    name = node.get("Name", "")
    ct = node.get("ctype", "")
    pos = node.get("Position") or {}
    size = node.get("Size") or {}
    show = (not targets) or any(t in name for t in targets)
    if show:
        print("%s%-34s %-20s pos=(%s,%s) size=(%s,%s) tag=%s"
              % ("  " * depth, name, ct, pos.get("X"), pos.get("Y"),
                 size.get("X"), size.get("Y"), node.get("Tag")))
    for ch in node.get("Children", []) or []:
        walk(ch, depth + 1)


walk(root, 0)
