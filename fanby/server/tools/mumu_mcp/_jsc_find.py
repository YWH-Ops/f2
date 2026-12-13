import sys
import zipfile

needle = sys.argv[2].encode("utf-8")
obj = zipfile.ZipFile(sys.argv[1])
for info in obj.infolist():
    if not (info.filename.endswith(".jsc") or info.filename.endswith(".json")):
        continue
    d = obj.read(info.filename)
    c = d.count(needle)
    if c:
        print(info.filename[-26:], info.len if hasattr(info, 'len') else len(d), c)
