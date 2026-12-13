# -*- coding: utf-8 -*-
"""在 stardust_ai6.apk 基础上修正 onClick 的持久化：

ai6 调用 this.setRecordClosedState(x)，而该函数内部是
    localStorage.setItem(getSettingKeyRecord(), arg0, true)   // 3 个参数
jsb 的 JSB_localStorageSetItem 只接受 2 个参数（key, value），多传的第三个
导致 "Invalid number of arguments" 抛异常 —— 异常中断了后面的 Network.send，
所以界面勾上了但服务端收不到 cmd=1001（logcat 已确认）。

这里改为在 onClick 内直接写 2 参数的 localStorage，并自己维护 m_bRecord：

    this.m_bRecord = !this.m_bRecord
    cc.sys.localStorage.setItem("m_cRecordOpend", this.m_bRecord)
    Network.send(1001, [this.m_bRecord])

输出 stardust_ai7.apk。
"""
import os
import struct
import subprocess
import sys
import zipfile

sys.stdout.reconfigure(encoding="utf-8")

SRC = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai6.apk"
DST = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai7.apk"
KEYSTORE = r"E:\f2\fanby\_peek\debug.keystore"

JSC = ("assets/resourceclient_encrypt/1a9c6310bd98/"
       "n517q2cS55893v5t05612706T50722n4Sb223K630955.jsc")

# ---- onClick 函数在 ai6 plain 中的偏移 ----
O_NATOMS_POS = 0x1e27   # = 11
O_BC = 0x1e74           # 90B 槽位
O_BC_LEN = 90
O_ATOM_END = 0x1f91     # atom 表末尾（11 个 atom 之后）
O_ATOM_BEG = 0x1ef3

# 新 atom（追加在 m_bRecord(10) 之后）
NEW_ATOMS = ["cc", "sys", "localStorage", "setItem", "m_cRecordOpend"]
NATOMS_NEW = 11 + len(NEW_ATOMS)          # 16
A_CC, A_SYS, A_LS, A_SETITEM, A_KEY = 11, 12, 13, 14, 15
A_MBREC = 10
A_NET, A_SEND = 8, 9

# onClick 字节码（89B）：
ON_BC = bytes([
    # --- this.m_bRecord = !this.m_bRecord ---
    0x41,                          # this
    0x41,                          # this
    0x35, 0x00, 0x00, 0x00, A_MBREC,   # getprop m_bRecord
    0x20,                          # not
    0x36, 0x00, 0x00, 0x00, A_MBREC,   # setprop m_bRecord
    0x51,                          # pop
    # --- cc.sys.localStorage.setItem("m_cRecordOpend", this.m_bRecord) ---
    0x3b, 0x00, 0x00, 0x00, A_CC,      # name "cc"
    0x35, 0x00, 0x00, 0x00, A_SYS,     # getprop "sys"
    0x35, 0x00, 0x00, 0x00, A_LS,      # getprop "localStorage"
    0x0c,                              # dup
    0xb8, 0x00, 0x00, 0x00, A_SETITEM, # callprop "setItem"
    0x0a,                              # swap
    0x3d, 0x00, 0x00, 0x00, A_KEY,     # string "m_cRecordOpend"
    0x41,                              # this
    0x35, 0x00, 0x00, 0x00, A_MBREC,   # getprop m_bRecord
    0x3a, 0x00, 0x02,                  # call 2
    0x51,                              # pop
    # --- Network.send(1001, [this.m_bRecord]) ---
    0x3b, 0x00, 0x00, 0x00, A_NET,     # name "Network"
    0x0c,                              # dup
    0xb8, 0x00, 0x00, 0x00, A_SEND,    # callprop "send"
    0x0a,                              # swap
    0x58, 0x03, 0xe9,                  # uint16 1001
    0x41,                              # this
    0x35, 0x00, 0x00, 0x00, A_MBREC,   # getprop m_bRecord
    0x0c,                              # dup
    0x5a, 0x00, 0x00, 0x01,            # newarray 1
    0x0a,                              # swap
    0x60, 0x00, 0x00, 0x00,            # initelem_array 0
    0x0a,                              # swap
    0x51,                              # pop
    0x3a, 0x00, 0x02,                  # call 2
    0x51,                              # pop
    0x99,                              # retrval
])
assert len(ON_BC) == 89, len(ON_BC)


def atom_entry(s):
    b = s.encode("latin1")
    return struct.pack("<I", (len(b) << 1) | 1) + b


ATOM_BLOB = b"".join(atom_entry(s) for s in NEW_ATOMS)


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

    assert struct.unpack_from("<I", plain, O_NATOMS_POS)[0] == 11
    assert plain[O_BC] == 0x41

    new = bytearray(plain)
    new[O_BC:O_BC + O_BC_LEN] = ON_BC + b"\x00" * (O_BC_LEN - len(ON_BC))
    new[O_ATOM_END:O_ATOM_END] = ATOM_BLOB
    struct.pack_into("<I", new, O_NATOMS_POS, NATOMS_NEW)

    # 自检：解析新 atom 表
    p = O_ATOM_BEG
    ats = []
    for _ in range(NATOMS_NEW):
        val = struct.unpack_from("<I", new, p)[0]
        p += 4
        n = val >> 1
        if val & 1:
            ats.append(new[p:p + n].decode("latin1")); p += n
        else:
            ats.append(new[p:p + n * 2].decode("utf-16-le")); p += n * 2
    assert ats[0] == "m_cRecord" and ats[2] == "setRecordClosedState" \
        and ats[8] == "Network" and ats[9] == "send" and ats[10] == "m_bRecord", ats
    assert ats[11:] == NEW_ATOMS, ats

    blob = b"\xef\xfe\x80" + rc4(key, bytes(new[:128])) + bytes(new[128:])
    print("jsc: onClick 89B(槽90) +%d atoms, natoms 11->%d, len %d -> %d"
          % (len(NEW_ATOMS), NATOMS_NEW, len(plain), len(new)))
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
