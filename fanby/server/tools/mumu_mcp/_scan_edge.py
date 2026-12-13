"""Fine scan of the right edge for bright/colorful icon blobs."""
import sys
from PIL import Image

img = Image.open(sys.argv[1]).convert("RGB")
w, h = img.size
px = img.load()
x0, x1 = int(sys.argv[2]), int(sys.argv[3])
for y in range(0, h, 8):
    cnt = 0
    cols = []
    for x in range(x0, x1, 4):
        r, g, b = px[x, y]
        mx, mn = max(r, g, b), min(r, g, b)
        if mx > 150 and (mx - mn) > 40:
            cnt += 1
            cols.append((x, r, g, b))
    if cnt >= 2:
        print("y=%d cnt=%d %s" % (y, cnt, cols[:4]))
