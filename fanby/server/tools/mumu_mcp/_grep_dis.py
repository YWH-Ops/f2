import os
import sys

needle = sys.argv[1].encode()
root = r"E:\f2\fanby\_peek\decrypted"
hits = []
for dirpath, _, files in os.walk(root):
    for f in files:
        if not f.endswith(".dis"):
            continue
        p = os.path.join(dirpath, f)
        d = open(p, "rb").read()
        if needle in d:
            idx = d.find(needle)
            hits.append((p, idx, d[max(0, idx - 40):idx + 60]))
print("files with", sys.argv[1], ":", len(hits))
for p, i, ctx in hits[:12]:
    print(p[-60:], hex(i), repr(ctx))
