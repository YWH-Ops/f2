"""Dump headers of APK .json entries."""
import sys
import zipfile

zf = zipfile.ZipFile(r"E:\f2\fanby\xcrszd_v0.2.30_danji100.com.apk")
n = 0
for i in zf.infolist():
    if i.filename.endswith(".json"):
        d = zf.read(i)
        print(i.filename, len(d), d[:24].hex())
        n += 1
        if n >= 8:
            break
