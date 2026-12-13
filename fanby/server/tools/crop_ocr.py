"""裁剪截图区域并 OCR（可选放大），用于识别小字/图标旁文字。

用法: python crop_ocr.py <png> <x0> <y0> <x1> <y1> [scale] [conf]
"""
import sys

from PIL import Image
from rapidocr_onnxruntime import RapidOCR

path = sys.argv[1]
x0, y0, x1, y1 = map(int, sys.argv[2:6])
scale = float(sys.argv[6]) if len(sys.argv) > 6 else 2.0
conf = float(sys.argv[7]) if len(sys.argv) > 7 else 0.25

img = Image.open(path).convert("RGB")
crop = img.crop((x0, y0, x1, y1))
if scale != 1.0:
    crop = crop.resize((int(crop.width * scale), int(crop.height * scale)),
                       Image.LANCZOS)
tmp = r"e:\f2\fanby\.screenshots\.tmp\crop.png"
crop.save(tmp)

engine = RapidOCR()
result, _ = engine(tmp)
items = []
for box, text, c in result:
    xs = [p[0] for p in box]
    ys = [p[1] for p in box]
    cx = x0 + (min(xs) + max(xs)) / 2 / scale
    cy = y0 + (min(ys) + max(ys)) / 2 / scale
    items.append((cy, cx, text, c))

for cy, cx, text, c in sorted(items):
    if c >= conf:
        print(f"({cx:5.0f},{cy:5.0f}) conf={c:.2f}  {text}")
