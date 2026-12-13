"""Scan .jsc for atom-table runs: [u32 LE blen+1][utf16 str] entries."""
import sys

path = sys.argv[1]
d = open(path, "rb").read()
n = len(d)

best = []  # (start, count)
for start in range(0, n - 8):
    i = start
    cnt = 0
    while i + 4 <= n:
        v = int.from_bytes(d[i : i + 4], "little")
        blen = v - 1
        if (v & 1) == 0 or blen <= 0 or blen % 2 != 0:
            break
        if i + 4 + blen > n:
            break
        cnt += 1
        i += 4 + blen
    if cnt >= 8:
        best.append((start, cnt, i))

best.sort(key=lambda t: -t[1])
for s, c, e in best[:15]:
    print("start", hex(s), "count", c, "end", hex(e))
