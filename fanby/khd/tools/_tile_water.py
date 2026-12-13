"""量 terrain_base_tile_ids 每张砖的"水"占位方向，输出自动拼砖用的查找表。"""
import glob
import json
import os

from PIL import Image

D = r"E:\f2\fanby\godot_export\02_sprites\terrain_base_tile_ids"
W, H = 200, 100


def is_water(p):
    r, g, b = p[0], p[1], p[2]
    if p[3] < 40:
        return False
    return b > r + 6 and b > 70 and g > r - 10


out = {}
for f in sorted(glob.glob(D + r"\*.png"), key=lambda p: int(os.path.basename(p)[:-4])):
    tid = int(os.path.basename(f)[:-4])
    im = Image.open(f).convert("RGBA").resize((W, H))
    px = im.load()
    # 菱形内部：|dx|/100 + |dy|/50 <= 1
    quad = {"N": [0, 0], "S": [0, 0], "W": [0, 0], "E": [0, 0]}
    tot = 0
    wat = 0
    for y in range(H):
        for x in range(W):
            dx = abs(x - W / 2) / (W / 2)
            dy = abs(y - H / 2) / (H / 2)
            if dx + dy > 1.0:
                continue
            tot += 1
            w = is_water(px[x, y])
            if w:
                wat += 1
            # 归到"最靠近的那条边"
            if dy >= dx:
                key = "S" if y > H / 2 else "N"
            else:
                key = "E" if x > W / 2 else "W"
            quad[key][0] += 1
            if w:
                quad[key][1] += 1
    ratio = round(wat / max(1, tot), 3)
    q = {k: round(v[1] / max(1, v[0]), 2) for k, v in quad.items()}
    out[tid] = {"water": ratio, "q": q}

for tid, v in out.items():
    print(f"{tid:3}  水占比 {v['water']:.2f}   N{v['q']['N']:.2f} S{v['q']['S']:.2f} W{v['q']['W']:.2f} E{v['q']['E']:.2f}")

json.dump(out, open(r"E:\f2\fanby\khd\tools\_tile_water.json", "w"), indent=1)
print("\n-> tools/_tile_water.json")
