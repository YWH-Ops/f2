import os

base = r"E:\f2\fanby\_peek\live_dec\986b02d835ef"
names = sorted(os.listdir(base))[:8]
for n in names:
    p = os.path.join(base, n)
    if os.path.isfile(p):
        d = open(p, "rb").read()
        print(n[:40], len(d), d[:60])
