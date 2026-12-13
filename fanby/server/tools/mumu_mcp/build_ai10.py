# -*- coding: utf-8 -*-
"""在 stardust_ai9.apk 基础上放开「技能兵种限制」。

实机上点开技能列表、点技能图标，只弹一句「兵种不符」，学习流程走不下去。
原因是 SkillItem.js 的 skillLimitLearn（0x1519 处的 ifeq）在
「技能要求的兵种/国家与武将不符」时返回「限制」，调用处便只弹提示、
不发学习协议。服务端 cmd 71（SKILL_LEARN）本身不校验兵种，因此这里把
该判断改成无条件走「不限制」分支（ifeq -> goto，同为 5 字节），
点击技能即可进入学习确认，最终由服务端写技能。

只改 5 字节中的 opcode（07 -> 06），偏移不变。输出 stardust_ai10.apk。
"""
import os
import subprocess
import sys
import zipfile

sys.stdout.reconfigure(encoding="utf-8")

SRC = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai9.apk"
DST = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai10.apk"
KEYSTORE = r"E:\f2\fanby\_peek\debug.keystore"

JSC = ("assets/resourceclient_encrypt/2730b4ca0331/"
       "9103344B7O39K65647558D9b10153995Y11c0A623952.jsc")

O_CHK = 0x1519          # ifeq +49 -> 154a（兵种不符 -> 限制）
OLD = bytes([0x07, 0x00, 0x00, 0x00, 0x31])
NEW = bytes([0x06, 0x00, 0x00, 0x00, 0x31])   # goto +49：无条件「不限制」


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
    assert bytes(plain[O_CHK:O_CHK + 5]) == OLD, \
        "校验字节不符: %s" % bytes(plain[O_CHK:O_CHK + 5]).hex()

    new = bytearray(plain)
    new[O_CHK:O_CHK + 5] = NEW

    blob = b"\xef\xfe\x80" + rc4(key, bytes(new[:128])) + bytes(new[128:])
    print("jsc: skillLimitLearn ifeq->goto @0x%05x, len %d -> %d"
          % (O_CHK, len(plain), len(new)))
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
