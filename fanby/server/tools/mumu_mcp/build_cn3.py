# -*- coding: utf-8 -*-
"""Build stardust_cn3.apk: stardust_cn.apk with libcocos2djs.so replaced by the
proven hook2.so (22-byte cocos2d::log("JSMSG: %s") stub at reportJSError entry)."""
import sys, os, zipfile
sys.stdout.reconfigure(encoding="utf-8")

SRC = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_cn.apk"
DST = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_cn3.apk"
LIB = "lib/armeabi-v7a/libcocos2djs.so"
HOOK_LIB = open(r"E:\f2\fanby\_peek\hook2.so", "rb").read()

zf = zipfile.ZipFile(SRC)
orig = zf.read(LIB)
assert len(orig) == len(HOOK_LIB), (len(orig), len(HOOK_LIB))
diff = [i for i in range(len(orig)) if orig[i] != HOOK_LIB[i]]
assert diff and diff[0] == 0x8F66CC and diff[-1] == 0x8F66E1 and len(diff) == 22, \
    (hex(diff[0]), hex(diff[-1]), len(diff))
print("lib diff: 0x%x..0x%x (%d bytes) as expected" % (diff[0], diff[-1], len(diff)))

if os.path.exists(DST):
    os.remove(DST)
zo = zipfile.ZipFile(DST, "w")
for info in zf.infolist():
    if info.filename == LIB:
        zo.writestr(info, HOOK_LIB, compress_type=info.compress_type)
        continue
    if info.filename.startswith("META-INF/"):
        continue
    zo.writestr(info, zf.read(info.filename), compress_type=info.compress_type)
zo.close()
zf.close()
print("wrote", DST, os.path.getsize(DST))
