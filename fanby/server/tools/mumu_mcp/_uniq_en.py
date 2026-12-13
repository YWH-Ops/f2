"""Collect unique ASCII text values across all live_dec CSB jsons."""
import os
import re
import sys
from collections import Counter

sys.path.insert(0, r"E:\f2\fanby\server\tools\mumu_mcp")
from _ui import load_root, get_children, get_opts


def collect(node, out):
    opts = get_opts(node)
    text = opts.get("text", "") or opts.get("LabelText", "")
    if isinstance(text, str) and text and re.search(r"[A-Za-z]", text):
        out.append(text)
    for c in get_children(node):
        collect(c, out)


def main(root):
    counter = Counter()
    for dirpath, _, files in os.walk(root):
        for fn in files:
            if not fn.endswith(".json"):
                continue
            p = os.path.join(dirpath, fn)
            try:
                r = load_root(p)
            except Exception:
                continue
            out = []
            collect(r, out)
            counter.update(out)
    for t, c in counter.most_common():
        print(f"{c:4d}  {t!r}")


if __name__ == "__main__":
    main(sys.argv[1])
