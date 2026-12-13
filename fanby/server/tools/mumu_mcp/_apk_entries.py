import sys
import zipfile

zf = zipfile.ZipFile(sys.argv[1])
pat = sys.argv[2] if len(sys.argv) > 2 else ""
matches =[]
for i in zf.infolist():
    if pat.lower() in i.filename.lower():
        matches.append((i.filename, i.file_size))
for n, s in matches[:40]:
    print(s, n)
print("total", len(matches))
