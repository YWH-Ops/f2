import sys
import zipfile

zf = zipfile.ZipFile(sys.argv[1])
lo = int(sys.argv[2]) if len(sys.argv) > 2 else 0
hi = int(sys.argv[3]) if len(sys.argv) > 3 else 2000000
rows = []
for i in zf.infolist():
    if lo <= i.file_size <= hi:
        rows.append((i.file_size, i.filename))
rows.sort()
for s, n in rows[:60]:
    print(s, n[-90:])
print("total in range:", len(rows))
