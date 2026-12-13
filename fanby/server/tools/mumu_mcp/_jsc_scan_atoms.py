"""Scan .jsc atom table for ASCII atoms; list all short ones."""
import re
import sys

path = sys.argv[1]
off = int(sys.argv[2], 16)

d = open(path, "rb").read()
i = off

# find the atom table start: try from the given offset; parse until break
atoms = []


def parse(i):
    out = []
    for k in range(40000):
        if i + 4 > len(d):
            break
        v = int.from_bytes(d[i : i + 4], "little")
        if v == 0 or v > 0xFFFF:
            break
        if (v & 1) == 0:
            break
        ln = v >> 1
        s = d[i + 4 : i + 4 + ln]
        atom = s.decode("latin1")
        out.append((i, v, atom))
        i += 4 + ln
    return out


print("scan from", hex(i))
# the atom table may have zero-length prefixes; try walking
res = parse(i)
print("parsed", len(res))

ascii_re = re.compile(r"^[A-Za-z][A-Za-z0-9 _\-'!:%]*$")
for off2, v, a in res:
    if a and ascii_re.match(a):
        print(hex(off2), v, a)
