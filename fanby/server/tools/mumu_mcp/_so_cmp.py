"""Compare installed .so vs original at patch offsets."""
import zipfile

orig = open(r"E:\f2\fanby\_peek\lib\armeabi-v7a\libcocos2djs.so", "rb").read()
zf = zipfile.ZipFile(r"E:\f2\fanby\_peek\installed_now.apk")
inst = zf.read("lib/armeabi-v7a/libcocos2djs.so")

ENTRY = 0x8f66cc
CAVE = 0x13ec438
for name, off in (("entry", ENTRY), ("entry+4", ENTRY + 4), ("cave", CAVE)):
    a = orig[off:off + 32]
    b = inst[off:off + 32]
    same = a == b
    print(name, hex(off), same, a.hex()[:40], b.hex()[:40])

print("sizes", len(orig), len(inst))
# find b_w to CAVE in installed .so
import struct


def b_w_target(addr, bytes4):
    hw1, hw2 = struct.unpack("<HH", bytes4[:4])
    if (hw1 & 0xF000) != 0xF000 or (hw2 & 0xF000) != 0x9000:
        return None
    off = ((hw1 & 0x7FF) << 12) | ((hw2 & 0x7FF) << 1)
    # sign extend 22-bit
    if off & (1 << 21):
        off -= 1 << 22
    # i1/i2/j1/j2 handling (thumb bl)
    s = (hw1 >> 10) & 1
    i1 = (hw1 >> 13) & 1 if False else 0
    # proper decode:
    imm10 = (hw1 >> 0) & 0x3ff
    i1 = (hw1 >> 12) & 1
    i2 = (hw1 >> 11) & 1
    j1 = (hw2 >> 13) & 1
    j2 = (hw2 >> 11) & 1
    imm11 = hw2 & 0x7ff
    off = (imm10 << 12) | (imm11 << 1)
    if s:
        off |= 1 << 24
        off -= 1 << 25
    return addr + 4 + off


print("target in orig:", hex(b_w_target(ENTRY, orig[ENTRY:ENTRY + 4])))
print("target in inst:", hex(b_w_target(ENTRY, inst[ENTRY:ENTRY + 4])))
