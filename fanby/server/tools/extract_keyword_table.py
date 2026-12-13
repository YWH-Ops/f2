"""从 reportdetail.dis 提取 m_warRoundKeyword 表的 [索引, 文案] 列表。"""
import re

lines = open(r"e:\f2\fanby\_peek\session_1112\reportdetail.dis", encoding="utf-8", errors="replace").read().splitlines()
entries = []
i = 0
while i < len(lines):
    if 'getprop      "m_warRoundKeyword"' in lines[i] and "initprop" not in lines[i - 1] and "setelem" not in lines[i - 1]:
        # collect the following constant index and string
        j = i + 1
        idx = None
        text = None
        while j < min(i + 30, len(lines)):
            m = re.search(r"^\S+ +(?:int8|uint16|uint8|int16) +(\d+)", lines[j])
            if m and idx is None:
                idx = int(m.group(1))
            m2 = re.search(r'^\S+ +string +"(.*)"', lines[j])
            if m2 and text is None:
                text = m2.group(1)
                break
            j += 1
        if idx is not None and text is not None:
            entries.append((idx, text))
    i += 1

# dedupe keep first
seen = set()
for idx, text in entries:
    if idx in seen:
        continue
    seen.add(idx)
    print("%4d: %s" % (idx, text))
print("total:", len(seen))
