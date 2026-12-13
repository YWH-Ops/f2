"""以"6215 个城是否落在陆地像素上"为目标，搜 世界(x,y) -> 世界图(u,v) 的线性映射。
无真值点对时，这是唯一可判定的拟合准则。"""
import json

from PIL import Image

im = Image.open(r"E:\f2\fanby\godot_export\02_sprites_loose\jpg\jp_0011.jpg").convert("RGB")
W, H = im.size
px = im.load()


def land(u, v):
    x, y = int(u), int(v)
    if x < 0 or y < 0 or x >= W or y >= H:
        return False
    r, g, b = px[x, y]
    return r > 100 and r - b > 26


rows = json.load(open(r"E:\f2\fanby\khd\data\tables\world_city.tbl", encoding="utf-8"))
pts = []
for r in rows:
    wid = int(r["wid"])
    pts.append((wid // 10000, wid % 10000))
print("城", len(pts))
xs = [p[0] for p in pts]
ys = [p[1] for p in pts]
x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys)
print("世界 bbox", x0, x1, y0, y1)

best = []
for swap in (False, True):
    for fx in (False, True):
        for fy in (False, True):
            for mrg in (0.0, 0.06, 0.12):
                for sx_scale in (0.92, 1.0, 1.08):
                    # 世界 -> 0..1
                    for sy_scale in (0.92, 1.0, 1.08):
                        hit = 0
                        for (x, y) in pts:
                            nx = (x - x0) / (x1 - x0)
                            ny = (y - y0) / (y1 - y0)
                            if fx:
                                nx = 1 - nx
                            if fy:
                                ny = 1 - ny
                            if swap:
                                nx, ny = ny, nx
                            nx = (nx - 0.5) * sx_scale + 0.5
                            ny = (ny - 0.5) * sy_scale + 0.5
                            if land(nx * W, ny * H):
                                hit += 1
                        best.append((hit / len(pts), swap, fx, fy, mrg, sx_scale, sy_scale))

best.sort(reverse=True)
print("\nTop 10：")
for b in best[:10]:
    print(f"  落陆 {b[0]*100:5.1f}%  swap={b[1]} flipx={b[2]} flipy={b[3]} scale={b[5]}/{b[6]}")

# 落陆率的"随机基线"
import random
random.seed(1)
base = sum(1 for _ in range(4000) if land(random.uniform(0, W), random.uniform(0, H))) / 4000
print(f"\n图上陆地面积占比（随机点基线）= {base*100:.1f}%")
