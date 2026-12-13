import re
import sys
import zipfile

obj = zipfile.ZipFile(sys.argv[1])
for info in obj.infolist():
    if not info.filename.endswith(".jsc"):
        continue
    d = obj.read(info.filename)
    if not re.search(rb"\x07\x00\x00\x00NEW", d):
        continue
    cs = len(re.findall(rb"\x07\x00\x00\x00NEW", d))
    ch = len(re.findall(rb"\x07\x00\x00\x00HOT", d))
    cn = len(re.findall(rb"\x07\x00\x00\x00(\xe6\x96\xb0|\xe7\x83\xad)", d))
    print(info.filename[-34:], "NEW:", cs, "HOT:", ch)
