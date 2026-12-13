"""验证 jp_0012（554x546 世界大陆图）能否作为世界底图：
   找等距投影  u=(x-y)*a+cx, v=(x+y)*b+cy，使 6215 个节点尽量落在陆地上。"""
import json
from PIL import Image

im = Image.open(r"E:\f2\fanby\godot_export\02_sprites_loose\jpg\jp_0012.jpg").convert("RGB")
W, H = im.size
px = im.load()

wc = json.load(open(r"E:\f2\fanby\khd\data\tables\world_city.tbl", encoding="utf-8"))
pts = []
for r in wc:
    w = int(r["wid"])
    pts.append((w // 10000, w % 10000, int(r["city_type"])))


def land(xx, yy):
    if xx < 0 or yy < 0 or xx >= W or yy >= H:
        return False
    r, g, b = px[xx, yy]
    # 陆地=棕橙(R>G>B 且够亮)；海/外圈=偏青灰或很暗
    return r > 95 and r > b + 25 and g > b + 8


print("图", W, H, " 节点", len(pts))
sx = [p[0] for p in pts]
sy = [p[1] for p in pts]
print("世界 x", min(sx), max(sx), " y", min(sy), max(sy))

best = None
import itertools
for a in [x / 1000 for x in range(160, 261, 10)]:
    for b in [x / 1000 for x in range(160, 261, 10)]:
        xs = [(p[0] - p[1]) * a for p in pts]
        ys = [(p[0] + p[1]) * b for p in pts]
        minx, maxx = min(xs), max(xs)
        miny, maxy = min(ys), max(ys)
        # 让点云包围盒居中到图上
        cx = (W - (maxx - minx)) * 0.5 - minx
        cy = (H - (maxy - miny)) * 0.5 - miny
        hit = sum(1 for p, u, v in zip(pts, xs, ys) if land(int(u + cx), int(v + cy)))
        rate = hit / len(pts)
        if best is None or rate > best[0]:
            best = (rate, a, b, cx, cy)
        print(f"a={a:.3f} b={b:.3f} 落陆率={rate*100:5.1f}%")

rate, a, b, cx, cy = best
print(f"\n最佳: a={a:.3f} b={b:.3f} c=({cx:.1f},{cy:.1f}) 落陆率={rate*100:.1f}%")

# 把结果叠到图上看
out = im.copy()
p2 = out.load()
for p in pts:
    u = int((p[0] - p[1]) * a + cx)
    v = int((p[0] + p[1]) * b + cy)
    for dx in (-1, 0, 1):
        for dy in (-1, 0, 1):
            if 0 <= u + dx < W and 0 <= v + dy < H:
                p2[u + dx, v + dy] = (0, 255, 0) if land(u, v) else (255, 0, 0)
out.save(r"E:\f2\fanby\khd\docs\shots\hud\_worldmap_fit.png")
print("叠加图 -> docs/shots/hud/_worldmap_fit.png")
