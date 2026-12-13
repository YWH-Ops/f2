import os
from PIL import Image

roots = [r"E:\f2\fanby\godot_export\02_sprites_loose", r"E:\f2\fanby\godot_export\01_raw"]
big = []
for root in roots:
    for dp, _, fs in os.walk(root):
        for f in fs:
            if not f.lower().endswith((".png", ".jpg", ".jpeg")):
                continue
            p = os.path.join(dp, f)
            try:
                im = Image.open(p)
                w, h = im.size
            except Exception:
                continue
            if w >= 1000 or h >= 1000:
                big.append((w * h, w, h, os.path.getsize(p), p))
big.sort(reverse=True)
print("大图（宽或高 ≥1000）共", len(big))
for a, w, h, sz, p in big[:25]:
    print(f"  {w:5}x{h:<5} {sz/1024:9.0f}KB  {p}")
print("\n总图片数：", sum(1 for r in roots for dp, _, fs in os.walk(r) for f in fs if f.lower().endswith((".png", ".jpg", ".jpeg"))))
