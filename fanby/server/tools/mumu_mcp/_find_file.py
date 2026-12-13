import os
import sys

needle = sys.argv[1].encode()
root = r"E:\f2\fanby\_peek\decrypted"
for dirpath, _, files in os.walk(root):
    for f in files:
        if not f.endswith(".dis"):
            continue
        p = os.path.join(dirpath, f)
        d = open(p, "rb").read()
        if needle in d:
            print(p)
            print(d[:120])
            break
