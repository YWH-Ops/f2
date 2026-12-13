"""在 csui JSON 布局树中查找节点路径，并打印每层的变换信息。

用法: python csui_path.py <json> <nodeName>
"""
import json
import sys

path = sys.argv[1]
target = sys.argv[2]

with open(path, encoding="utf-8") as f:
    data = json.load(f)

root = data.get("Content", {}).get("Content", {}).get("ObjectData", {})
print("root name:", data.get("Name"), "root size:", root.get("Size"))


def walk(node, chain):
    name = node.get("Name", "")
    here = chain + [name]
    if name == target:
        print("FOUND chain:", " > ".join(here))
        for i, n in here:
            pass
        return chain, node
    for ch in node.get("Children", []) or []:
        r = walk(ch, here)
        if r:
            return r
    return None


def find(node, chain):
    name = node.get("Name", "")
    here = chain + [node]
    if name == target:
        return here
    for ch in node.get("Children", []) or []:
        r = find(ch, here)
        if r:
            return r
    return None


chain_nodes = find(root, [])
if not chain_nodes:
    print("NOT FOUND")
    sys.exit(1)

for depth, node in enumerate(chain_nodes):
    pos = node.get("Position", {})
    pre = node.get("PrePosition", {})
    scale = node.get("Scale", {})
    anchor = node.get("AnchorPoint", {})
    size = node.get("Size", {})
    print("%s%-28s pos=(%s,%s) pre=(%s,%s) scale=(%s,%s) anchor=(%s,%s) size=(%s,%s) ctype=%s" % (
        "  " * depth, node.get("Name", "?"),
        pos.get("X"), pos.get("Y"),
        pre.get("X"), pre.get("Y"),
        scale.get("ScaleX"), scale.get("ScaleY"),
        anchor.get("ScaleX"), anchor.get("ScaleY"),
        size.get("X"), size.get("Y"),
        node.get("ctype", "?"),
    ))
