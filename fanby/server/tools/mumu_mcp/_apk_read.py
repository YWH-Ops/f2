import os
import sys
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


zf = zipfile.ZipFile(sys.argv[1])
name = sys.argv[2]
base = os.path.basename(name)
data = zf.read(name)
if data[0] == 0xEF and data[1] == 0xFE:
    typ = data[2]
    key = base[0:20:2].encode()
    if typ == 0xFF:
        out = zlib.decompress(rc4(key, data[3:]))
    elif typ == 0x80:
        out = rc4(key, data[3:3 + 128]) + data[3 + 128:]
    else:
        raise SystemExit("unknown type")
else:
    out = data
open(sys.argv[3], "wb").write(out)
print("written", sys.argv[3], len(out), out[:80])
