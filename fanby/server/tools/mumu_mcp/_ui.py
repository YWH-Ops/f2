"""Dump CocosStudio UI JSON node tree (name/type/pos/size/text)."""
import json
import sys

def get_children(node):
    ch = node.get("Children")
    if ch is None:
        ch = node.get("children")
    return ch or []

def get_opts(node):
    o = node.get("options")
    if o is None:
        # sometimes flattened directly
        return node
    return o

def get_pos_size(node):
    opts = get_opts(node)
    p = opts.get("Position") or {}
    s = opts.get("Size") or {}
    x, y = opts.get("positionX"), opts.get("positionY")
    w, h = opts.get("width"), opts.get("height")
    if x is None and "X" in p:
        x = p.get("X")
    if y is None and "Y" in p:
        y = p.get("Y")
    if w is None and "X" in s:
        w = s.get("X")
    if h is None and "Y" in s:
        h = s.get("Y")
    return x, y, w, h

def walk(node, depth=0, out=None):
    if out is None:
        out = []
    name = node.get("Name", node.get("name", ""))
    ctype = node.get("ctype", "")
    opts = get_opts(node)
    px, py, w, h = get_pos_size(node)
    text = opts.get("text", "") or opts.get("LabelText", "")
    line = f"{'  '*depth}{ctype} {name} pos=({px},{py}) size=({w}x{h})"
    if text:
        line += f" text={text!r}"
    out.append(line)
    for child in get_children(node):
        walk(child, depth + 1, out)
    return out

def load_root(path):
    with open(path, encoding="utf-8") as fh:
        data = json.load(fh)
    if "Content" in data and isinstance(data["Content"], dict):
        inner = data["Content"]
        if "Content" in inner and isinstance(inner["Content"], dict):
            inner = inner["Content"]
        if "ObjectData" in inner:
            return inner["ObjectData"]
        return inner
    return data

def main(path, only=None):
    root = load_root(path)
    lines = walk(root)
    hits = 0
    for line in lines:
        if only and only.lower() not in line.lower():
            continue
        print(line)
        hits += 1
    if only:
        print(f"--- {hits} matching of {len(lines)} total ---")

if __name__ == "__main__":
    path = sys.argv[1]
    only = sys.argv[2] if len(sys.argv) > 2 else None
    main(path, only)

