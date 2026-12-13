"""Scan .jsc for all 3-byte atom entries (v=7) and print atoms that are ASCII-English."""
import re
import sys
import zipfile

rx = re.compile(rb"\x07\x00\x00\x00([ -~]{3})")
seen = {}
obj = zipfile.ZipFile(sys.argv[1])
for info in obj.infolist():
    if not info.filename.endswith(".jsc"):
        continue
    d = obj.read(info.filename)
    names = set()
    for m in rx.finditer(d):
        a = m.group(1).decode("ascii")
        if re.match(r"^[A-Za-z][A-Za-z0-9 _\-'!:%]*$", a):
            names.add(a)
    print(info.filename[-30:], len(names))
    for a in sorted(names):
        print("   ", repr(a))
