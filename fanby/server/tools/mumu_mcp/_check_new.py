import zlib
import zipfile


def rc4(key, data):
    S = list(range(256))
    j = 0
    for i in range(256):
        j = (j + S[i] + key[i % len(key)]) & 255
        S[i], S[j] = S[j], S[i]
    i = j = 0
    out = bytearray()
    for b in data:
        i = (i + 1) & 255
        j = (j + S[i]) & 255
        S[i], S[j] = S[j], S[i]
        out.append(b ^ S[(S[i] + S[j]) & 255])
    return bytes(out)


zf = zipfile.ZipFile(r"E:\f2\fanby\server\tools\mumu_mcp\stardust_cn.apk")
for x in zf.infolist():
    if "48251842I5B59" in x.filename:
        data = zf.read(x)
        key = x.filename.split("/")[-1][0:20:2].encode()
        plain = zlib.decompress(rc4(key, data[3:]))
        txt = plain.decode("utf-8")
        print("has NEW:", '"text": "NEW"' in txt, "has 新:", "新" in txt)
        i = txt.find("NEW")
        print(txt[max(0, i - 80):i + 40] if i >= 0 else "no NEW at all")
        break
