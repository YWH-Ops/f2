import sys
from PIL import Image

img = Image.open(sys.argv[1]).convert("RGB")
w, h = img.size
px = img.load()
x0, x1 = int(sys.argv[2]), int(sys.argv[3])
for y in range(0, h, 6):
    cnt = 0
    pts = []
    for x in range(x0, x1, 3):
        r, g, b = px[x, y]
        if r > 160 and g < 100 and b < 100:
            cnt += 1
            pts.append((x, r, g, b))
    if cnt >= 2:
        print("y=%d cnt=%d %s" % (y, cnt, pts[:3]))
