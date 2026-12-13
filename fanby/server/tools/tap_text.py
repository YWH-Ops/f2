"""截图 -> OCR -> 点击匹配文字（支持正则，取第 n 个匹配）。

用法:
  python tap_text.py <pattern> [n] [conf] [pre_wait] [post_wait]
pattern 为大小写敏感的子串或正则；n 从 1 开始。
例: python tap_text.py 建立势力 ; python tap_text.py "区" 2
"""
import re
import subprocess
import sys
import time

ADB = r"D:\Program Files\Netease\MuMu\nx_main\adb.exe"
DEV = "127.0.0.1:16416"
SHOT = r"e:\f2\fanby\.screenshots\.tmp\shot.png"
from rapidocr_onnxruntime import RapidOCR

pattern = sys.argv[1]
n = int(sys.argv[2]) if len(sys.argv) > 2 else 1
conf = float(sys.argv[3]) if len(sys.argv) > 3 else 0.4
pre_wait = float(sys.argv[4]) if len(sys.argv) > 4 else 0.3
post_wait = float(sys.argv[5]) if len(sys.argv) > 5 else 0.8

engine = RapidOCR()
time.sleep(pre_wait)
subprocess.run([ADB, "-s", DEV, "shell", "screencap", "-p", "/sdcard/shot.png"], check=True)
subprocess.run([ADB, "-s", DEV, "pull", "/sdcard/shot.png", SHOT],
               check=True, capture_output=True)

result, _ = engine(SHOT)
items = []
for box, text, c in result:
    xs = [p[0] for p in box]
    ys = [p[1] for p in box]
    items.append(((min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2, text, c))

hits = [it for it in items if c >= conf and re.search(pattern, it[2])]
if not hits:
    print("NO MATCH for %r (all: %s)" % (pattern, [it[2] for it in items]))
    sys.exit(1)

i = min(n, len(hits)) - 1
cx, cy, text, c = hits[i]
print("tap #%d (%d,%d) %r conf=%.2f" % (i + 1, cx, cy, text, c))
# adb input tap 只接受整数
subprocess.run([ADB, "-s", DEV, "shell", "input", "tap", str(int(cx)), str(int(cy))], check=True)
time.sleep(post_wait)
