# -*- coding: utf-8 -*-
"""在 stardust_ai12.apk 基础上全量替换武将/技能显示名为修仙名。

保持 heroid / skillid / 字节码偏移不变：只改语言表 jsc 中
`string <old>` 紧邻 `initprop <key>` 的前一个原子，且等长替换。
"""
import os
import struct
import subprocess
import sys
import zipfile

sys.stdout.reconfigure(encoding="utf-8")

SRC = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_ai12.apk"
DST = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_xianxia.apk"
NAMES = r"E:\f2\fanby\server\data\xianxia_names.txt"
JSC = (
    "assets/resourceclient_encrypt/1a22d49db891/"
    "5atP0l88Qie9z4462911048d121114EB47748W08l4H6.jsc"
)
ANCHOR = b"Hero_100001"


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


def decode_jsc(name, raw):
    if raw[:3] != b"\xef\xfe\x80":
        return bytearray(raw)
    key = name.split("/")[-1][0:20:2].encode()
    plain = rc4(key, raw[3:131]) + raw[131:]
    return bytearray(plain)


def encode_jsc(name, plain):
    if name == JSC and not plain.startswith(b"\xef\xfe\x80"):
        key = name.split("/")[-1][0:20:2].encode()
        return b"\xef\xfe\x80" + rc4(key, bytes(plain[:128])) + bytes(plain[128:])
    return bytes(plain)


def atom_at(d, q):
    if q + 4 > len(d):
        return None, 0
    v = struct.unpack_from("<I", d, q)[0]
    if v == 0xFFFFFFFF:
        return None, 0
    if v == 0:
        return "", 4
    n = v >> 1
    if v & 1:
        if n == 0 or q + 4 + n > len(d):
            return None, 0
        b = d[q + 4:q + 4 + n]
        if not all(9 <= c < 127 for c in b):
            return None, 0
        return b.decode("latin1"), 4 + n
    if n == 0 or q + 4 + n * 2 > len(d):
        return None, 0
    s = d[q + 4:q + 4 + n * 2].decode("utf-16-le", "replace")
    if any(ord(c) < 9 or (13 < ord(c) < 32) for c in s):
        return None, 0
    return s, 4 + n * 2


def find_atom_start(d):
    anchor = d.find(ANCHOR)
    if anchor < 4:
        raise RuntimeError("anchor not found")
    anchor -= 4
    cur = anchor
    start = None
    for _ in range(20000):
        found = None
        for q in range(max(0, cur - 300), cur):
            s, total = atom_at(d, q)
            if s is not None and q + total == cur:
                found = q
                break
        if found is None:
            start = cur
            break
        cur = found
    if start is None:
        raise RuntimeError("atom table start not found")
    return start


def load_names():
    out = {}
    with open(NAMES, encoding="utf-8") as f:
        for line in f:
            if not line.strip() or line.startswith("#"):
                continue
            parts = line.rstrip("\n").split("\t")
            if len(parts) != 4:
                continue
            prefix, ident, old, new = parts
            out[f"{prefix}_{ident}"] = (old, new)
    return out


def patch_jsc(plain):
    start = find_atom_start(plain)
    atoms = []
    q = start
    while q + 4 <= len(plain):
        v = struct.unpack_from("<I", plain, q)[0]
        if v == 0xFFFFFFFF:
            break
        s, total = atom_at(plain, q)
        if s is None:
            raise RuntimeError("atom parse failed at %x" % q)
        atoms.append([q, total, s])
        q += total

    names = load_names()
    old_to_new = {}
    for old, new in names.values():
        old_to_new[old] = new
    stats = {}
    for off, total, value in atoms:
        if value not in old_to_new:
            continue
        new = old_to_new[value]
        v = struct.unpack_from("<I", plain, off)[0]
        payload = new.encode("latin1") if v & 1 else new.encode("utf-16-le")
        if len(payload) != total - 4:
            continue
        plain[off + 4:off + total] = payload
        stats["renamed"] = stats.get("renamed", 0) + 1
    return plain, stats


def main():
    zin = zipfile.ZipFile(SRC)
    raw = zin.read(JSC)
    plain = decode_jsc(JSC, raw)
    plain, stats = patch_jsc(plain)
    jsc_new = encode_jsc(JSC, plain)
    print("patched", stats)

    if os.path.exists(DST):
        os.remove(DST)
    with zipfile.ZipFile(DST, "w") as zout:
        for info in zin.infolist():
            data = jsc_new if info.filename == JSC else zin.read(info.filename)
            zout.writestr(info, data, compress_type=info.compress_type)
    print("wrote", DST, os.path.getsize(DST))

    subprocess.run([
        "jarsigner", "-keystore", r"E:\f2\fanby\_peek\debug.keystore",
        "-storepass", "android", "-keypass", "android",
        "-sigalg", "SHA256withRSA", "-digestalg", "SHA-256",
        DST, "androiddebugkey",
    ], check=True)
    verify = subprocess.run(["jarsigner", "-verify", DST], capture_output=True, text=True)
    print("verify rc", verify.returncode)
    if verify.returncode != 0:
        print(verify.stdout[-2000:], verify.stderr[-2000:])


if __name__ == "__main__":
    main()
