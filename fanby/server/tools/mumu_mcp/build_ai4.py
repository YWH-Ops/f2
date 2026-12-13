# -*- coding: utf-8 -*-
"""在 stardust_ai3.apk 基础上修复「重开设置面板时 AI 托管勾选态恒为开」。

根因：SetView.create 先 initState()（从 localStorage 读回 m_bRecord），
再 initInterface()；而 initInterface 只同步了 m_cMusic / m_cSound，
漏了 m_cRecord.setSelected(this.m_bRecord.not)，所以复选框一直停在
CSB 里写死的 CheckedState=true。

改法（仅 SetView.jsc 的 initInterface）：
  在 m_cSound 块之后、UIMgr 块之前插入 24 字节
      this.m_cRecord.setSelected(this.m_bRecord.not)
  并在 initInterface 的 atom 表末尾追加 "m_bRecord"（索引 31），
  更新 bytecode length 483->507、natoms 31->32。
initInterface 内无跳转指令，插入不影响任何跳转偏移。

输出 stardust_ai4.apk（丢 META-INF，debug.keystore 重签）。
"""
import os
import struct
import subprocess
import sys
import zipfile

sys.stdout.reconfigure(encoding="utf-8")

SRC = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai3.apk"
DST = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai4.apk"
KEYSTORE = r"E:\f2\fanby\_peek\debug.keystore"

JSC = ("assets/resourceclient_encrypt/1a9c6310bd98/"
       "n517q2cS55893v5t05612706T50722n4Sb223K630955.jsc")

# plain（去 EF FE 80 头后）偏移
LEN_POS = 0x641      # initInterface bytecode length = 483
NATOMS_POS = 0x64d   # initInterface natoms = 31
BC = 0x697
ATOM_END = 0xa86     # initInterface atom 表末尾（= 下一个 SIG 起点）
INSERT_AT = 0x7e2    # 方法内偏移 0x14B：m_cSound 块之后、UIMgr 块之前

# this; getprop m_cRecord(16); dup; callprop setSelected(18); swap;
# this; getprop m_bRecord(31); not; call 1; pop
BLK = bytes([
    0x41,
    0x35, 0x00, 0x00, 0x00, 0x10,
    0x0c,
    0xb8, 0x00, 0x00, 0x00, 0x12,
    0x0a,
    0x41,
    0x35, 0x00, 0x00, 0x00, 0x1f,
    0x20,
    0x3a, 0x00, 0x01,
    0x51,
])
assert len(BLK) == 24
ATOM_ENTRY = struct.pack("<I", (9 << 1) | 1) + b"m_bRecord"
assert len(ATOM_ENTRY) == 13
SIG = b"\x02\x00\x00\x00\xff\xff\xff\xff\x01\x00\x00\x00"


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

    # --- 锚点自检 ---
    assert struct.unpack_from("<I", plain, LEN_POS)[0] == 483
    assert struct.unpack_from("<I", plain, NATOMS_POS)[0] == 31
    assert plain[INSERT_AT:INSERT_AT + 5] == b"\x3b\x00\x00\x00\x15"  # name "UIMgr"
    assert plain[INSERT_AT - 1] == 0x51                               # 前一条是 pop
    assert plain[ATOM_END:ATOM_END + 12] == SIG
    assert plain[BC:BC + 1] == b"\x3b"                                # 首条 name "ccs"

    new = bytearray(plain)
    new[INSERT_AT:INSERT_AT] = BLK
    new[ATOM_END + 24:ATOM_END + 24] = ATOM_ENTRY
    struct.pack_into("<I", new, LEN_POS, 483 + 24)
    struct.pack_into("<I", new, NATOMS_POS, 31 + 1)

    # --- 自检：新 atom 表可读、末位是 m_bRecord ---
    p = 0x8e7 + 24
    ats = []
    for _ in range(32):
        val = struct.unpack_from("<I", new, p)[0]
        p += 4
        n = val >> 1
        if val & 1:
            ats.append(new[p:p + n].decode("latin1")); p += n
        else:
            ats.append(new[p:p + n * 2].decode("utf-16-le")); p += n * 2
    assert ats[16] == "m_cRecord" and ats[18] == "setSelected" and ats[31] == "m_bRecord", ats

    blob = b"\xef\xfe\x80" + rc4(key, bytes(new[:128])) + bytes(new[128:])
    print("jsc: initInterface +24B, natoms 31->32, len", len(plain), "->", len(new))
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
    print("verify:", (res.stdout or res.stderr).strip()[:200])


if __name__ == "__main__":
    main()
