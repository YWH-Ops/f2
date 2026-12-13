"""生成世界海陆掩码 + 海岸砖查找表。

思路：
  - 种子 = 6215 个有数据的格子（城/区块），这些必须站在陆地上
  - 轮廓 = APK 世界图 jp_0011 的海陆形状（554x546 二值）
  - 合成：离种子 <= R 格一律算陆地（保证城不泡在海里），更远处按 APK 图的轮廓
  - 输出 1250x1250 灰度 PNG（255=陆 0=海），Godot 直接按像素采样
"""
import json

import numpy as np
from PIL import Image

N = 1250
MASK = r"E:\f2\fanby\godot_export\02_sprites_loose\jpg\jp_0011.jpg"
OUT = r"E:\f2\fanby\khd\assets\map\world_land.png"
R = 9  # 城周围保底陆地半径

rows = json.load(open(r"E:\f2\fanby\khd\data\tables\world_city.tbl", encoding="utf-8"))
seed = np.zeros((N, N), dtype=bool)
for r in rows:
    wid = int(r["wid"])
    x, y = wid // 10000, wid % 10000
    if 0 <= x < N and 0 <= y < N:
        seed[y, x] = True
print("种子格", int(seed.sum()))

# --- chamfer 距离变换（两遍扫描）
BIG = 4096.0
d = np.where(seed, 0.0, BIG)
for y in range(N):
    row = d[y]
    for x in range(N):
        v = row[x]
        if x:
            v = min(v, row[x - 1] + 1.0)
        if y:
            up = d[y - 1]
            v = min(v, up[x] + 1.0)
            if x:
                v = min(v, up[x - 1] + 1.4142)
            if x + 1 < N:
                v = min(v, up[x + 1] + 1.4142)
        row[x] = v
for y in range(N - 1, -1, -1):
    row = d[y]
    for x in range(N - 1, -1, -1):
        v = row[x]
        if x + 1 < N:
            v = min(v, row[x + 1] + 1.0)
        if y + 1 < N:
            dn = d[y + 1]
            v = min(v, dn[x] + 1.0)
            if x:
                v = min(v, dn[x - 1] + 1.4142)
            if x + 1 < N:
                v = min(v, dn[x + 1] + 1.4142)
        row[x] = v

near = d <= R
print("保底陆地格", int(near.sum()))

# --- APK 世界图的海陆
im = Image.open(MASK).convert("RGB")
W, H = im.size
a = np.asarray(im).astype(np.int16)
land_map = (a[:, :, 0] > 100) & ((a[:, :, 0] - a[:, :, 2]) > 26)
print("图内陆地占比", round(land_map.mean(), 3))

xs = np.arange(N)
u = (xs * (W - 1) / (N - 1)).astype(int)
v = (xs * (H - 1) / (N - 1)).astype(int)
scaled = land_map[np.ix_(v, u)]

land = near | scaled
img = Image.fromarray((land * 255).astype(np.uint8), "L")
img.save(OUT)
print("陆地占比", round(land.mean(), 3), "-> ", OUT)

# --- 海岸砖查找表：16 种四邻水位 -> 砖 id（用实测水向 q 匹配）
tq = json.load(open(r"E:\f2\fanby\khd\tools\_tile_water.json"))
cand = [int(k) for k in tq if 10 <= int(k) <= 19]
table = {}
for mask in range(16):
    want = {"N": 1.0 if mask & 1 else 0.0, "S": 1.0 if mask & 2 else 0.0,
            "W": 1.0 if mask & 4 else 0.0, "E": 1.0 if mask & 8 else 0.0}
    best = None
    for tid in cand:
        q = tq[str(tid)]["q"]
        e = sum((q[k] - want[k]) ** 2 for k in "NSWE")
        if best is None or e < best[0]:
            best = (e, tid)
    table[mask] = best[1]
print("\n海岸砖表（bit1=N 2=S 4=W 8=E）:")
for m in range(16):
    print(f"  {m:2}  N{m&1} S{(m>>1)&1} W{(m>>2)&1} E{(m>>3)&1} -> {table[m]}")

json.dump({str(k): v for k, v in table.items()},
          open(r"E:\f2\fanby\khd\tools\_coast_table.json", "w"), indent=1)
print("\n-> tools/_coast_table.json")
