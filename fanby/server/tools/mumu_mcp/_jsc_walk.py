"""Walk atom entries: [u32 total][string: total-4 bytes], toward file end."""
import sys

d = open(sys.argv[1], "rb").read()
n = len(d)
i = int(sys.argv[2], 0)
cnt = 0
bad = 0
while i + 4 <= n:
    v = int.from_bytes(d[i : i + 4], "little")
    if v < 5 or v > n:
        print("STOP at", hex(i), "v=", v)
        break
    s = d[i + 4 : i + v]
    # detect ascii vs utf16
    ascii_ok = all(0x20 <= c < 0x7F for c in s)
    if ascii_ok:
        txt = s.decode("ascii")
    else:
        try:
            txt = s.decode("utf-16-le")
        except Exception:
            txt = "?? %r" % s[:16]
    if cnt < 40 or i + 4 + v >= n - 8:
        print(hex(i), v, repr(txt[:70]))
    i += v
    cnt += 1
print("walked", cnt, "entries, ended at", hex(i), "file len", hex(n))
