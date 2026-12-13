"""找到 plist 对应的图集 png 并导出指定帧为独立 png。"""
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
print("frame:", frame)
x, y = [int(v) for v in frame["frame"].strip("{}").split("},{")[0].strip("{}").split(",")]
w, h = [int(v) for v in frame["frame"].strip("{}").split(",")[-2:]]

d = os.path.dirname(plist_path)
for name in os.listdir(d):
    if name.lower().endswith(".png"):
        p = os.path.join(d, name)
        try:
            im = Image.open(p)
            print("candidate png:", name, im.size)
        except Exception:
            continue
