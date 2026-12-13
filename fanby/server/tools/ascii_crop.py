"""把截图的某个区域渲染成 ASCII 亮度图，用于目视按钮/图标布局。

用法: python ascii_crop.py <png> <x0> <y0> <x1> <y1> [cols]
"""
import sys

from PIL import Image

path = sys.argv[1]
x0, y0, x1, y1 = map(int, sys.argv[2:6])
cols = int(sys.argv[6]) if len(sys.argv) > 6 else 90

im = Image.open(path).convert("RGB")
crop = im.crop((x0, y0, x1, y1))
# 等比缩放到 cols 宽
rows = max(1, int(cols * crop.height / crop.width * 0.5))
small = crop.resize((cols, rows))
ramp = " .:-=+*#%@"
px = small.load()
for r in range(rows):
    line = ""
    for c in range(cols):
        p = px[c, r]
        lum = p[0] * 0.3 + p[1] * 0.6 + p[2] * 0.1
        line += ramp[min(9, int(lum / 25.6))]
    print(line)
print("crop region: %s, grid %dx%d, x step %d px, y step %d px"
      % ((x0, y0, x1, y1), cols, rows,
         crop.width / cols, crop.height / rows))
