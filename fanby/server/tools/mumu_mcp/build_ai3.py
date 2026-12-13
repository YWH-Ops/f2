# -*- coding: utf-8 -*-
"""在 stardust_ai.apk 基础上修复 SetView 的 record 行不可见问题：
  - checkbox_record / Text_transcribe 带 "VisibleForFrame": false（帧隐藏），改为 true
  - 同时把该行从 y=41 移到 y=205（音乐上方），避免与 Panel_bottom 按钮区重叠
文本「AI 托管」与 jsc onClick(1001) patch 保持不变。输出 stardust_ai3.apk。
"""
import json
import os
import subprocess
import sys
import zipfile
import zlib

sys.stdout.reconfigure(encoding="utf-8")

SRC = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai.apk"
DST = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai3.apk"
KEYSTORE = r"E:\f2\fanby\_peek\debug.keystore"

CSB = ("assets/resourceclient_encrypt/986b02d835ef/"
       "78L52831817713119604719C386251604j9300947426.json")
JSC = ("assets/resourceclient_encrypt/1a9c6310bd98/"
       "n517q2cS55893v5t05612706T50722n4Sb223K630955.jsc")

NEW_Y = 205.0

# SetView.initCheckBox 首句 "null; setaliasedvar 0 2" 使别名变量恒为假，
# 从而走 m_cRecord.setEnabled(false) 分支（record 永远禁用、点击无反应）。
# 把 null(0x40) 改成 true(0x43)，走 setEnabled(true)+绑定 onClick 分支。
INITCB_PAT = bytes([0x40, 0x89, 0x00, 0x00, 0x00, 0x02, 0x51])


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


def fix(n):
    nm = n.get("Name") or ""
    if nm in ("checkbox_record", "Text_transcribe"):
        old_vis = n.get("VisibleForFrame")
        n["VisibleForFrame"] = True
        pos = n.get("Position") or {}
        old_y = pos.get("Y")
        pos["Y"] = NEW_Y
        print(f"  {nm}: VisibleForFrame {old_vis} -> True, Y {old_y} -> {NEW_Y}")
    for c in (n.get("Children") or []):
        fix(c)


def main():
    zf = zipfile.ZipFile(SRC)
    key = CSB.split("/")[-1][0:20:2].encode()
    data = zf.read(CSB)
    header = data[:3]
    plain = zlib.decompress(rc4(key, data[3:])).decode("utf-8")
    obj = json.loads(plain)
    od = obj["Content"]["Content"]["ObjectData"]
    fix(od)
    new_plain = json.dumps(obj, ensure_ascii=False, separators=(",", ":"))
    assert "AI 托管" in new_plain
    blob = header + rc4(key, zlib.compress(new_plain.encode("utf-8")))

    # jsc: initCheckBox 的 null -> true，启用 record 复选框
    jkey = JSC.split("/")[-1][0:20:2].encode()
    jdata = zf.read(JSC)
    jplain = bytearray(rc4(jkey, jdata[3:3 + 128]) + jdata[3 + 128:])
    hits = []
    i = 0
    while True:
        k = bytes(jplain).find(INITCB_PAT, i)
        if k < 0:
            break
        hits.append(k)
        i = k + 1
    assert len(hits) == 1, f"initCheckBox pattern hits={len(hits)}"
    off = hits[0]
    assert jplain[off] == 0x40
    jplain[off] = 0x43
    jblob = b"\xef\xfe\x80" + rc4(jkey, bytes(jplain[:128])) + bytes(jplain[128:])
    print(f"  jsc initCheckBox @ {off:#x}: null -> true")

    if os.path.exists(DST):
        os.remove(DST)
    zo = zipfile.ZipFile(DST, "w")
    for info in zf.infolist():
        if info.filename == CSB:
            zo.writestr(info, blob, compress_type=info.compress_type)
            continue
        if info.filename == JSC:
            zo.writestr(info, jblob, compress_type=info.compress_type)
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


if __name__ == "__main__":
    main()
