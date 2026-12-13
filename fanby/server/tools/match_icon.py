"""在截图中模板匹配图标（多尺度），返回最佳匹配位置。"""
import sys

import numpy as np
from PIL import Image

icon_path = sys.argv[1]
shot_path = sys.argv[2]

icon = Image.open(icon_path).convert("RGBA")
icon = icon.crop(icon.split()[3].getbbox()) if icon.mode == "RGBA" else icon
icon_rgb = np.array(icon.convert("RGB"), dtype=np.float64)

shot = Image.open(shot_path).convert("RGB")
shot_rgb = np.array(shot, dtype=np.float64)

best = None
for scale in [1.0, 1.2, 1.5, 1.694, 1.75, 2.0, 2.2, 2.5]:
    tw, th = int(round(icon.width * scale)), int(round(icon.height * scale))
    if tw < 4 or th < 4 or tw > shot.width or th > shot.height:
        continue
    tmpl = np.array(icon.resize((tw, th), Image.LANCZOS).convert("RGB"), dtype=np.float64)
    # normalized cross-correlation via sliding dot product (stride 2 for speed)
    th2_h, th2_w = tmpl.shape[0], tmpl.shape[1]
    tmean = tmpl.mean()
    t = tmpl - tmean
    tnorm = np.sqrt((t ** 2).sum())
    for y in range(0, shot.height - th2_h, 6):
        for x in range(0, shot.width - th2_w, 6):
            win = shot_rgb[y:y + th2_h, x:x + th2_w]
            wmean = win.mean()
            wd = win - wmean
            wnorm = np.sqrt((wd ** 2).sum())
            if wnorm == 0 or tnorm == 0:
                continue
            score = (wd * t).sum() / (wnorm * tnorm)
            if best is None or score > best[0]:
                best = (score, x, y, tw, th)

if best:
    score, x, y, tw, th = best
    print("best match score=%.3f at (%d,%d) size=%dx%d center=(%d,%d)" % (score, x, y, tw, th, x + tw // 2, y + th // 2))
else:
    print("no match")
