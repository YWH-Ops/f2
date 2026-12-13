"""Test atom-table format: [u32 total_size][string of total_size-4 bytes]."""
import struct
import sys

path = sys.argv[1]
start = int(sys.argv[2], 0)
d = open(path, "rb").read()
i = start
for k in range(20):
    (ln,) = struct.unpack_from("<I", d, i)
    s = d[i + 4 : i + ln]
    print(hex(i), "len", ln, "s:", repr(s))
    i += ln
    if i >= len(d):
        break
