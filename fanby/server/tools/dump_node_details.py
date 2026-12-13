"""打印布局中特定节点的完整属性（贴图、位置、事件回调）。"""
import json
import sys

path = sys.argv[1]
names = sys.argv[2:]
d = json.load(open(path, encoding="utf-8"))
root = d["Content"]["Content"]["ObjectData"]


def walk(node):
    if node.get("Name") in names:
        print("=== %s ===" % node.get("Name"))
        print(json.dumps(node, ensure_ascii=False, indent=1)[:2500])
        print()
    for ch in node.get("Children", []) or []:
        walk(ch)


walk(root)
