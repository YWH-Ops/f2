"""Try decrypting the APK's .json / .jsc entries with variants."""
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


def try_one(path_in_apk, name, data):
    key = name[0:20:2].encode()
    variants = {}
    # per dec_live_all
    if len(data) >= 3 and data[2] in (0xFF, 0x80):
        if data[2] == 0xFF:
            variants["v2_ff"] = zlib.decompress(rc4(key, data[3:]))
        else:
            variants["v2_80"] = rc4(key, data[3:131]) + data[131:]
    # try 4-byte magic
    variants["v4_from4_zlib"] = zlib.decompress(rc4(key, data[4:]))
    variants["v4_from3_nokey"] = zlib.decompress(rc4(key, data[3:]))
    for tag, out in variants.items():
        ok = out[:1] in (b"{", b"\xef")
        if out[:1] == b"{" and out[1:2] in (b"\r", b"\n", b" ", b'"'):
            print(f"  {tag}: PLAIN JSON {len(out)} bytes")
            return out
        print(f"  {tag}: {len(out)} bytes head={out[:6]}")
    return None


zf = zipfile.ZipFile(r"E:\f2\fanby\_peek\installed_now.apk")
for i in zf.infolist():
    if i.filename.endswith(".json") and "0015p566" in i.filename:
        data = zf.read(i)
        print(i.filename, len(data), data[:8].hex())
        out = try_one(i.filename, os.path.basename(i.filename), data)
        if out:
            open(r"E:\f2\fanby\server\tools\mumu_mcp\_test_dec.json", "wb").write(out)
        break
