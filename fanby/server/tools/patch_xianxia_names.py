# -*- coding: utf-8 -*-
"""把 xianxia_names.txt 打进客户端语言 bundle（等长原地替换）并复核。

为什么在客户端：服务端 `HeroBase` 没有 name 字段，90005/登录包里也不发
英雄名与技能名，名字全部由客户端本地表读取。所以 `xianxia_names.txt`
的落地目标只能是客户端 `assets/resourceclient_encrypt/1a22d49db891/
5atP0l88....jsc` 这个语言 bundle。

bundle 结构（实测）：
    [u32 len][payload] 串接的常量区；每个 `<Key>_<id>` 键的前一条记录就是
    它的显示名。payload 编码：CJK 用 UTF-16LE，纯 ASCII 用单字节。
    因此「同字符数的中文名」替换后字节数不变，长度前缀无需改，整包偏移不动。

加密有两种容器（见 `_peek/bulkdec.py`）：
    FF: EF FE FF + RC4(key, zlib(plain))
    80: EF FE 80 + RC4(key, plain[:128]) + plain[128:]   ← 只有头 128 字节加密
语言 bundle 是 0x80，且名字常量区在 20 万字节之后，所以改名根本不碰密文头：
替换只发生在明文段，整包长度不变，前后 128 字节原样保留。
"""
import io
import os
import struct
import sys
import zlib

ROOT = r"E:\f2\fanby"
ENTRY = "assets/resourceclient_encrypt/1a22d49db891/5atP0l88Qie9z4462911048d121114EB47748W08l4H6.jsc"
APK = os.path.join(ROOT, "stardust_v52_signed.apk")
NAMES = os.path.join(ROOT, "server", "data", "xianxia_names.txt")
OUT_JSC = os.path.join(ROOT, "_peek", "xianxia_lang_v53.jsc")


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


def decrypt(blob, base):
    assert blob[:2] == b"\xef\xfe", "不是预期容器"
    typ = blob[2]
    key = base[0:20:2].encode()
    if typ == 0xFF:
        return zlib.decompress(rc4(key, blob[3:]))
    if typ == 0x80:
        # 只有头 128 字节是密文，其余本来就是明文
        return rc4(key, blob[3:3 + 128]) + blob[3 + 128:]
    raise AssertionError(f"未知类型 {typ:02x}")


def encrypt(plain, base, typ=0x80):
    key = base[0:20:2].encode()
    if typ == 0xFF:
        return b"\xef\xfe\xff" + rc4(key, zlib.compress(plain, 9))
    if typ == 0x80:
        return b"\xef\xfe\x80" + rc4(key, plain[:128]) + plain[128:]
    raise AssertionError("bad type")


def read_entry(apk, name):
    import zipfile

    with zipfile.ZipFile(apk) as z:
        return z.read(name)


def payload_len(tag):
    """长度前缀 -> 实际字节数。

    实测规则：偶数 = UTF-16LE（tag/2 个字符）；奇数 = 单字节 ASCII
    （(tag-1)/2 个字符）。例：0x17=23 -> "Hero_100001"（11 字节），
    0x0b=11 -> "EVA-Z"（5 字节），0x06 -> 3 个中文字（6 字节）。
    """
    return tag if tag % 2 == 0 else (tag - 1) // 2


def decode_entry(payload):
    """按内容判定编码。

    先试「全可打印 ASCII」：`48 65 72 65` 当 UTF-16 会解成「效潲」，
    当 ASCII 才是 `Here`，所以 ASCII 必须优先。
    否则按 UTF-16LE（中文常量都是这个编码）。
    """
    if payload and all(0x20 <= b <= 0x7E for b in payload):
        return payload.decode("ascii"), "utf-8"
    if len(payload) % 2 == 0 and payload:
        try:
            s = payload.decode("utf-16-le")
            if all(ord(c) >= 32 for c in s):
                return s, "utf-16-le"
        except UnicodeDecodeError:
            pass
    return None, None


def find_name_before(data, key_bytes):
    """键前一条记录 = 该键的显示名。

    布局：[tag_name][name][tag_key][Key_id] —— 名字结束在 Key 自己的
    长度前缀之前（`i-4`），所以匹配条件是 `start + 4 + n == i - 4`。
    返回 (payload_start, payload_end, text, enc)。
    """
    i = data.find(key_bytes)
    if i < 0:
        return None
    end = i - 4
    for start in range(max(0, end - 400), end - 3):
        tag = struct.unpack("<I", data[start : start + 4])[0]
        n = payload_len(tag)
        if n <= 0 or start + 4 + n != end:
            continue
        payload = data[start + 4 : end]
        text, enc = decode_entry(payload)
        if text is not None:
            return start + 4, end, text, enc
    return None


def main():
    base = os.path.basename(ENTRY)
    plain = decrypt(read_entry(APK, ENTRY), base)
    print("解密后", len(plain), "字节")

    rows = []
    with io.open(NAMES, encoding="utf-8") as f:
        for line in f:
            p = line.rstrip("\n").split("\t")
            if len(p) >= 4:
                rows.append(p)

    buf = bytearray(plain)
    ok = miss = bad = 0
    misses = []
    for key, hid, old, new in rows:
        if old == new or not old or not new:
            continue
        hit = find_name_before(bytes(buf), ("%s_%s" % (key, hid)).encode())
        if not hit:
            miss += 1
            misses.append((key, hid, old, "键没找到"))
            continue
        p0, p1, text, enc = hit
        if text != old:
            bad += 1
            misses.append((key, hid, old, "现值为 " + text[:12]))
            continue
        enc_new = new.encode(enc)
        if len(enc_new) != p1 - p0:
            bad += 1
            misses.append((key, hid, old, "长度不符 %d!=%d" % (len(enc_new), p1 - p0)))
            continue
        buf[p0:p1] = enc_new
        ok += 1

    print("替换成功", ok, "跳过(键/名不匹配)", bad, "键缺失", miss)
    for m in misses[:6]:
        print("  !", m)

    out = bytes(buf)
    # 复核：用新串重新解一遍，确认写进去的就是新名
    recheck = 0
    for key, hid, old, new in rows:
        if old == new or not old or not new:
            continue
        hit = find_name_before(out, ("%s_%s" % (key, hid)).encode())
        if hit and hit[2] == new:
            recheck += 1
    print("复核命中新名", recheck)

    if recheck != ok:
        # 有替换落在了「不是这条记录的边界」上：宁可什么都不产出，
        # 也不要交一个名字错位/串行的客户端包。
        print(
            "!! 复核数 %d != 替换数 %d：定位存在歧义，拒绝写盘。"
            % (recheck, ok)
        )
        sys.exit(2)

    open(OUT_JSC, "wb").write(out)
    # 加密后再解密，确认容器可逆、字节完全一致
    assert decrypt(encrypt(out, base), base) == out, "加解密不可逆"
    print("写盘", OUT_JSC, os.path.getsize(OUT_JSC))


if __name__ == "__main__":
    main()
