"""Find colorful bright regions across the whole screenshot in a coarse grid."""
import sys
from PIL import Image

def main(path, step=24, thresh=3):
    img = Image.open(path).convert("RGB")
    w, h = img.size
    px = img.load()
    hits = {}
    for y in range(0, h, step):
        cnt = 0
        for x in range(0, w, step):
            r, g, b = px[x, y]
            mx, mn = max(r, g, b), min(r, g, b)
            if mx > 190 and (mx - mn) > 50:
                cnt += 1
        if cnt >= thresh:
            hits[y] = cnt
    # group rows
    groups = []
    ys = sorted(hits)
    cur = None
    for y in ys:
        if cur is None:
            cur = [y, y]
        elif y - cur[1] <= step * 2:
            cur[1] = y
        else:
            groups.append(tuple(cur))
            cur = [y, y]
    if cur:
        groups.append(tuple(cur))
    for g in groups:
        print(f"rows {g[0]}-{g[1]}")

if __name__ == "__main__":
    main(sys.argv[1])
