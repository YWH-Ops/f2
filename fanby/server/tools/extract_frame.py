"""从 plist 图集中导出指定帧（自动在目录中找同尺寸 png）。"""
import os
import plistlib
import sys

from PIL import Image

plist_path = sys.argv[1]
frame_name = sys.argv[2]
out_path = sys.argv[3]

data = plistlib.load(open(plist_path, "rb"))
print("metadata:", data.get("metadata"))
frame = data["frames"][frame_name]
rect = frame["frame"]
nums = [int(v) for v in rect.replace("{{", "").replace("}}", "").replace("{", "").replace("}", "").split(",")]
fx, fy, fw, fh = nums[0], nums[1], nums[2], nums[3]
size = [int(v) for v in data["metadata"]["size"].strip("{}").split(",")]
print("frame=", frame_name, rect, "texture size=", size)

d = os.path.dirname(plist_path)
target = None
for name in os.listdir(d):
    if not name.lower().endswith(".png"):
        continue
    try:
        im = Image.open(os.path.join(d, name))
        if im.size == tuple(size):
            target = im
            print("atlas png:", name, im.size)
            break
    except Exception:
        continue
if target is None:
    print("atlas png not found")
    sys.exit(1)

crop = target.crop((fx, fy, fx + fw, fy + fh)).convert("RGBA")
crop.save(out_path)
print("saved", out_path, crop.size)
