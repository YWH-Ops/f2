import sys

d = open(sys.argv[1], "rb").read()
for enc in ("utf-16-le", "utf-8", "gbk", "utf-16-be"):
    needle = sys.argv[2].encode(enc)
    print(enc, "len", len(needle), "find:", d.find(needle))
