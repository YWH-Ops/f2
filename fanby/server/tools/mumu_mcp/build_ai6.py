# -*- coding: utf-8 -*-
"""在 stardust_ai5.apk 基础上修正 onClick：

ai5 的 onClick 用 getprop/setprop "isSelected"，但该绑定下 getprop "isSelected"
拿到的是方法对象（恒真），setprop 又不会真正驱动控件，导致「界面勾上了却发出
false」。

改用 SetView 自己的状态字段 m_bRecord（initInterface 已按 !!m_bRecord 同步
控件），onClick 直接翻转它并回写 localStorage，完全不依赖控件内部时序：

    this.setRecordClosedState(!this.m_bRecord)   // 翻转 + 持久化
    Network.send(1001, [this.m_bRecord])         // 上报新状态

约定：localStorage["m_cRecordOpend"] == 复选框选中态 == m_bRecord。

输出 stardust_ai6.apk（丢 META-INF，debug.keystore 重签）。
"""
import os
import struct
import subprocess
import sys
import zipfile

sys.stdout.reconfigure(encoding="utf-8")

SRC = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai5.apk"
DST = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai6.apk"
KEYSTORE = r"E:\f2\fanby\_peek\debug.keystore"

JSC = ("assets/resourceclient_encrypt/1a9c6310bd98/"
       "n517q2cS55893v5t05612706T50722n4Sb223K630955.jsc")

# ---- onClick 函数在 ai5 plain 中的偏移 ----
O_NATOMS_POS = 0x1e27   # = 10
O_BC = 0x1e74           # 90B 槽位
O_BC_LEN = 90
O_ATOM_END = 0x1f84     # atom 表末尾

# onClick 新字节码（57B）：
#   this.setRecordClosedState(!this.m_bRecord)
#   Network.send(1001, [this.m_bRecord])
ON_BC = bytes([
    # --- this.setRecordClosedState(!this.m_bRecord) ---
    0x41,                          # this
    0x0c,                          # dup
    0xb8, 0x00, 0x00, 0x00, 0x02,  # callprop setRecordClosedState
    0x0a,                          # swap
    0x41,                          # this
    0x35, 0x00, 0x00, 0x00, 0x0a,  # getprop m_bRecord(10)
    0x20,                          # not
    0x3a, 0x00, 0x01,              # call 1
    0x51,                          # pop
    # --- Network.send(1001, [this.m_bRecord]) ---
    0x3b, 0x00, 0x00, 0x00, 0x08,  # name "Network"
    0x0c,                          # dup
    0xb8, 0x00, 0x00, 0x00, 0x09,  # callprop "send"
    0x0a,                          # swap
    0x58, 0x03, 0xe9,              # uint16 1001
    0x41,                          # this
    0x35, 0x00, 0x00, 0x00, 0x0a,  # getprop m_bRecord(10)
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
assert len(ON_BC) == 57, len(ON_BC)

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

    assert struct.unpack_from("<I", plain, O_NATOMS_POS)[0] == 10
    assert plain[O_BC:O_BC + 1] == b"\x41"              # 首条 this
    assert plain[O_ATOM_END:O_ATOM_END + 12] != b""     # 占位

    new = bytearray(plain)
    new[O_BC:O_BC + O_BC_LEN] = ON_BC + b"\x00" * (O_BC_LEN - len(ON_BC))
    new[O_ATOM_END:O_ATOM_END] = ATOM_ENTRY
    struct.pack_into("<I", new, O_NATOMS_POS, 11)

    # 自检：新 atom 表可读，末位是 m_bRecord
    p = 0x1ef3
    ats = []
    for _ in range(11):
        val = struct.unpack_from("<I", new, p)[0]
        p += 4
        n = val >> 1
        if val & 1:
            ats.append(new[p:p + n].decode("latin1")); p += n
        else:
            ats.append(new[p:p + n * 2].decode("utf-16-le")); p += n * 2
    assert ats[0] == "m_cRecord" and ats[2] == "setRecordClosedState" \
        and ats[8] == "Network" and ats[9] == "send" and ats[10] == "m_bRecord", ats

    blob = b"\xef\xfe\x80" + rc4(key, bytes(new[:128])) + bytes(new[128:])
    print("jsc: onClick 57B(槽90) + atom m_bRecord, natoms 10->11, len %d -> %d"
          % (len(plain), len(new)))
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
