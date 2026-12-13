"""打印 json 任意深度嵌套结构（键路径），帮助适配 CocoStudio 布局格式。"""
import json
import sys

path = sys.argv[1]
max_depth = int(sys.argv[2]) if len(sys.argv) > 2 else 4
d = json.load(open(path, encoding="utf-8"))


def keys_of(node):
    return list(node.keys()) if isinstance(node, dict) else type(node).__name__


def walk(node, depth=0, prefix="root"):
    pad = "  " * depth
    if isinstance(node, dict):
        interesting = {k: (v if not isinstance(v, (dict, list)) else type(v).__name__)
                       for k, v in node.items() if k not in ("Children", "Content")}
        print("%s%s %s" % (pad, prefix, interesting)[:400])
        if depth >= max_depth:
            return
        for k, v in node.items():
            if isinstance(v, dict) and k not in ("Children",):
                walk(v, depth + 1, k)
            elif isinstance(v, list) and k == "Children":
                print("%sChildren: %d items" % (pad + "  ", len(v)))
                for i, ch in enumerate(v[:3]):
                    walk(ch, depth + 2, "child[%d]" % i)
    elif isinstance(node, list):
        print("%s%s list[%d]" % (pad, prefix, len(node)))


walk(d)
