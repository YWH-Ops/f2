"""Search all CSB jsons in an APK for any text value 'NEW' (exact+loose)."""
import json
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


def walk(node, out):
    if isinstance(node, dict):
        for k, v in node.items():
            if k in ("text", "LabelText") and isinstance(v, str):
                out.append(v)
            walk(v, out)
    elif isinstance(node, list):
        for c in node:
            walk(c, out)


zf = zipfile.ZipFile(sys.argv[1])
n_files = 0
for x in zf.infolist():
    if not x.filename.endswith(".json"):
        continue
    key = x.filename.split("/")[-1][0:20:2].encode()
    data = zf.read(x)
    if data[:2] != b"\xef\xfe":
        continue
    try:
        plain = zlib.decompress(rc4(key, data[3:]))
        doc = json.loads(plain.decode("utf-8"))
    except Exception:
        continue
    texts = []
    walk(doc, texts)
    hits = [t for t in texts if t.strip() == "NEW"]
    if hits:
        n_files += 1
        name = doc.get("Name", "?")
        print(f"{name} ({x.filename[-20:]}): {len(hits)}x NEW")
print("files with NEW:", n_files)
