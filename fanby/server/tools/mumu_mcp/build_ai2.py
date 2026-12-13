# -*- coding: utf-8 -*-
"""在 stardust_ai.apk 基础上，把 SetView 的 checkbox_record / Text_transcribe
从被 Panel_bottom 遮挡的 y=41 移到 y=205（音乐上方），使其可见可点。

仅调整 APK 内 CSB(JSON) 的两个节点 Position.Y；文本「AI 托管」与 jsc 的
onClick(1001) patch 保持不变。重新签名输出 stardust_ai2.apk。
"""
import json
import os
import subprocess
import sys
import zipfile
import zlib

sys.stdout.reconfigure(encoding="utf-8")

SRC = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai.apk"
DST = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai2.apk"
KEYSTORE = r"E:\f2\fanby\_peek\debug.keystore"

CSB = ("assets/resourceclient_encrypt/986b02d835ef/"
       "78L52831817713119604719C386251604j9300947426.json")

NEW_Y = 205.0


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
        pos = n.get("Position") or {}
        old = pos.get("Y")
        pos["Y"] = NEW_Y
        print(f"  {nm}: Y {old} -> {NEW_Y}")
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

    if os.path.exists(DST):
        os.remove(DST)
    zo = zipfile.ZipFile(DST, "w")
    for info in zf.infolist():
        if info.filename == CSB:
            zo.writestr(info, blob, compress_type=info.compress_type)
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
