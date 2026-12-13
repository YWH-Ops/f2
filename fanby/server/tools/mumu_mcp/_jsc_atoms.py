"""Parse .jsc atom table region and list atoms with their offsets."""
import struct
import sys

path = sys.argv[1]
d = open(path, "rb").read()
base = 0
if len(sys.argv) > 2:
    base = int(sys.argv[2], 0)

# walk the atom table: [u32 LE length][bytes]
i = base
n = 0
out = []
while i + 4 <= len(d):
    (ln,) = struct.unpack_from("<I", d, i)
    s = i + 4
    if ln == 0:
        i = s
        n += 1
        continue
    if ln > 4096 or s + ln > len(d):
        break
    raw = d[s : s + ln]
    try:
        txt = raw.decode("utf-8")
    except Exception:
        txt = raw.hex()
    out.append((s, ln, txt))
    i = s + ((ln + 3) & ~3)  # try 4-aligned padding
    n += 1
    if len(out) > 200000:
        break

print("parsed", len(out), "atoms, ended at", hex(i), "of", hex(len(d)))
# show a few
for s, ln, txt in out[:6]:
    print(hex(s), ln, repr(txt))
print("...")
for s, ln, txt in out[-6:]:
    print(hex(s), ln, repr(txt))
