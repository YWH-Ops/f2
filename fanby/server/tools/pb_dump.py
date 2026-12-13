import sys, struct


def rv(b, i):
    s = 0
    r = 0
    while True:
        c = b[i]
        i += 1
        r |= (c & 0x7f) << s
        s += 7
        if not c & 0x80:
            return r, i


def dump(b, ind=0, depth=0):
    i = 0
    while i < len(b):
        k, i = rv(b, i)
        f, w = k >> 3, k & 7
        if w == 0:
            v, i = rv(b, i)
            print("  " * ind + f"field {f} varint {v}")
        elif w == 2:
            n, i = rv(b, i)
            sub = b[i:i + n]
            i += n
            try:
                s = sub.decode("utf-8")
                printable = all(32 <= ord(c) < 127 or ord(c) > 127 for c in s)
            except Exception:
                printable = False
            if printable and depth < 6 and len(sub) > 0 and (sub[0] < 0x20 or sub[0] > 0x7e):
                print("  " * ind + f"field {f} msg ({n}) {{")
                dump(sub, ind + 1, depth + 1)
                print("  " * ind + "}")
            elif printable and len(sub) and all(32 <= ord(c) < 127 for c in s):
                print("  " * ind + f"field {f} str {s!r}")
            else:
                print("  " * ind + f"field {f} bytes ({n}) {sub.hex()}")
                if depth < 3 and n > 0 and sub[0] < 0x20:
                    print("  " * ind + "{")
                    dump(sub, ind + 1, depth + 1)
                    print("  " * ind + "}")
        elif w == 5:
            print("  " * ind + f"field {f} fixed32 {struct.unpack_from('<I', b, i)[0]}")
            i += 4
        elif w == 1:
            print("  " * ind + f"field {f} fixed64 {struct.unpack_from('<Q', b, i)[0]}")
            i += 8


data = bytes.fromhex(sys.argv[1])
dump(data)
