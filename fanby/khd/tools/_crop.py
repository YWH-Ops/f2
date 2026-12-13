import sys
from PIL import Image

src = sys.argv[1] if len(sys.argv) > 1 else r"E:\f2\fanby\khd\docs\shots\hud\world4.png"
box = sys.argv[2] if len(sys.argv) > 2 else "700,240,1340,620"
x0, y0, x1, y1 = [int(v) for v in box.split(",")]
im = Image.open(src)
crop = im.crop((x0, y0, x1, y1))
crop = crop.resize((crop.width * 2, crop.height * 2), Image.LANCZOS)
out = src.replace(".png", "_crop.png")
crop.save(out)
print(out, crop.size)
