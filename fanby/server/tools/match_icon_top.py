"""模板匹配：输出前 N 个互不重叠的匹配位置。"""
import sys

import numpy as np
from PIL import Image

icon = Image.open(sys.argv[1]).convert("RGB")
shot = Image.open(sys.argv[2]).convert("RGB")
scale = float(sys.argv[3]) if len(sys.argv) > 3 else 1.694
top_n = int(sys.argv[4]) if len(sys.argv) > 4 else 5

icon = icon.resize((int(round(icon.width * scale)), int(round(icon.height * scale))), Image.LANCZOS)
tmpl = np.array(icon, dtype=np.float64)
shot_rgb = np.array(shot, dtype=np.float64)
th, tw = tmpl.shape[0], tmpl.shape[1]
t = tmpl - tmpl.mean()
tnorm = np.sqrt((t ** 2).sum())

results = []
step = 3
for y in range(0, shot.height - th, step):
    for x in range(0, shot.width - tw, step):
        win = shot_rgb[y:y + th, x:x + tw]
        wd = win - win.mean()
        wnorm = np.sqrt((wd ** 2).sum())
        if wnorm == 0 or tnorm == 0:
            continue
        score = (wd * t).sum() / (wnorm * tnorm)
        results.append((score, x, y))
results.sort(reverse=True)
picked = []
for score, x, y in results:
    if all(abs(x - px) > tw or abs(y - py) > th for _, px, py in picked):
        picked.append((score, x, y))
    if len(picked) >= top_n:
        break
for score, x, y in picked:
    print("score=%.3f bbox=(%d,%d)-(%d,%d) center=(%d,%d)" % (score, x, y, x + tw, y + th, x + tw // 2, y + th // 2))
