"""Compare EN lang keys vs CN langcn: report EN keys missing in CN."""
import re
import sys

def load_keys(path):
    keys = {}
    try:
        with open(path, encoding="utf-8", errors="ignore") as fh:
            lines = fh.readlines()
    except OSError:
        return keys
    for i, line in enumerate(lines):
        m = re.search(r'initprop\s+"([^"]+)"', line)
        if m and i > 0:
            keys[m.group(1)] = lines[i - 1].strip()
    return keys

def main():
    en_path = r"e:\f2\fanby\_peek\lang_en.dis"
    cn_path = r"e:\f2\fanby\_peek\langcn_sm.dis"
    pattern = sys.argv[1] if len(sys.argv) > 1 else "report|skill|exp|convert"
    en = load_keys(en_path)
    cn = load_keys(cn_path)
    missing = []
    english_in_cn = []
    for k, v in en.items():
        if not re.search(pattern, k, re.I):
            continue
        if k not in cn:
            missing.append((k, v))
        elif not re.search(r"[一-鿿]", cn[k]):
            english_in_cn.append((k, cn[k]))
    print(f"EN keys matching /{pattern}/: {sum(1 for k in en if re.search(pattern, k, re.I))}")
    print(f"missing in CN: {len(missing)}")
    for k, v in missing[:40]:
        print(f"  MISS {k} = {v}")
    print(f"CN values without Chinese characters: {len(english_in_cn)}")
    for k, v in english_in_cn[:40]:
        print(f"  ENG {k} = {v}")

if __name__ == "__main__":
    main()
