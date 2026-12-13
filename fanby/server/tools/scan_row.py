"""扫描截图指定行的亮度分布，帮助定位按钮/图标位置。

用法: python scan_row.py <png> <y> [x0] [x1] [step]
"""
import sys

from PIL import Image

path = sys.argv[1]
y = int(sys.argv[2])
x0 = int(sys.argv[3]) if len(sys.argv) > 3 else 0
x1 = int(sys.argv[4]) if len(sys.argv) > 4 else 1080
step = int(sys.argv[5]) if len(sys.argv) > 5 else 20

im = Image.open(path).convert("RGB")
w, h = im.size
px = im.load()
if x1 > w:
    x1 = w

print("y=%d size=%dx%d" % (y, w, h))
line = []
for x in range(x0, x1, step):
    p = px[x, y]
    lum = int(p[0] * 0.3 + p[1] * 0.6 + p[2] * 0.1)
    line.append("%4d" % lum)
print("x: " + " ".join("%4d" % x for x in range(x0, x1, step)))
print("L: " + " ".join(line))
