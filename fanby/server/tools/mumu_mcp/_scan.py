"""Scan the right edge of a screenshot for non-background colored regions (icons)."""
import sys
from PIL import Image

def main(path, x1, x2):
    img = Image.open(path).convert("RGB")
    w, h = img.size
    px = img.load()
    rows = []
    for y in range(h):
        # count saturated / bright distinct pixels in the strip
        cnt = 0
        for x in range(x1, min(x2, w), 4):
            r, g, b = px[x, y]
            mx, mn = max(r, g, b), min(r, g, b)
            if mx > 200 and (mx - mn) > 60:  # colorful bright
                cnt += 1
        rows.append(cnt)
    # group consecutive rows with cnt>2
    groups = []
    cur = None
    for y, c in enumerate(rows):
        if c > 2:
            if cur is None:
                cur = [y, y]
            else:
                cur[1] = y
        else:
            if cur is not None:
                if cur[1] - cur[0] > 10:
                    groups.append(tuple(cur))
                cur = None
    if cur is not None and cur[1] - cur[0] > 10:
        groups.append(tuple(cur))
    for g in groups:
        print(f"rows {g[0]}-{g[1]} (height {g[1]-g[0]})")

if __name__ == "__main__":
    main(sys.argv[1], int(sys.argv[2]), int(sys.argv[3]))
