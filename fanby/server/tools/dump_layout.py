"""打印 CocoStudio 布局 json 的节点树（名称/位置/尺寸），用于把设计坐标换算到屏幕坐标。"""
import json
import sys

path = sys.argv[1]
targets = sys.argv[2:]
data = json.load(open(path, encoding="utf-8"))
root = data.get("Content", data)
root = root.get("Content", root)


def walk(node, depth=0):
    name = node.get("Name", "")
    ct = node.get("ctype", "")
    pos = node.get("Position") or {}
    size = node.get("Size") or {}
    x, y = pos.get("X"), pos.get("Y")
    sx, sy = size.get("X"), size.get("Y")
    show = not targets or any(t in name for t in targets)
    if show:
        anchor = node.get("AnchorPoint") or {}
        print("%s%-28s %-22s pos=(%s,%s) size=(%s,%s) anchor=(%s,%s)"
              % ("  " * depth, name, ct, x, y, sx, sy,
                 anchor.get("ScaleX"), anchor.get("ScaleY")))
    for ch in node.get("Children", []) or []:
        if not show or targets:
            walk(ch, depth)
        else:
            walk(ch, depth + 1)


walk(root)
