"""Dump Language_ui_cn-style .dis tables with key=value pairs, flag empty/English."""
import re
import sys

def main(path, flag=False):
    with open(path, encoding="utf-8", errors="ignore") as fh:
        lines = fh.readlines()
    entries = []
    for i in range(1, len(lines)):
        m = re.search(r'initprop\s+"([^"]+)"', lines[i])
        if not m:
            continue
        key = m.group(1)
        val = lines[i - 1]
        vm = re.search(r'string\s+"(.*)"', val)
        value = vm.group(1) if vm else ""
        entries.append((i + 1, key, value))
    print(f"total keys: {len(entries)}")
    if flag:
        for ln, k, v in entries:
            if v == "" or not re.search(r"[一-鿿]", v):
                print(f"{ln}: {k} = {v!r}")
    else:
        for ln, k, v in entries[:200]:
            print(f"{ln}: {k} = {v!r}")

if __name__ == "__main__":
    main(sys.argv[1], len(sys.argv) > 2)
