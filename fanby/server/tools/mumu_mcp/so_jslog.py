"""Patch reportJSError in the APK's libcocos2djs.so to log JS errors to logcat
(tag JSSTAR), then rebuild the APK from stardust_cn.apk."""
import os
import struct
import sys
import zipfile

sys.path.insert(0, r"E:\f2\fanby\_peek")
from capstone import *

ENTRY = 0x8F66CC  # BuglyJSAgent::reportJSError (thumb)
RESUME = 0x8F66D0  # after original push.w
CAVE = 0x13EC438  # zero padding inside .text
PLT_LOG = 0x3C4178  # PLT slot for __android_log_print

SRC_APK = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_cn.apk"
DST_APK = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_cn2.apk"
LIB = "lib/armeabi-v7a/libcocos2djs.so"


def b_w(addr, target):
    off = target - (addr + 4)
    assert -(1 << 24) <= off < (1 << 24), hex(off)
    s = (off >> 24) & 1
    i1 = (off >> 23) & 1
    i2 = (off >> 22) & 1
    imm10 = (off >> 12) & 0x3FF
    imm11 = (off >> 1) & 0x7FF
    j1 = (~(i1 ^ s)) & 1
    j2 = (~(i2 ^ s)) & 1
    hw1 = 0xF000 | (s << 10) | imm10
    hw2 = 0x9000 | (j1 << 13) | (j2 << 11) | imm11
    return struct.pack("<HH", hw1, hw2)


def main():
    zf = zipfile.ZipFile(SRC_APK)
    data = bytearray(zf.read(LIB))
    assert len(data) > CAVE + 64, len(data)

    # verify original bytes at ENTRY look like the push.w prologue
    assert data[ENTRY:ENTRY + 4] == b"\x2d\xe9\xf3\x41", data[ENTRY:ENTRY + 4].hex()

    tag = b"JSSTAR\0\0"
    fmt_msg = b"%s\0\0"
    code = bytearray()
    A = CAVE
    adr_patches = []

    def emit(h):
        code.extend(struct.pack("<H", h))

    def adr(rd, target_off):
        pos = A + len(code)
        emit(0xA000 | (rd << 8))
        adr_patches.append((pos, rd, target_off))

    emit(0xE92D)
    emit(0x407F)  # push {r0,r1,r2,r3,r4,r5,r6,lr}
    pos_ldr_plt = A + len(code)
    emit(0x4C00)
    pos_ldr_base = A + len(code)
    emit(0x4E00)
    emit(0x1BAD)  # subs r5, r5, r6
    emit(0x1964)  # adds r4, r4, r5
    emit(0x460B)  # mov r3, r1
    emit(0x2006)  # movs r0, #6
    adr(1, 0)  # tag
    adr(2, 1)  # fmt
    emit(0x47A0)  # blx r4  (== log priority 6=INFO, tag, "%s", r1=ctx? actually r1 arg)
    emit(0xE8BD)
    emit(0x407F)  # pop
    emit(0xE92D)
    emit(0x41F3)  # original prologue: push.w {r0,r1,r4,r5,r6,r7,r8,lr}
    bpos = A + len(code)
    code.extend(b_w(bpos, RESUME))

    while len(code) % 4:
        code.append(0)
    off_plt = A + len(code)
    code.extend(struct.pack("<I", PLT_LOG))
    off_base = A + len(code)
    code.extend(struct.pack("<I", (A + 8) & ~3))
    off_tag = A + len(code)
    code.extend(tag)
    while len(code) % 4:
        code.append(0)
    off_fmt_msg = A + len(code)
    code.extend(fmt_msg)
    offs = (off_tag, off_fmt_msg)

    def adr_enc(rd, adr_addr, target):
        pc = (adr_addr + 4) & ~3
        off = target - pc
        assert 0 <= off <= 1020 and off % 4 == 0, (hex(adr_addr), hex(target), off)
        return 0xA000 | (rd << 8) | (off >> 2)

    for pos, rd, ti in adr_patches:
        struct.pack_into("<H", code, pos - A, adr_enc(rd, pos, offs[ti]))

    def ldr_enc(opc, ldr_addr, target):
        pc = (ldr_addr + 4) & ~3
        off = target - pc
        assert off % 4 == 0 and 0 <= off <= 1020, (hex(ldr_addr), hex(target), off)
        return opc | (off // 4)

    for pos, opc, target in ((pos_ldr_plt, 0x4C00, off_plt), (pos_ldr_base, 0x4E00, off_base)):
        struct.pack_into("<H", code, pos - A, ldr_enc(opc, pos, target))

    # sanity: the cave must still be empty
    assert data[CAVE:CAVE + len(code)] == bytes(len(code)), "cave not empty!"

    data[ENTRY:ENTRY + 4] = b_w(ENTRY, CAVE)
    data[CAVE:CAVE + len(code)] = code

    # verify no gap via capstone
    md = Cs(CS_ARCH_ARM, CS_MODE_THUMB)
    prev = None
    for ins in md.disasm(bytes(code), A):
        if prev is not None and ins.address != prev:
            print("!! gap at 0x%x" % prev)
            break
        prev = ins.address + ins.size

    if os.path.exists(DST_APK):
        os.remove(DST_APK)
    zo = zipfile.ZipFile(DST_APK, "w")
    for info in zf.infolist():
        if info.filename == LIB:
            zo.writestr(info, bytes(data), compress_type=info.compress_type)
            continue
        if info.filename.startswith("META-INF/"):
            continue
        zo.writestr(info, zf.read(info.filename), compress_type=info.compress_type)
    zo.close()
    print("wrote", DST_APK, os.path.getsize(DST_APK))


if __name__ == "__main__":
    main()
