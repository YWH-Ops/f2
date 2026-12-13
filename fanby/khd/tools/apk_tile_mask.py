"""解析 APK 地形基础砖：判定每块砖在哪几条菱形边上是水，产出海岸自动拼接表。

输出：
  tools/_tile_masks.json   { "3": {"n":0,"e":1,"s":0,"w":0, "water":0.42}, ... }
菱形 4 条边（等距视角）：
  NW = 左上边, NE = 右上边, SE = 右下边, SW = 左下边
idx = NW*1 + NE*2 + SE*4 + SW*8
"""
import json
from pathlib import Path
from PIL import Image

SRC = Path(r"E:\f2\fanby\godot_export\02_sprites\terrain_base_tile_ids")
OUT = Path(r"E:\f2\fanby\khd\tools\_tile_masks.json")


def classify(px):
    r, g, b = px[0], px[1], px[2]
    # 水：青蓝，b 明显偏高且整体偏冷；沙：暖，r>=g>=b
    return (b > r + 8) and (g > r)


def edge_ratio(img, corners, a, b, depth=0.22):
    """沿菱形某条边向内 depth 比例的带状区域里，水的占比。"""
    (x0, y0), (x1, y1) = a, b
    cnt = 0
    water = 0
    n = 24
    for i in range(n + 1):
        t = i / n
        ex = x0 + (x1 - x0) * t
        ey = y0 + (y1 - y0) * t
        cx, cy = img.width * 0.5, img.height * 0.5
        for j in range(1, 7):
            k = j / 7.0 * depth
            px = int(ex + (cx - ex) * k)
            py = int(ey + (cy - ey) * k)
            if 0 <= px < img.width and 0 <= py < img.height:
                p = img.getpixel((px, py))
                if p[3] < 40:
                    continue
                cnt += 1
                if classify(p):
                    water += 1
    return water / cnt if cnt else 0.0


result = {}
for f in sorted(SRC.glob("*.png"), key=lambda p: int(p.stem)):
    img = Image.open(f).convert("RGBA")
    w, h = img.size
    top, right, bottom, left = (w // 2, 0), (w - 1, h // 2), (w // 2, h - 1), (0, h // 2)
    rnw = edge_ratio(img, None, top, left)
    rne = edge_ratio(img, None, top, right)
    rse = edge_ratio(img, None, bottom, right)
    rsw = edge_ratio(img, None, bottom, left)
    # 整体水域占比
    tot = 0
    wc = 0
    for y in range(0, h, 2):
        for x in range(0, w, 2):
            p = img.getpixel((x, y))
            if p[3] < 40:
                continue
            tot += 1
            if classify(p):
                wc += 1
    result[f.stem] = {
        "nw": round(rnw, 3), "ne": round(rne, 3),
        "se": round(rse, 3), "sw": round(rsw, 3),
        "water": round(wc / tot, 3) if tot else 0.0,
        "size": [w, h],
    }

OUT.write_text(json.dumps(result, indent=1), encoding="utf-8")

# 控制台摘要：按 4 边是否过阈值给出掩码
print("id  NW   NE   SE   SW   water  mask")
mask_map = {}
for k, v in result.items():
    m = (1 if v["nw"] > 0.35 else 0) | (2 if v["ne"] > 0.35 else 0) | \
        (4 if v["se"] > 0.35 else 0) | (8 if v["sw"] > 0.35 else 0)
    mask_map.setdefault(m, []).append(k)
    print(f"{k:>3} {v['nw']:<5}{v['ne']:<5}{v['se']:<5}{v['sw']:<5}{v['water']:<6} {m}")
print("\nmask -> ids:", {k: v for k, v in sorted(mask_map.items())})
Path(r"E:\f2\fanby\khd\tools\_tile_mask_map.json").write_text(json.dumps(mask_map, indent=1), encoding="utf-8")
