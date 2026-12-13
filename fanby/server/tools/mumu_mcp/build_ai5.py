# -*- coding: utf-8 -*-
"""在 stardust_ai3.apk 基础上彻底修复「AI 托管」勾选态：

问题：ai4 只在 initInterface 里 m_cRecord.setSelected(!m_bRecord)，
但 onClick 切换后既不回写 localStorage，isRecordOpen 在键缺失时又返回
null/""，!null == true —— 所以重开面板永远显示勾选。

改法（仅 SetView.jsc）：
  1. onClick：切换 -> Network.send(1001,[新状态]) -> setRecordClosedState(新状态)
     让 localStorage["m_cRecordOpend"] 保存复选框真实状态（跨进程有效）。
  2. initInterface：m_cRecord.setSelected(!!m_bRecord)
     键缺失/为 false 时为未勾选，为 true 时为已勾选。

约定：localStorage["m_cRecordOpend"] == 复选框选中态（true=AI 托管开）。

输出 stardust_ai5.apk（丢 META-INF，debug.keystore 重签）。
"""
import os
import struct
import subprocess
import sys
import zipfile

sys.stdout.reconfigure(encoding="utf-8")

SRC = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai3.apk"
DST = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai5.apk"
KEYSTORE = r"E:\f2\fanby\_peek\debug.keystore"

JSC = ("assets/resourceclient_encrypt/1a9c6310bd98/"
       "n517q2cS55893v5t05612706T50722n4Sb223K630955.jsc")

# ---- onClick 函数（plain 偏移，来自 build_ai.py）----
O_NATOMS_POS = 7681
O_BC = 7758
O_BC_LEN = 90

# ---- initInterface 函数（plain 偏移，来自 build_ai4.py）----
I_LEN_POS = 0x641
I_NATOMS_POS = 0x64d
I_BC = 0x697
I_ATOM_END = 0xa86
I_INSERT_AT = 0x7e2

SIG = b"\x02\x00\x00\x00\xff\xff\xff\xff\x01\x00\x00\x00"

# onClick 新字节码（86B，落到 90B 槽位，尾部补 0）
#   this.m_cRecord.isSelected = !this.m_cRecord.isSelected
#   Network.send(1001, [this.m_cRecord.isSelected])
#   this.setRecordClosedState(this.m_cRecord.isSelected)
ON_BC = bytes([
    # --- 切换选中态 ---
    0x41,                          # this
    0x35, 0x00, 0x00, 0x00, 0x00,  # getprop m_cRecord
    0x0c,                          # dup
    0x35, 0x00, 0x00, 0x00, 0x01,  # getprop isSelected
    0x20,                          # not
    0x36, 0x00, 0x00, 0x00, 0x01,  # setprop isSelected
    0x51, 0x51,                    # pop; pop
    # --- Network.send(1001, [新状态]) ---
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
    # --- this.setRecordClosedState(新状态) ---
    0x41,                          # this
    0x0c,                          # dup
    0xb8, 0x00, 0x00, 0x00, 0x02,  # callprop setRecordClosedState
    0x0a,                          # swap
    0x41,                          # this
    0x35, 0x00, 0x00, 0x00, 0x00,  # getprop m_cRecord
    0x35, 0x00, 0x00, 0x00, 0x01,  # getprop isSelected
    0x3a, 0x00, 0x01,              # call 1
    0x51,                          # pop
    0x99,                          # retrval
])
assert len(ON_BC) == 86, len(ON_BC)

# initInterface 插入块（25B）：this.m_cRecord.setSelected(!!this.m_bRecord)
I_BLK = bytes([
    0x41,                          # this
    0x35, 0x00, 0x00, 0x00, 0x10,  # getprop m_cRecord(16)
    0x0c,                          # dup
    0xb8, 0x00, 0x00, 0x00, 0x12,  # callprop setSelected(18)
    0x0a,                          # swap
    0x41,                          # this
    0x35, 0x00, 0x00, 0x00, 0x1f,  # getprop m_bRecord(31)
    0x20, 0x20,                    # not; not
    0x3a, 0x00, 0x01,              # call 1
    0x51,                          # pop
])
assert len(I_BLK) == 25, len(I_BLK)

ATOM_ENTRY = struct.pack("<I", (9 << 1) | 1) + b"m_bRecord"
assert len(ATOM_ENTRY) == 13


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

    # --- 锚点自检（原始布局）---
    assert struct.unpack_from("<I", plain, O_NATOMS_POS)[0] == 10
    assert struct.unpack_from("<I", plain, I_LEN_POS)[0] == 483
    assert struct.unpack_from("<I", plain, I_NATOMS_POS)[0] == 31
    assert plain[I_INSERT_AT:I_INSERT_AT + 5] == b"\x3b\x00\x00\x00\x15"  # name UIMgr
    assert plain[I_INSERT_AT - 1] == 0x51
    assert plain[I_ATOM_END:I_ATOM_END + 12] == SIG
    assert plain[I_BC:I_BC + 1] == b"\x3b"  # 首条 name "ccs"

    # --- 1) onClick 原地替换（等长，不影响其它偏移）---
    plain[O_BC:O_BC + O_BC_LEN] = ON_BC + b"\x00" * (O_BC_LEN - len(ON_BC))

    # --- 2) initInterface 插入 + 追加 atom ---
    new = bytearray(plain)
    new[I_INSERT_AT:I_INSERT_AT] = I_BLK
    new[I_ATOM_END + len(I_BLK):I_ATOM_END + len(I_BLK)] = ATOM_ENTRY
    struct.pack_into("<I", new, I_LEN_POS, 483 + len(I_BLK))
    struct.pack_into("<I", new, I_NATOMS_POS, 31 + 1)

    # --- 自检：initInterface 新 atom 表 ---
    p = 0x8e7 + len(I_BLK)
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
    print("jsc: onClick 86B(槽90), initInterface +%dB, natoms 31->32, len %d -> %d"
          % (len(I_BLK), len(plain), len(new)))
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
