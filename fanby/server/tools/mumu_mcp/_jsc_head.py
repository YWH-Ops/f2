import sys

path = sys.argv[1]
d = open(path, "rb").read()
print("len", len(d), "first bytes", d[:32].hex())
needle = b"NEW"
idx = 0
occ = []
while True:
    i = d.find(needle, idx)
    if i < 0:
        break
    occ.append(i)
    idx = i + 1
print("NEW occurrences:", [hex(i) for i in occ[:20]])
for i in occ[:10]:
    print(hex(i), "ctx:", d[i - 8 : i + 8].hex(), repr(d[i - 8 : i + 8]))
