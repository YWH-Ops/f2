import os
from PIL import Image, ImageDraw

items = []
for d in ("terrain_city_part", "terrain_city_part2", "terrain_deco", "terrain_hill", "terrain_flags"):
    p = rf"E:\f2\fanby\godot_export\02_sprites\{d}"
    if not os.path.isdir(p):
        continue
    for f in sorted(os.listdir(p)):
        if f.lower().endswith(".png"):
            items.append((f"{d}/{f[:-4]}", os.path.join(p, f)))

CW, CH, LBL = 260, 200, 16
cols = 6
rows = (len(items) + cols - 1) // cols
sheet = Image.new("RGBA", (cols * CW, rows * (CH + LBL)), (30, 34, 40, 255))
dr = ImageDraw.Draw(sheet)
for i, (name, path) in enumerate(items):
    cx, cy = (i % cols) * CW, (i // cols) * (CH + LBL)
    im = Image.open(path).convert("RGBA")
    s = min(1.0, (CW - 8) / im.width, CH / im.height)
    if s < 1:
        im = im.resize((int(im.width * s), int(im.height * s)), Image.LANCZOS)
    sheet.alpha_composite(im, (cx + (CW - im.width) // 2, cy + LBL + (CH - im.height) // 2))
    dr.text((cx + 4, cy + 2), name, fill=(240, 200, 90, 255))
    dr.rectangle([cx, cy, cx + CW - 1, cy + CH + LBL - 1], outline=(90, 100, 110, 255))
sheet.save(r"E:\f2\fanby\khd\docs\shots\hud\city_parts_sheet.png")
print("ok", sheet.size, len(items))
