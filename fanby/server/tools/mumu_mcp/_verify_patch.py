"""Verify patched CSBs in the new APK decrypt + contain Chinese replacements."""
import json
import re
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


def main(apk, probes):
    zf = zipfile.ZipFile(apk)
    for name in probes:
        base = name.split("/")[-1]
        key = base[0:20:2].encode()
        info = None
        for x in zf.infolist():
            if x.filename.endswith("/" + base):
                info = x
                break
        if not info:
            print("MISSING", base)
            continue
        data = zf.read(info)
        plain = zlib.decompress(rc4(key, data[3:]))
        txt = plain.decode("utf-8")
        n_en = len(re.findall(r"[A-Za-z]{2,}", txt))
        n_zh = len(re.findall(r"[一-鿿]", txt))
        print(f"{base[:24]}: en_words={n_en} zh_chars={n_zh} ok")


if __name__ == "__main__":
    main(
        sys.argv[1],
        sys.argv[2:],
    )
