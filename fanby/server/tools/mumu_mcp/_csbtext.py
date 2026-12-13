"""Dump all Text/TitleText defaults from a CSB json."""
import json
import re
import sys


def walk(node, path=""):
    out = []
    if isinstance(node, dict):
        name = node.get("name", "")
        cur = f"{path}/{name}" if name else path
        tt = node.get("text", "")
        text = node.get("LabelText", "")
        if tt:
            out.append((cur, tt))
        if text and text != tt:
            out.append((cur + " [LabelText]", text))
        for k, v in node.items():
            if k in ("text", "children", "name", "LabelText"):
                continue
            out += walk(v, cur)
    return out


def main(path, ascii_only=True):
    data = json.load(open(path, encoding="utf-8"))
    root = data
    # flat dump: find every dict with text/LabelText
    def walk2(obj, depth=0):
        hits = []
        if isinstance(obj, dict):
            t = obj.get("text")
            if isinstance(t, str) and t:
                nm = obj.get("name", "?")
                parent = obj.get("_parent", "")
                hits.append((nm, parent, t))
            for v in obj.values():
                hits += walk2(v, depth + 1)
        return hits

    # find child structure: cocos CSB json is flat-list with parent refs
    texts = []
    def rec(obj):
        if isinstance(obj, dict):
            nm = obj.get("name")
            t = obj.get("text")
            pt = obj.get("parent", "")
            if isinstance(t, str) and t:
                texts.append((nm, pt, t))
            for k in ("children", "options", "data"):
                v = obj.get(k)
                if isinstance(v, list):
                    for c in v:
                        rec(c)
        elif isinstance(obj, list):
            for c in obj:
                rec(c)

    rec(data)
    for nm, pt, t in texts:
        if ascii_only and re.search(r"[A-Za-z]", t):
            print(f"{nm} (parent={pt}): {t!r}")
    if not ascii_only:
        for nm, pt, t in texts:
            print(f"{nm}: {t!r}")


if __name__ == "__main__":
    main(sys.argv[1], len(sys.argv) > 2 and sys.argv[2] == "all")
