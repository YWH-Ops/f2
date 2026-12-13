"""生成 APK 地图渲染数据表 data/map/tileset_apk.tbl

内容：
  tw/th          基础砖原生尺寸（200x100 菱形）
  tiles[]        地形基础砖：id + 4 边水域量（0/0.5/1）+ 全域水域占比 + 类别
  sprites{}      所有地图物件贴图的尺寸与锚点（不透明包围盒的底边中点），Godot 直接按锚点摆
产出只依赖导出包，可重复跑。
"""
import json
from pathlib import Path
from PIL import Image

SPR = Path(r"E:\f2\fanby\godot_export\02_sprites")
OUT = Path(r"E:\f2\fanby\khd\data\map\tileset_apk.tbl")
OUT.parent.mkdir(parents=True, exist_ok=True)

TW, TH = 200, 100


def is_water(px):
    r, g, b = px[0], px[1], px[2]
    return (b > r + 8) and (g > r)


def edge_water(img, a, b, depth=0.22):
    (x0, y0), (x1, y1) = a, b
    cx, cy = img.width * 0.5, img.height * 0.5
    water = total = 0
    n = 24
    for i in range(n + 1):
        t = i / n
        ex, ey = x0 + (x1 - x0) * t, y0 + (y1 - y0) * t
        for j in range(1, 7):
            k = j / 7.0 * depth
            px, py = int(ex + (cx - ex) * k), int(ey + (cy - ey) * k)
            if 0 <= px < img.width and 0 <= py < img.height:
                p = img.getpixel((px, py))
                if p[3] < 40:
                    continue
                total += 1
                water += 1 if is_water(p) else 0
    return water / total if total else 0.0


def quant(v):
    if v < 0.12:
        return 0.0
    if v < 0.85:
        return 0.5
    return 1.0


def bbox_anchor(im):
    a = im.split()[3]
    w, h = im.size
    minx, miny, maxx, maxy = w, h, -1, -1
    px = a.load()
    for y in range(h):
        for x in range(0, w, 2):
            if px[x, y] > 24:
                if x < minx:
                    minx = x
                if x > maxx:
                    maxx = x
                if y < miny:
                    miny = y
                if y > maxy:
                    maxy = y
    if maxx < 0:
        return {"w": w, "h": h, "ax": w // 2, "ay": h}
    return {"w": w, "h": h, "ax": (minx + maxx) // 2, "ay": maxy}


tiles = []
for f in sorted((SPR / "terrain_base_tile_ids").glob("*.png"), key=lambda p: int(p.stem)):
    img = Image.open(f).convert("RGBA")
    w, h = img.size
    top, right, bottom, left = (w // 2, 0), (w - 1, h // 2), (w // 2, h - 1), (0, h // 2)
    p = [quant(edge_water(img, top, left)), quant(edge_water(img, top, right)),
         quant(edge_water(img, bottom, right)), quant(edge_water(img, bottom, left))]
    tot = wc = 0
    px = img.load()
    for y in range(0, h, 2):
        for x in range(0, w, 2):
            q = px[x, y]
            if q[3] < 40:
                continue
            tot += 1
            wc += 1 if is_water(q) else 0
    ratio = wc / tot if tot else 0.0
    kind = "water" if ratio > 0.9 else ("coast" if ratio > 0.02 else "land")
    tiles.append({"id": int(f.stem), "p": p, "water": round(ratio, 3), "kind": kind})

# 沙漠里纯色差异不大的 20..37 是"内部杂色"变体，随机换用避免同一张图平铺
variety = [t["id"] for t in tiles if t["kind"] == "land" and t["water"] == 0.0]

SHEETS = ["terrain_ground_colors", "terrain_deco", "terrain_hill", "terrain_city_part",
          "terrain_city_part2", "terrain_army_select", "terrain_army_route", "terrain_flags",
          "terrain_fog", "ui_main_land_select", "terrain_wall"]
sprites = {}
for sheet in SHEETS:
    d = SPR / sheet
    if not d.exists():
        continue
    for f in sorted(d.glob("*.png")):
        try:
            im = Image.open(f).convert("RGBA")
        except Exception:
            continue
        sprites[f"{sheet}/{f.stem}"] = bbox_anchor(im)

data = {
    "tw": TW, "th": TH,
    "bg": "#151310",
    "tiles": tiles,
    "variety": variety,
    "sprites": sprites,
}
OUT.write_text(json.dumps(data, separators=(",", ":")), encoding="utf-8")
print("tiles:", len(tiles), "variety:", len(variety), "sprites:", len(sprites))
print("kinds:", {k: sum(1 for t in tiles if t["kind"] == k) for k in ("land", "coast", "water")})
print("out:", OUT, OUT.stat().st_size, "bytes")
