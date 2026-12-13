"""扫描截图中偏红的像素簇（用于定位战报入口的 icon_notice 红点等元素）。"""
import sys

from PIL import Image

path = sys.argv[1]
im = Image.open(path).convert("RGB")
w, h = im.size
px = im.load()
clusters = []
for y in range(0, h, 2):
    for x in range(0, w, 2):
        r, g, b = px[x, y]
        if r > 140 and g < 100 and b < 100 and r - g > 60 and r - b > 60:
            clusters.append((x, y))
boxes = {}
for x, y in clusters:
    key = (x // 40, y // 40)
    boxes.setdefault(key, []).append((x, y))
print("red pixels:", len(clusters))
# merge adjacent 40x40 cells into regions
groups = []
seen = set()
keys = sorted(boxes)
for key in keys:
    if key in seen:
        continue
    stack = [key]
    comp = []
    seen.add(key)
    while stack:
        k = stack.pop()
        if k not in boxes:
            continue
        comp.extend(boxes[k])
        seen.add(k)
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                nk = (k[0] + dx, k[1] + dy)
                if nk in boxes and nk not in seen:
                    seen.add(nk)
                    stack.append(nk)
    xs = [p[0] for p in comp]
    ys = [p[1] for p in comp]
    if len(comp) >= 8:
        groups.append((min(xs), min(ys), max(xs), max(ys), len(comp)))
for x0, y0, x1, y1, n in sorted(groups, key=lambda g: -g[4]):
    print("blob bbox=(%d,%d)-(%d,%d) px=%d center=(%d,%d)" % (x0, y0, x1, y1, n, (x0 + x1) // 2, (y0 + y1) // 2))
