import json
from PIL import Image
import os

d = json.load(open(r"E:\f2\fanby\khd\data\tables\res_output.tbl", encoding="utf-8"))
print("res_output 行数", len(d))
for r in d[:8]:
    print("  ", json.dumps(r, ensure_ascii=False))

base = r"E:\f2\fanby\godot_export\02_sprites\terrain_ground_colors"
print("\nres_* 尺寸:")
for f in sorted(os.listdir(base)):
    if f.startswith("res_") and f.endswith(".png"):
        im = Image.open(os.path.join(base, f))
        print(f"  {f[:-4]:8} {im.size}")
