"""查看 CocoStudio plist 图集的内容（帧名与位置）并导出指定帧。"""
import plistlib
import re
import sys

p = sys.argv[1]
want = sys.argv[2] if len(sys.argv) > 2 else None
raw = open(p, "rb").read()
try:
    data = plistlib.loads(raw)
except Exception as e:
    print("not a binary/xml plist:", e)
    print(raw[:800])
    sys.exit(0)
print("keys:", list(data.keys()))
frames = data.get("frames", {})
print("frames:", len(frames))
if want:
    for name, f in frames.items():
        if want in name:
            print("found:", name, f)
else:
    for name in list(frames)[:20]:
        print(name)
