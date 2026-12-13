import json
from PIL import Image

im = Image.open(r"E:\f2\fanby\godot_export\02_sprites_loose\jpg\jp_0012.jpg").convert("RGB")
W, H = im.size
px = im.load()


def land(x, y):
    if x < 0 or y < 0 or x >= W or y >= H:
        return None
    r, g, b = px[x, y]
    return r > 105 and r - b > 28


rows = json.load(open(r"E:\f2\fanby\khd\data\tables\client_mini_map_name.tbl", encoding="utf-8"))
for gi in range(4):
    for off in (0, 200, 250, 290, 300):
        hit = out = 0
        for r in rows:
            g = [p for p in str(r["pos"]).split(";") if p.strip()]
            x, y = [int(v) for v in g[gi].split(",")]
            v = land(x + off, y + off)
            if v is None:
                out += 1
            elif v:
                hit += 1
        print(f"第{gi+1}组 offset={off:3}  落陆 {hit:3}  出海 {out:3}  落陆率 {hit/len(rows)*100:5.1f}%")
    print()
