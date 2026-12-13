"""检查布局 json 结构并递归打印节点树。"""
import json
import sys

path = sys.argv[1]
targets = sys.argv[2:]
d = json.load(open(path, encoding="utf-8"))


def unwrap(node):
    while isinstance(node, dict) and "Content" in node and "Children" not in node and "Name" not in node:
        node = node["Content"]
    return node


root = unwrap(d)
print("root keys:", list(root.keys())[:15])
if "Content" in root:
    root = unwrap(root)
    print("unwrapped:", list(root.keys())[:15])


def walk(node, depth=0):
    name = node.get("Name", "")
    ct = node.get("ctype", "")
    pos = node.get("Position") or {}
    size = node.get("Size") or {}
    x, y = pos.get("X"), pos.get("Y")
    sx, sy = size.get("X"), size.get("Y")
    show = (not targets) or any(t in name for t in targets)
    if show:
        anchor = node.get("AnchorPoint") or {}
        print("%s%-30s %-20s pos=(%s,%s) size=(%s,%s) anchor=(%s,%s) tag=%s"
              % ("  " * depth, name, ct, x, y, sx, sy,
                 anchor.get("ScaleX"), anchor.get("ScaleY"), node.get("Tag")))
    next_depth = depth if show else depth
    for ch in node.get("Children", []) or []:
        walk(ch, next_depth + (0 if show else 0))


walk(root)
