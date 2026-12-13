import sys
import zipfile

obj = zipfile.ZipFile(sys.argv[1])
names = [
    "15805362743874tj6o5ah665775H65",
    "61C486C697X92A4034603936s45783",
    "5u8dp7ac4i768k6732im79079319r7",
    "H20305XKq4EA484718Z31443k33341",
]
for info in obj.infolist():
    if not info.filename.endswith(".jsc"):
        continue
    base = info.filename.split("/")[-1][:64]
    if not any(n in info.filename for n in names):
        continue
    d = obj.read(info.filename)
    cjk = 0
    for i in range(len(d) - 2):
        if 0xE4 <= d[i] <= 0xE9 and 0x80 <= d[i + 1] <= 0xBF and 0x80 <= d[i + 2] <= 0xBF:
            cjk += 1
    print(base[-20:], "len", len(d), "cjk_seq", cjk, "NEW", d.count(b"\x07\x00\x00\x00NEW"))
