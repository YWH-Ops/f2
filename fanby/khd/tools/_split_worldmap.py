"""把 554x546 世界图按州界线切成块，看能不能分出 ~10 个州。"""
import json
from collections import deque
from PIL import Image

src = r"E:\f2\fanby\godot_export\02_sprites_loose\jpg\jp_0012.jpg"
im = Image.open(src).convert("RGB")
W, H = im.size
px = im.load()


def is_land(x, y):
    r, g, b = px[x, y]
    return r > 105 and r - b > 28


# 腐蚀一圈，把 1px 的州界细线断开
er = [[False] * W for _ in range(H)]
for y in range(1, H - 1):
    for x in range(1, W - 1):
        if is_land(x, y) and is_land(x - 1, y) and is_land(x + 1, y) and is_land(x, y - 1) and is_land(x, y + 1):
            er[y][x] = True

seen = [[False] * W for _ in range(H)]
blocks = []
for y in range(H):
    for x in range(W):
        if not er[y][x] or seen[y][x]:
            continue
        q = deque([(x, y)])
        seen[y][x] = True
        n = 0
        x0 = x1 = x
        y0 = y1 = y
        while q:
            cx, cy = q.popleft()
            n += 1
            x0, x1 = min(x0, cx), max(x1, cx)
            y0, y1 = min(y0, cy), max(y1, cy)
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                nx, ny = cx + dx, cy + dy
                if 0 <= nx < W and 0 <= ny < H and er[ny][nx] and not seen[ny][nx]:
                    seen[ny][nx] = True
                    q.append((nx, ny))
        if n > 300:
            blocks.append((n, x0, y0, x1, y1))

blocks.sort(reverse=True)
print(f"分出 {len(blocks)} 块（>300px）：")
for i, (n, x0, y0, x1, y1) in enumerate(blocks):
    print(f"  {i:2} 面积{n:6}  bbox=({x0},{y0})-({x1},{y1})  宽{x1-x0+1} 高{y1-y0+1}")

# 与世界侧州框对照
wa = json.load(open(r"E:\f2\fanby\khd\data\tables\world_anchor.tbl", encoding="utf-8"))
print("\n世界侧州框（world_anchor）：")
for r in wa:
    lw, ru = int(r["left_down_wid"]), int(r["right_up_wid"])
    print(f"  州{r['region_id']:2}  x {lw//10000}..{ru//10000} (宽{ru//10000-lw//10000})  "
          f"y {lw%10000}..{ru%10000} (高{ru%10000-lw%10000})  anchor=({int(r['anchor_wid'])//10000},{int(r['anchor_wid'])%10000})")
