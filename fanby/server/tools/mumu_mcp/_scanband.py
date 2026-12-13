"""Scan a horizontal band for colorful regions, report x-ranges."""
import sys
from PIL import Image

def main(path, y1, y2):
    img = Image.open(path).convert("RGB")
    w, h = img.size
    px = img.load()
    cols = []
    for x in range(0, w, 4):
        cnt = 0
        for y in range(y1, min(y2, h), 4):
            r, g, b = px[x, y]
            mx, mn = max(r, g, b), min(r, g, b)
            if mx > 190 and (mx - mn) > 50:
                cnt += 1
        cols.append((x, cnt))
    groups = []
    cur = None
    for x, c in cols:
        if c > 2:
            if cur is None:
                cur = [x, x]
            else:
                cur[1] = x
        else:
            if cur is not None and cur[1] - cur[0] > 8:
                groups.append(tuple(cur))
            cur = None
    if cur is not None and cur[1] - cur[0] > 8:
        groups.append(tuple(cur))
    for g in groups:
        print(f"x {g[0]}-{g[1]}")

if __name__ == "__main__":
    main(sys.argv[1], int(sys.argv[2]), int(sys.argv[3]))
