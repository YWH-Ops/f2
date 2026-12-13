"""Brute force the .json decryption parameters."""
import os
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


zf = zipfile.ZipFile(r"E:\f2\fanby\_peek\installed_now.apk")
for i in zf.infolist():
    if i.filename.endswith(".json") and "0015p566" in i.filename:
        info = i
        data = zf.read(i)
        break
name = os.path.basename(info.filename)
print("name", name, "len", len(data), data[:8].hex())
keybase = name[0:20:2]
keys = {
    "even20": keybase.encode(),
    "first10": name[0:10].encode(),
    "first8": name[0:8].encode(),
    "first6": name[0:6].encode(),
    "all": name.encode(),
}
for off in (2, 3, 4, 5, 6):
    for kn, key in keys.items():
        try:
            out = rc4(key, data[off:])
            # try zlib
            try:
                dec = zlib.decompress(out)
                print(f"off={off} key={kn}: zlib OK {len(dec)} head={dec[:30]}")
            except Exception:
                if out[:1] == b"{":
                    print(f"off={off} key={kn}: PLAIN (no zlib) {len(out)}")
                else:
                    pass
        except Exception:
            pass
print("done")
