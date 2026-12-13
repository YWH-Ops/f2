# -*- coding: utf-8 -*-
"""在 stardust_ai10.apk 基础上真正修复「帮助」按钮。

上一版 (ai11) 只是把 HELP 跳到 SET 设置面板，弹的是「语言/账号/通知」，
不是帮助内容。这一版把 HELP 分支改写成：

    ComWarningConfirm.setBtnLayoutType(
        ComWarningConfirm.WARNING_TYPE_CONFIRM_ONLY)
    ComWarningConfirm.show("帮助", "帮助：...")

即弹出一个带「确定」按钮的真正帮助说明弹窗。

做法：原地改写 MainInterface.jsc
  1) 原子表 0x43f4 起，复用只在旧 HELP/mailto 分支用过的 6 个原子槽：
     34 -> "show"                    (原 "myinfo")
     35 -> UTF16 "帮助"               (原 "view")
     45 -> "WARNING_TYPE_CONFIRM_ONLY" (原诊断文本)
     56 -> "ComWarningConfirm"        (原 getTargetPlatform)
     66 -> "setBtnLayoutType"         (原 getGameVersionString)
     71 -> UTF16 帮助正文 (31 字)      (原 HTML 诊断模板)
     注意：属性名必须精确，不能用空格补齐（否则属性查找失败报
     "ComWarningConfirm['setBtnLayoutType    '] is not a function"）。
     因此这里重建整张原子表并把后续 consts/objects 整段前移；字节码在
     原子表之前，偏移不受影响。
  2) 0x4104 (旧 HELP 分支起点) 起写新字节码，NOP 填充到 0x42c4
     (下一个 PURCHASE 分支起点)，goto 目标仍是函数出口 0x42d8。
     callprop 后必须 swap（函数入栈顶、对象作 this），否则栈错误 OOM。
  3) 0x4104 的旧字节本来就不是别处跳转的目标（case 正好指到这里），
     所以不需要改 case 偏移。

输出 stardust_ai12.apk。
"""
import os
import struct
import subprocess
import sys
import zipfile

sys.stdout.reconfigure(encoding="utf-8")

SRC = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai10.apk"
DST = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai12.apk"
KEYSTORE = r"E:\f2\fanby\_peek\debug.keystore"

JSC = ("assets/resourceclient_encrypt/70c9eccef4c3/"
       "g28635158062711x354130s672N9wa1A9o01Z9484501.jsc")

ATOMS_OFF = 0x43F4
BRANCH_OFF = 0x4104
BRANCH_END = 0x42C4
GOTO_TARGET = 0x42D8

HELP_TITLE = "帮助"
HELP_BODY_RAW = "帮助：\n点主城进内城\n占地练兵、武将上阵\n菜单可开关AI托管。"
assert len(HELP_BODY_RAW) <= 31, len(HELP_BODY_RAW)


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


def atom_offsets(d):
    """返回 [(index, offset, total_size, value)]。"""
    out = []
    p = ATOMS_OFF
    for idx in range(78):
        v = struct.unpack_from("<I", d, p)[0]
        n = v >> 1
        if v & 1:
            text = d[p + 4:p + 4 + n].decode("latin1")
            total = 4 + n
        else:
            text = d[p + 4:p + 4 + n * 2].decode("utf-16-le", "replace")
            total = 4 + n * 2
        out.append((idx, p, total, text))
        p += total
    return out


def write_ascii_atom(d, off, total, text):
    """把原子槽写成等长 ASCII 字符串（空格补齐）。"""
    n = total - 4
    assert len(text) <= n, (text, n)
    text = text + " " * (n - len(text))
    struct.pack_into("<I", d, off, (len(text) * 2 + 1))
    d[off + 4:off + total] = text.encode("latin1")


def write_utf16_atom(d, off, total, text):
    """把原子槽写成等长 UTF-16LE 字符串（空格补齐）。"""
    n = (total - 4) // 2
    assert total % 2 == 0 and len(text) <= n, (text, total)
    text = text + " " * (n - len(text))
    struct.pack_into("<I", d, off, len(text) * 2)
    d[off + 4:off + total] = text.encode("utf-16-le")


def encode_ascii_atom(text):
    return struct.pack("<I", len(text) * 2 + 1) + text.encode("latin1")


def encode_utf16_atom(text):
    return struct.pack("<I", len(text) * 2) + text.encode("utf-16-le")


