"""MuMu 模拟器控制台：截图 + OCR + 点击（直连 MuMu 自带 adb，绕过 MCP OCR 故障）。

用法:
  python emu.py shot [name]          # 截图保存到 _peek/frames/<name>.png
  python emu.py ocr [name]           # 截图并 OCR，输出文字+中心坐标
  python emu.py tap x y              # 点击
  python emu.py swipe x1 y1 x2 y2 [ms]
  python emu.py key name             # go_back/go_home/...
  python emu.py find text            # OCR 后按正则输出匹配项（含坐标）
"""
import json
import os
import re
import subprocess
import sys
import time

ADB = r"D:\Program Files\Netease\MuMu\nx_main\adb.exe"
DEV = "127.0.0.1:16416"
FRAMES = r"e:\f2\fanby\_peek\frames"

KEYS = {
    "go_back": 4, "back": 4, "go_home": 3, "go_task": 187,
    "key_delete": 67, "key_enter": 66, "key_space": 62,
    "volume_up": 25, "volume_down": 24, "power": 26, "menu": 82,
}


def adb(*args, timeout=30):
    cmd = [ADB, "-s", DEV] + list(args)
    p = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout)
    return p.returncode, p.stdout


def shot(path):
    for i in range(3):
        rc, out = adb("exec-out", "screencap", "-p", timeout=40)
        if rc == 0 and out.startswith(b"\x89PNG"):
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "wb") as f:
                f.write(out)
            return path
        time.sleep(1)
    raise RuntimeError("screencap failed rc=%s len=%d" % (rc, len(out)))


def ocr(path, lang=None):
    from rapidocr_onnxruntime import RapidOCR
    engine = RapidOCR()
    result, _ = engine(path)
    items = []
    for box, text, conf in result or []:
        xs = [p[0] for p in box]
        ys = [p[1] for p in box]
        items.append({
            "cx": int((min(xs) + max(xs)) / 2),
            "cy": int((min(ys) + max(ys)) / 2),
            "text": text,
            "conf": round(float(conf), 3),
        })
    return items


def main():
    cmd = sys.argv[1] if len(sys.argv) > 1 else "help"
    if cmd in ("shot", "ocr"):
        name = sys.argv[2] if len(sys.argv) > 2 else time.strftime("em_%H%M%S")
        path = os.path.join(FRAMES, name + ".png")
        shot(path)
        print("saved", path)
        if cmd == "ocr":
            for it in sorted(ocr(path), key=lambda v: (v["cy"], v["cx"])):
                print("(%5d,%5d) %.2f  %s" % (it["cx"], it["cy"], it["conf"], it["text"]))
    elif cmd == "find":
        pat = sys.argv[2]
        name = sys.argv[3] if len(sys.argv) > 3 else time.strftime("em_%H%M%S")
        path = os.path.join(FRAMES, name + ".png")
        shot(path)
        hits = [it for it in ocr(path) if re.search(pat, it["text"]) and it["conf"] >= 0.4]
        for it in hits:
            print("(%5d,%5d) %.2f  %s" % (it["cx"], it["cy"], it["conf"], it["text"]))
        if not hits:
            print("NO MATCH", pat)
    elif cmd == "tap":
        rc, out = adb("shell", "input tap %s %s" % (sys.argv[2], sys.argv[3]))
        print("tap", sys.argv[2], sys.argv[3], "rc=", rc)
    elif cmd == "swipe":
        rc, out = adb("shell", "input swipe %s %s %s %s %s" % tuple(sys.argv[2:7]))
        print("swipe rc=", rc)
    elif cmd == "key":
        code = KEYS.get(sys.argv[2])
        if code is None:
            code = int(sys.argv[2])
        adb("shell", "input keyevent %d" % code)
        print("key", sys.argv[2], code)
    else:
        print(__doc__)


if __name__ == "__main__":
    main()
