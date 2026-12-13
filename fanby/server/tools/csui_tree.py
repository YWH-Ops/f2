"""打印 csui JSON 节点树（名称/位置/尺寸/锚点）。

用法: python csui_tree.py <json> [maxDepth]
"""
import json
import sys

path = sys.argv[1]
maxd = int(sys.argv[2]) if len(sys.argv) > 2 else 4

with open(path, encoding="utf-8") as f:
    data = json.load(f)

root = data.get("Content", {}).get("Content", {}).get("ObjectData", {})
print("name:", data.get("Name"))


def walk(node, depth):
    if depth > maxd:
        return
    pos = node.get("Position", {})
    size = node.get("Size", {})
    pre = node.get("PrePosition", {})
    anchor = node.get("AnchorPoint", {})
    print("%s%-26s pos=(%6s,%6s) pre=(%5s,%5s) size=(%6s,%6s) anchor=(%s,%s)" % (
        "  " * depth,
        node.get("Name", "?"),
        pos.get("X"), pos.get("Y"),
        pre.get("X"), pre.get("Y"),
        size.get("X"), size.get("Y"),
        anchor.get("ScaleX"), anchor.get("ScaleY"),
    ))
    for ch in node.get("Children", []) or []:
        walk(ch, depth + 1)


walk(root, 0)
