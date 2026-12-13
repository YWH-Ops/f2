"""按尺寸查找目录中的 png 并导出图集中的指定帧。"""
import os
import plistlib
import sys

from PIL import Image

d = sys.argv[1]
w, h = int(sys.argv[2]), int(sys.argv[3])
frame_name = sys.argv[4]
out_path = sys.argv[5]

target = None
for name in os.listdir(d):
    if not name.lower().endswith(".png"):
        continue
    p = os.path.join(d, name)
    try:
        im = Image.open(p)
        if im.size == (w, h):
            target = (p, im)
            break
    except Exception:
        continue

if not target:
    print("no png of size %dx%d in %s" % (w, h, d))
    sys.exit(1)

p, im = target
print("found atlas png:", p)
data = plistlib.load(open(os.path.join(d, "Mc50L01o125T8737789Gz8820563731827Q99Hf785q5.plist"), "rb"))
frame = data["frames"][frame_name]
fx, fy = [int(v) for v in frame["frame"].strip("{}").split("},{")[0].split(",")]
fw, fh = [int(v) for v in frame["frame"].split("},{")[1].strip("{}").split(",")]
crop = im.crop((fx, fy, fx + fw, fy + fh))
crop.save(out_path)
print("saved frame %s (%dx%d) -> %s" % (frame_name, fw, fh, out_path))
