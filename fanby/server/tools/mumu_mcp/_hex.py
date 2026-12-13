import sys

path = sys.argv[1]
a = int(sys.argv[2], 0)
b = int(sys.argv[3], 0)
d = open(path, "rb").read()
for off in range(a, b, 16):
    chunk = d[off : off + 16]
    hexs = " ".join("%02x" % c for c in chunk)
    asc = "".join(chr(c) if 32 <= c < 127 else "." for c in chunk)
    print("%06x  %-48s  %s" % (off, hexs, asc))
