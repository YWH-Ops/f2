"""把模拟器截图转成亮度/颜色热力图，用于'盲看'游戏画面。

用法: python analyze_screen.py <png> [cols] [rows] [ascii|color]
"""
import sys

from PIL import Image

path = sys.argv[1]
cols = int(sys.argv[2]) if len(sys.argv) > 2 else 60
rows = int(sys.argv[3]) if len(sys.argv) > 3 else 72
mode = sys.argv[4] if len(sys.argv) > 4 else "ascii"

img = Image.open(path).convert("RGB")
w, h = img.size
print("size", w, h, "grid", cols, rows)

small = img.resize((cols, rows))
px = small.load()

if mode == "ascii":
    ramp = " .:-=+*#%@"
    for r in range(rows):
        line = ""
        for c in range(cols):
            p = px[c, r]
            lum = (p[0] * 0.3 + p[1] * 0.6 + p[2] * 0.1)
            line += ramp[min(9, int(lum / 25.6))]
        print(line)
else:
    # 每个格子的主色调归类：暗/灰/暖/冷/亮
    for r in range(rows):
        line = ""
        for c in range(cols):
            p = px[c, r]
            lum = p[0] * 0.3 + p[1] * 0.6 + p[2] * 0.1
            mx, mn = max(p), min(p)
            sat = mx - mn
            if lum < 28:
                ch = "."
            elif sat < 24:
                ch = ":" if lum < 90 else ("-" if lum < 160 else "=")
            elif p[0] > p[2]:
                ch = "+" if lum < 140 else "*"
            else:
                ch = "-" if lum < 140 else "*"
            line += ch
        print(line)

# 找比均值亮 40+ 的格子（可能的高亮按钮）
vals = {}
for r in range(rows):
    for c in range(cols):
        p = px[c, r]
        vals[(c, r)] = p[0] * 0.3 + p[1] * 0.6 + p[2] * 0.1
avg = sum(vals.values()) / len(vals)
print("avg lum %.1f" % avg)
bright = sorted(((v, c, r) for (c, r), v in vals.items() if v > avg + 45),
                reverse=True)[:10]
for v, c, r in bright:
    print("  bright (%d,%d) lum=%3.0f -> tap (%d,%d)"
          % (c, r, v, (c + 0.5) * w / cols, (r + 0.5) * h / rows))
