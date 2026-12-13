"""对比两帧截图，输出差异区域（用于定位引导高亮/动画）。

用法: python diff_frames.py <a.png> <b.png> [grid]
"""
import sys

from PIL import Image, ImageChops

pa, pb = sys.argv[1], sys.argv[2]
cols = int(sys.argv[3]) if len(sys.argv) > 3 else 60

a = Image.open(pa).convert("RGB")
b = Image.open(pb).convert("RGB")
w, h = a.size
diff = ImageChops.difference(a, b)
# 转灰度并放大差异
gray = diff.convert("L").point(lambda v: min(255, v * 6))

small = gray.resize((cols, max(1, int(cols * h / w * 0.5))))
px = small.load()
rows = small.height
ramp = " .:-=+*#%@"
for r in range(rows):
    line = ""
    for c in range(cols):
        line += ramp[min(9, px[c, r] // 26)]
    print(line)

# 统计差异热点
import collections
buckets = collections.Counter()
sw, sh = w / cols, h / rows
for r in range(rows):
    for c in range(cols):
        if px[c, r] > 100:
            cx = int((c + 0.5) * sw)
            cy = int((r + 0.5) * sh)
            buckets[(cx // 40 * 40, cy // 40 * 40)] += 1
print("hot buckets (x,y,count):",
      sorted(buckets.items(), key=lambda kv: -kv[1])[:10])
