# -*- coding: utf-8 -*-
"""在 stardust_ai10.apk 基础上修复「帮助」按钮点击无反应。

根因：MainInterface.js 的 onBtnOptClick 里，MAIN_OPT_HELP 分支（loc 0x4104）
拼一段设备/版本诊断文本后调用
    pg.sdkMgr.sharedSkdMgr().openURL("mailto:stardust.svc@gmail.com?subject=feedback&body=...")
即「发邮件给客服」。MuMu 模拟器里没有任何 mailto handler，
Android 的 ACTION_VIEW(mailto:) 无法解析，openURL 静默失败——
表现就是点「帮助」菜单关闭后什么都没有发生。

修法：把 condswitch 里 MAIN_OPT_HELP 这个 case 的跳转目标，
从 mailto 分支 (0x4104, case +210) 改到 SET 分支 (0x40ef, case +199)，
即点「帮助」打开游戏内的 SetView 设置面板，有明确 UI 反应。
只改 1 字节（0xd2 -> 0xc7），偏移不变，其余全部保持原样。

字节码位置（明文 RC4 解密后，MainInterface.jsc）：
    0x4032: 79 00 00 00 d2   case +210 -> 0x4104 (HELP/mailto)
改成（注意 case 偏移相对本 case 指令地址 0x4032）：
    0x4032: 79 00 00 00 bd   case +189 -> 0x4032+189=0x40ef (SetView 分支)

对照：SET 分支的 case 在 0x4028，偏移 199 -> 0x4028+199=0x40ef，同一个目标。

输出 stardust_ai11.apk。
"""
import os
import subprocess
import sys
import zipfile

sys.stdout.reconfigure(encoding="utf-8")

SRC = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai10.apk"
DST = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai11.apk"
KEYSTORE = r"E:\f2\fanby\_peek\debug.keystore"

JSC = ("assets/resourceclient_encrypt/70c9eccef4c3/"
       "g28635158062711x354130s672N9wa1A9o01Z9484501.jsc")

O_CASE = 0x4032
OLD = bytes([0x79, 0x00, 0x00, 0x00, 0xD2])  # case +210 -> HELP/mailto
NEW = bytes([0x79, 0x00, 0x00, 0x00, 0xBD])  # case +189 -> 0x4032+189=0x40ef (SET/SetView)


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
    # 0x80 模式：前 128 字节 RC4，其余明文
    plain = bytearray(rc4(key, data[3:3 + 128]) + data[3 + 128:])
    assert bytes(plain[O_CASE:O_CASE + 5]) == OLD, \
        "校验字节不符: %s" % bytes(plain[O_CASE:O_CASE + 5]).hex()

    new = bytearray(plain)
    new[O_CASE:O_CASE + 5] = NEW

    blob = b"\xef\xfe\x80" + rc4(key, bytes(new[:128])) + bytes(new[128:])
    print("jsc: MAIN_OPT_HELP case 0xd2->0xbd (mailto -> SetView @0x40ef) @0x%05x, len %d"
          % (O_CASE, len(blob)))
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
        print(res.stdout[-2000:])
        print(res.stderr[-2000:])
        sys.exit(1)
    res = subprocess.run(["jarsigner", "-verify", DST], capture_output=True, text=True)
    print("verify:", (res.stdout or res.stderr).strip()[:120])


if __name__ == "__main__":
    main()
