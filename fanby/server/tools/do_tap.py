"""点击指定坐标（可选先等待）。

用法: python do_tap.py <x> <y> [pre_wait] [post_wait]
"""
import subprocess
import sys
import time

ADB = r"C:\Users\yangwh\Documents\bypass\libraries\adb.exe"
DEV = "127.0.0.1:7555"

x, y = int(sys.argv[1]), int(sys.argv[2])
pre = float(sys.argv[3]) if len(sys.argv) > 3 else 0.3
post = float(sys.argv[4]) if len(sys.argv) > 4 else 0.8

time.sleep(pre)
subprocess.run([ADB, "-s", DEV, "shell", "input", "tap", str(x), str(y)], check=True)
print("tapped (%d,%d)" % (x, y))
time.sleep(post)
