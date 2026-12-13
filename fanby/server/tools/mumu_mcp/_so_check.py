import zipfile

zf = zipfile.ZipFile(r"E:\f2\fanby\_peek\installed_now.apk")
for n in zf.namelist():
    if "libcocos2djs.so" in n:
        d = zf.read(n)
        print(n, len(d), "JSSTAR" if b"JSSTAR" in d else "-")
