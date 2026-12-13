"""多尺度 + 旋转 模板匹配（用于找 180° 旋转的箭头按钮）。"""
import sys

import numpy as np
from PIL import Image

icon = Image.open(sys.argv[1]).convert("RGB")
shot = Image.open(sys.argv[2]).convert("RGB")
shot_rgb = np.array(shot, dtype=np.float64)

best = []
for angle in (0, 180):
    base = icon.rotate(angle, expand=False, fillcolor=(0, 0, 0))
    base = base.convert("RGB")
    for scale in [1.0, 1.2, 1.4, 1.694, 1.8, 2.0]:
        tw, th = int(round(base.width * scale)), int(round(base.height * scale))
        if tw < 4 or th < 4 or tw > shot.width or th > shot.height:
            continue
        tmpl = np.array(base.resize((tw, th), Image.LANCZOS).convert("RGB"), dtype=np.float64)
        t = tmpl - tmpl.mean()
        tnorm = np.sqrt((t ** 2).sum())
        step = 4
        for y in range(0, shot.height - th, step):
            for x in range(0, shot.width - tw, step):
                win = shot_rgb[y:y + th, x:x + tw]
                wd = win - win.mean()
                wnorm = np.sqrt((wd ** 2).sum())
                if wnorm == 0 or tnorm == 0:
                    continue
                score = (wd * t).sum() / (wnorm * tnorm)
                best.append((score, x, y, tw, th))
best.sort(reverse=True)
picked = []
for score, x, y, tw, th in best:
    if all(abs(x - px) > tw or abs(y - py) > th for _, px, py, _, _ in picked):
        picked.append((score, x, y, tw, th))
    if len(picked) >= 8:
        break
for score, x, y, tw, th in picked:
    print("score=%.3f bbox=(%d,%d)-(%d,%d) center=(%d,%d) size=%dx%d" % (score, x, y, x + tw, y + th, x + tw // 2, y + th // 2, tw, th))