def patch_atoms(d):
    """重建原子表：属性名必须精确，不能靠空格补齐（否则属性查找失败）。

    原子表是连续摆放的，缩短若干条目后把后续 consts/objects 整段前移即可；
    字节码在原子表之前，偏移不受影响。
    """
    slots = {idx: (off, total, text) for idx, off, total, text in atom_offsets(d)}
    assert slots[34][2] == "myinfo", slots[34]
    assert slots[35][2] == "view", slots[35]
    assert slots[45][2].startswith(" ---"), slots[45]
    assert slots[56][2] == "getTargetPlatform", slots[56]
    assert slots[66][2] == "getGameVersionString", slots[66]
    assert slots[71][2].startswith("<div style="), slots[71]

    # 解析原原子表（含最后的 U+FFFF 结束符，共 79 项），保留每项的原始字节
    raw_atoms = []
    pos = ATOMS_OFF
    for _ in range(79):
        v = struct.unpack_from("<I", d, pos)[0]
        n = v >> 1
        size = 4 + n if v & 1 else 4 + n * 2
        raw_atoms.append(bytes(d[pos:pos + size]))
        pos += size
    old_end = pos

    repl = {
        34: encode_ascii_atom("show"),
        35: encode_utf16_atom(HELP_TITLE),
        45: encode_ascii_atom("WARNING_TYPE_CONFIRM_ONLY"),
        56: encode_ascii_atom("ComWarningConfirm"),
        66: encode_ascii_atom("setBtnLayoutType"),
        71: encode_utf16_atom(HELP_BODY_RAW),
    }
    out = bytearray()
    for idx, raw in enumerate(raw_atoms):
        out += repl.get(idx, raw)
    delta = len(out) - (old_end - ATOMS_OFF)
    d[ATOMS_OFF:] = bytes(out) + d[old_end:]
    print("atoms rebuilt, delta=%d, old_end=%x" % (delta, old_end))


def name(idx):
    return bytes([59]) + struct.pack(">I", idx)


def getprop(idx):
    return bytes([53]) + struct.pack(">I", idx)


def callprop(idx):
    return bytes([184]) + struct.pack(">I", idx)


def string(idx):
    return bytes([61]) + struct.pack(">I", idx)


def call(n):
    return bytes([58]) + struct.pack(">H", n)


def goto(frm, to):
    return bytes([6]) + struct.pack(">i", to - frm)


def patch_bytecode(d):
    code = bytearray()
    # ComWarningConfirm.setBtnLayoutType(ComWarningConfirm.WARNING_TYPE_CONFIRM_ONLY)
    # callprop 后必须 swap，把函数放到栈顶、对象作为 this，才能正确 call 1
    code += name(56) + bytes([12]) + callprop(66) + bytes([10])
    code += name(56) + getprop(45)
    code += call(1) + bytes([81])
    # ComWarningConfirm.show("帮助", "帮助：...")
    code += name(56) + bytes([12]) + callprop(34) + bytes([10])
    code += string(35) + string(71)
    code += call(2) + bytes([81])
    # 跳到函数出口（与旧分支一致）
    code += goto(BRANCH_OFF + len(code), GOTO_TARGET)
    assert len(code) < BRANCH_END - BRANCH_OFF
    d[BRANCH_OFF:BRANCH_END] = bytes(code) + b"\x00" * (BRANCH_END - BRANCH_OFF - len(code))
    print("help branch: %d bytes at 0x%x -> goto 0x%x" % (len(code), BRANCH_OFF, GOTO_TARGET))


def build_jsc(raw):
    key = JSC.split("/")[-1][0:20:2].encode()
    assert raw[:3] == b"\xef\xfe\x80", raw[:3].hex()
    plain = bytearray(rc4(key, raw[3:3 + 128]) + raw[3 + 128:])
    assert bytes(plain[0x4032:0x4037]) == bytes(
        [0x79, 0x00, 0x00, 0x00, 0xD2]), "不是 ai10 原始 HELP case"
    assert bytes(plain[BRANCH_OFF:BRANCH_OFF + 5]) == bytes(
        [0x3D, 0x00, 0x00, 0x00, 0x21]), "不是 ai10 原始 HELP 分支"
    patch_atoms(plain)
    patch_bytecode(plain)
    return b"\xef\xfe\x80" + rc4(key, bytes(plain[:128])) + bytes(plain[128:])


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
