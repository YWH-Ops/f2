# -*- coding: utf-8 -*-
"""在 stardust_ai7.apk 基础上放开「技能学习」的城池限制。

实机上给武将配技能时，点「可学习」只弹一句
    「需要回到所属城池内才能学习技能」
（HeroDetailInfoPanel.js: onLearnBtnClick ->
 SkillDataUtil.checkArmyCityStateWhileHeroLearnSkill(heroIdOrUid) 为 false 时
 走 TipsLayer 提示分支）。AI 托管把队伍派出去后，该检查恒为 false，
玩家再也无法给武将学技能。

这里把该 ifeq 的跳转目标改成 +0（不跳转），无条件走「打开技能面板」分支。
只改 5 字节中的 4 字节偏移，不改变字节码长度。
输出 stardust_ai8.apk。
"""
import os
import struct
import subprocess
import sys
import zipfile

sys.stdout.reconfigure(encoding="utf-8")

SRC = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai7.apk"
DST = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai8.apk"
KEYSTORE = r"E:\f2\fanby\_peek\debug.keystore"

JSC = ("assets/resourceclient_encrypt/05799afcc511/"
       "163518a23H49255951869611a75219511K7417714763.jsc")

O_IFEQ = 0xC5B4          # ifeq +154 -> c64e（弹「需要回到所属城池内」提示）
OLD = bytes([0x07, 0x00, 0x00, 0x00, 0x9A])
NEW = bytes([0x07, 0x00, 0x00, 0x00, 0x00])   # ifeq +0：不跳转，继续学习分支


def rc4(key, data):
    S = list(range(256))
    j = 0
    for i in range(256):
        j = (j + S[i] + key[i % len(key)]) & 255
        S[i], S[j] = S[j], S[i]
    i = j = 0
    out = bytearray()
    for b in data:
        i = (i + 1) & 255
        j = (j + S[i]) & 255
        S[i], S[j] = S[j], S[i]
        out.append(b ^ S[(S[i] + S[j]) & 255])
    return bytes(out)


def build_jsc(data):
    key = JSC.split("/")[-1][0:20:2].encode()
    assert data[:3] == b"\xef\xfe\x80", data[:3].hex()
    plain = bytearray(rc4(key, data[3:3 + 128]) + data[3 + 128:])
    assert bytes(plain[O_IFEQ:O_IFEQ + 5]) == OLD, \
        "ifeq 字节不符: %s" % bytes(plain[O_IFEQ:O_IFEQ + 5]).hex()

    new = bytearray(plain)
    new[O_IFEQ:O_IFEQ + 5] = NEW

    blob = b"\xef\xfe\x80" + rc4(key, bytes(new[:128])) + bytes(new[128:])
    print("jsc: ifeq 目标 +154 -> +0 @0x%05x, len %d -> %d"
          % (O_IFEQ, len(plain), len(new)))
    return blob


def main():
    zf = zipfile.ZipFile(SRC)
    jsc_new = build_jsc(zf.read(JSC))

    if os.path.exists(DST):
        os.remove(DST)
    zo = zipfile.ZipFile(DST, "w")
    for info in zf.infolist():
        if info.filename == JSC:
            zo.writestr(info, jsc_new, compress_type=info.compress_type)
            continue
        if info.filename.startswith("META-INF/"):
            continue
        zo.writestr(info, zf.read(info.filename), compress_type=info.compress_type)
    zo.close()
    zf.close()
    print("wrote", DST, os.path.getsize(DST))

    res = subprocess.run(
        ["jarsigner", "-keystore", KEYSTORE, "-storepass", "android",
         "-sigalg", "SHA256withRSA", "-digestalg", "SHA-256", DST, "androiddebugkey"],
        capture_output=True, text=True)
    print("jarsigner rc:", res.returncode)
    if res.returncode != 0:
        print(res.stdout[-2000:]); print(res.stderr[-2000:]); sys.exit(1)
    res = subprocess.run(["jarsigner", "-verify", DST], capture_output=True, text=True)
    print("verify:", (res.stdout or res.stderr).strip()[:120])


if __name__ == "__main__":
    main()
