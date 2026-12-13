"""裁剪截图区域并放大（用于 OCR 小图标区域）。"""
import sys

from PIL import Image

src, out, x0, y0, x1, y1, scale = sys.argv[1], sys.argv[2], *map(int, sys.argv[3:8])
im = Image.open(src).convert("RGB")
crop = im.crop((x0, y0, x1, y1))
crop = crop.resize((crop.width * scale, crop.height * scale), Image.LANCZOS)
crop.save(out)
print("saved %s %sx%s" % (out, crop.width, crop.height))
