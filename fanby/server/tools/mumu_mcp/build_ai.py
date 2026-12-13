# -*- coding: utf-8 -*-
"""Build stardust_ai.apk = stardust_cn4.apk + 设置面板「AI 托管」开关。

两处改动：
  1. SetView.jsc —— 把没开放的「录制」复选框 onClick 改成：
     切换 checkbox 选中态 -> Network.send(1001, [选中?1:0])
     协议：pkt.id=505(CGJsonCmd)，body=u32(1001)+u32(len)+JSON.stringify([n])。
     做法：扩展 atom 表（+Network/+send），原地替换 onClick 字节码（90 字节，
     剩余 nop 填充）。
  2. SetView.json(CSB) —— 文本节点 Text_transcribe: "记录" -> "AI 托管"。

打包：保留原 entries，丢 META-INF，用 debug.keystore 重签。
"""
import os
import struct
import subprocess
import sys
import zipfile
import zlib

sys.stdout.reconfigure(encoding="utf-8")

SRC = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_cn4.apk"
DST = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai.apk"
KEYSTORE = r"E:\f2\fanby\_peek\debug.keystore"

JSC = ("assets/resourceclient_encrypt/1a9c6310bd98/"
       "n517q2cS55893v5t05612706T50722n4Sb223K630955.jsc")
CSB = ("assets/resourceclient_encrypt/986b02d835ef/"
       "78L52831817713119604719C386251604j9300947426.json")

# 以下为「去 EF FE 80 头后」的偏移（= dumpmain 打印值 - 3）
NATOMS_POS = 7681
BC_OFF = 7758
BC_LEN = 90
ATOM_OFF = 7885
ATOM_END = 8011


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


def atom_entry(s):
    b = s.encode("ascii")
    return struct.pack("<I", (len(b) << 1) | 1) + b


def build_jsc(data):
    key = JSC.split("/")[-1][0:20:2].encode()
    assert data[:3] == b"\xef\xfe\x80", data[:3].hex()
    plain = bytearray(rc4(key, data[3:3 + 128]) + data[3 + 128:])
    assert struct.unpack_from("<I", plain, NATOMS_POS)[0] == 8
    # 新 onClick 字节码
    bc = bytes([
        0x41,                          # this
        0x35, 0x00, 0x00, 0x00, 0x00,  # getprop m_cRecord
        0x0c,                          # dup
        0x35, 0x00, 0x00, 0x00, 0x01,  # getprop isSelected
        0x20,                          # not
        0x36, 0x00, 0x00, 0x00, 0x01,  # setprop isSelected
        0x51, 0x51,                    # pop; pop
        0x3b, 0x00, 0x00, 0x00, 0x08,  # name "Network"
        0x0c,                          # dup
        0xb8, 0x00, 0x00, 0x00, 0x09,  # callprop "send"
        0x0a,                          # swap
        0x58, 0x03, 0xe9,              # uint16 1001
        0x41,                          # this
        0x35, 0x00, 0x00, 0x00, 0x00,  # getprop m_cRecord
        0x35, 0x00, 0x00, 0x00, 0x01,  # getprop isSelected
        0x0c,                          # dup
        0x5a, 0x00, 0x00, 0x01,        # newarray 1
        0x0a,                          # swap
        0x60, 0x00, 0x00, 0x00,        # initelem_array 0
        0x0a,                          # swap
        0x51,                          # pop
        0x3a, 0x00, 0x02,              # call 2
        0x51,                          # pop
        0x99,                          # retrval
    ])
    assert len(bc) <= BC_LEN
    bc = bc + b"\x00" * (BC_LEN - len(bc))
    plain[BC_OFF:BC_OFF + BC_LEN] = bc
    struct.pack_into("<I", plain, NATOMS_POS, 10)
    plain[ATOM_END:ATOM_END] = atom_entry("Network") + atom_entry("send")
    blob = b"\xef\xfe\x80" + rc4(key, bytes(plain[:128])) + bytes(plain[128:])
    print("jsc: natoms 8->10, onClick patched, len", len(blob))
    return blob


def build_csb(data):
    key = CSB.split("/")[-1][0:20:2].encode()
    header = data[:3]
    plain = zlib.decompress(rc4(key, data[3:])).decode("utf-8")
    assert plain.count('"记录"') == 1, plain.count('"记录"')
    new_plain = plain.replace('"记录"', '"AI 托管"')
    rt = zlib.decompress(rc4(key, rc4(key, zlib.compress(new_plain.encode("utf-8")))))
    assert rt.decode("utf-8") == new_plain, "CSB round-trip 失败"
    blob = header + rc4(key, zlib.compress(new_plain.encode("utf-8")))
    print("csb: '记录' -> 'AI 托管', len", len(blob))
    return blob


def main():
    zf = zipfile.ZipFile(SRC)
    jsc_new = build_jsc(zf.read(JSC))
    csb_new = build_csb(zf.read(CSB))
    repl = {JSC: jsc_new, CSB: csb_new}

    if os.path.exists(DST):
        os.remove(DST)
    zo = zipfile.ZipFile(DST, "w")
    for info in zf.infolist():
        if info.filename in repl:
            zo.writestr(info, repl[info.filename], compress_type=info.compress_type)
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
    print("verify:", (res.stdout or res.stderr).strip()[:200])


if __name__ == "__main__":
    main()
