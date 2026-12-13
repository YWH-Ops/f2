"""6215 个 world_city 格的分布形状 vs APK 世界图。"""
import json

from PIL import Image

rows = json.load(open(r"E:\f2\fanby\khd\data\tables\world_city.tbl", encoding="utf-8"))
N = 1250
grid = [[0] * N for _ in range(N)]
for r in rows:
    wid = int(r["wid"])
    x, y = wid // 10000, wid % 10000
    if 0 <= x < N and 0 <= y < N:
        grid[y][x] = int(r["city_type"])

im = Image.new("RGB", (N, N), (18, 28, 40))
p = im.load()
COL = {6: (241, 196, 15), 7: (230, 126, 34), 8: (155, 89, 182), 9: (46, 204, 113)}
for y in range(N):
    for x in range(N):
        t = grid[y][x]
        if t:
            p[x, y] = COL.get(t, (255, 255, 255))

# 只裁有效 bbox
im = im.crop((6, 17, 1236, 1247))
im = im.resize((554, 546), Image.LANCZOS)
im.save(r"E:\f2\fanby\khd\docs\shots\hud\_world_shape.png")

# 并排
ref = Image.open(r"E:\f2\fanby\godot_export\02_sprites_loose\jpg\jp_0012.jpg").convert("RGB")
side = Image.new("RGB", (554 * 2 + 12, 546), (0, 0, 0))
side.paste(im, (0, 0))
side.paste(ref, (566, 0))
side.resize(((554 * 2 + 12) * 2, 546 * 2), Image.LANCZOS).save(
    r"E:\f2\fanby\khd\docs\shots\hud\_shape_vs_map.png")

# 空行/空列统计
empty_rows = sum(1 for y in range(N) if not any(grid[y]))
empty_cols = sum(1 for x in range(N) if not any(grid[y][x] for y in range(N)))
print("完全空行", empty_rows, " 完全空列", empty_cols)
print("总格", sum(sum(1 for v in row if v) for row in grid))
