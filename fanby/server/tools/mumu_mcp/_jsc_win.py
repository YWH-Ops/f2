import re
import sys

path = sys.argv[1]
d = open(path, "rb").read()
a = int(sys.argv[2], 0)
b = int(sys.argv[3], 0)
w = d[a:b]
# print printable runs
for m in re.finditer(rb"[\x20-\x7e]{3,}", w):
    print(hex(a + m.start()), repr(m.group().decode()))
