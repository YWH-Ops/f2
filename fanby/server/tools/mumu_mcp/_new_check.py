"""Find where 'NEW' text lives: check APK CSB jsons for exact 'NEW' text."""
import os
import zipfile
import zlib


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


zf = zipfile.ZipFile(r"E:\f2\fanby\_peek\installed_now.apk")
for i in zf.infolist():
    n = i.filename
    if not n.endswith(".json"):
        continue
    base = os.path.basename(n)
    key = base[0:20:2].encode()
    data = zf.read(i)
    if data[:2] != b"\xef\xfe":
        continue
    try:
        plain = zlib.decompress(rc4(key, data[3:]))
    except Exception:
        continue
    if b'"text": "NEW"' in plain or b'"text":"NEW"' in plain:
        # find the node
        idx = plain.find(b'"NEW"')
        print(n[-30:], plain[max(0, idx - 120):idx + 20])
