"""Find nodes by name across all UI JSONs and print file/node positions."""
import json
import os
import sys

def load_root(data):
    if isinstance(data, dict) and "Content" in data:
        inner = data["Content"]
        if isinstance(inner, dict) and "Content" in inner:
            inner = inner["Content"]
        if isinstance(inner, dict) and "ObjectData" in inner:
            return inner["ObjectData"]
        return inner
    return data

def walk(node, path=""):
    yield path, node
    for i, child in enumerate(node.get("Children", [])):
        yield from walk(child, f"{path}/{child.get('Name','?')}")

def pos(node):
    p = node.get("Position", {})
    s = node.get("Size", {})
    return p.get("X"), p.get("Y"), s.get("X"), s.get("Y")

def main(root_dir, patterns):
    for dirpath, _, files in os.walk(root_dir):
        for fn in files:
            if not fn.endswith(".json"):
                continue
            path = os.path.join(dirpath, fn)
            try:
                with open(path, encoding="utf-8") as fh:
                    root = load_root(json.load(fh))
            except Exception:
                continue
            for npath, node in walk(root):
                name = node.get("Name", "")
                if any(p.lower() in name.lower() for p in patterns):
                    x, y, w, h = pos(node)
                    print(f"{fn} :: {npath} pos=({x},{y}) size=({w}x{h})")

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2].split(","))
