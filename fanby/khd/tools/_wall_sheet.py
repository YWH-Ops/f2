import os
from PIL import Image, ImageDraw

src = r"E:\f2\fanby\godot_export\02_sprites\terrain_wall"
os.makedirs(r"E:\f2\fanby\khd\docs\shots\hud", exist_ok=True)

dirs = ["up", "down", "left", "right"]
vars_ = ["", "4", "angle", "angle4", "cornerangle", "cornerangle2", "cornerangle4", "door", "door2", "door4"]

CW, CH = 200, 150
LBL = 16
cols = len(vars_)
rows = len(dirs)
sheet = Image.new("RGBA", (cols * CW, rows * (CH + LBL)), (30, 34, 40, 255))
dr = ImageDraw.Draw(sheet)
for ri, d in enumerate(dirs):
    for ci, v in enumerate(vars_):
        name = d + v
        p = os.path.join(src, name + ".png")
        x = ci * CW
        y = ri * (CH + LBL)
        if os.path.exists(p):
            im = Image.open(p).convert("RGBA")
            sheet.alpha_composite(im, (x + (CW - im.width) // 2, y + LBL + (CH - im.height) // 2))
        dr.text((x + 4, y + 2), name, fill=(240, 200, 90, 255))
        dr.rectangle([x, y, x + CW - 1, y + CH + LBL - 1], outline=(90, 100, 110, 255))
sheet.save(r"E:\f2\fanby\khd\docs\shots\hud\wall_sheet.png")
print("ok", sheet.size)
