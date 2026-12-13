"""OCR 模拟器截图，输出所有文字及其中心坐标（用于定位按钮点击）。

用法: python ocr_screen.py <png> [confidence]
"""
import sys

from rapidocr_onnxruntime import RapidOCR

engine = RapidOCR()
path = sys.argv[1]
min_conf = float(sys.argv[2]) if len(sys.argv) > 2 else 0.4

result, _ = engine(path)
if not result:
    print("no text")
    sys.exit(0)

items = []
for box, text, conf in result:
    xs = [p[0] for p in box]
    ys = [p[1] for p in box]
    x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys)
    items.append((y0, x0, (x0 + x1) / 2, (y0 + y1) / 2, text, conf))

for y0, x0, cx, cy, text, conf in sorted(items):
    if conf < min_conf:
        continue
    print(f"({cx:5.0f},{cy:5.0f}) conf={conf:.2f}  {text}")
