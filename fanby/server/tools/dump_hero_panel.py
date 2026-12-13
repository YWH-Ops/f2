"""打印 ReportDetail 布局中指定容器内的子树。"""
import json
import sys

path = sys.argv[1]
target = sys.argv[2]
d = json.load(open(path, encoding="utf-8"))
root = d["Content"]["Content"]["ObjectData"]

found = []


def walk(node, depth):
    if node.get("Name") == target:
        found.append((node, depth))
    for ch in node.get("Children", []) or []:
        walk(ch, depth + 1)


walk(root, 0)
if not found:
    print("not found")
    sys.exit(0)
node, depth = found[0]


def print_tree(n, ind):
    extra = ""
    fd = n.get("FileData") or (n.get("NormalFileData") or {})
    if fd:
        extra += " tex=%s/%s" % (fd.get("Plist", ""), fd.get("Path", ""))
    cl = n.get("_cocos_ctype") or n.get("ctype") or ""
    print("%s%s %s%s" % ("  " * ind, n.get("Name"), cl, extra))
    for ch in n.get("Children", []) or []:
        print_tree(ch, ind + 1)


print_tree(node, 0)
