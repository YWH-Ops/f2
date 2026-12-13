"""Dump headers of .json entries in the installed APK."""
import zipfile

zf = zipfile.ZipFile(r"E:\f2\fanby\_peek\installed_now.apk")
n = 0
for i in zf.infolist():
    if i.filename.endswith(".json"):
        d = zf.read(i)
        print(i.filename, len(d), d[:24].hex())
        n += 1
        if n >= 6:
            break
print("total json entries:", sum(1 for x in zf.infolist() if x.filename.endswith(".json")))
