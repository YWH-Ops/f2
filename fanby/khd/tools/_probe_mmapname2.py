import json
from PIL import Image

im = Image.open(r"E:\f2\fanby\godot_export\02_sprites_loose\jpg\jp_0012.jpg").convert("RGB")
W, H = im.size

rows = json.load(open(r"E:\f2\fanby\khd\data\tables\client_mini_map_name.tbl", encoding="utf-8"))
groups = [[], [], [], []]
for r in rows:
    parts = [p for p in str(r["pos"]).split(";") if p.strip()]
    for i, p in enumerate(parts[:4]):
        x, y = [int(v) for v in p.split(",")]
        groups[i].append((x, y))

for i, g in enumerate(groups):
    xs = [p[0] for p in g]
    ys = [p[1] for p in g]
    print(f"第{i+1}组: x {min(xs)}..{max(xs)}  y {min(ys)}..{max(ys)}  共{len(g)}")

for off in (0, 290):
    out = im.copy()
    p2 = out.load()
    for i, g in enumerate(groups):
        col = [(255, 60, 60), (60, 255, 60), (60, 160, 255), (255, 230, 60)][i]
        for (x, y) in g:
            u, v = x + off, y + off
            if 0 <= u < W and 0 <= v < H:
                p2[u, v] = col
    out = out.resize((W * 2, H * 2), Image.LANCZOS)
    out.save(rf"E:\f2\fanby\khd\docs\shots\hud\_mmap_off{off}.png")
    print("输出", rf"_mmap_off{off}.png")
