import sys

d = open(sys.argv[1], "rb").read()
for s in ("NEW", "建造", "兵力", "服务器"):
    a = s.encode("utf-8")
    b = s.encode("utf-16-le")
    print(s, "utf8@", d.find(a), "utf16le@", d.find(b), "len", len(d))
