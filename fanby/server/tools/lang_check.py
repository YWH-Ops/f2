"""验证服务器下发的 AttrUser.language（Msg.proto AttrUser field 37）。

登录后 msg_login 的 pb 里带 PlayerAttr -> AttrUserList -> AttrUser(field 37)。
客户端 UserData.getLanguage 读的就是这个值，缺失时回退 "en"（界面全英文）。
"""
import io
import socket
import struct
import sys

KEY = b"Pinot20161213"
MAGIC = b"$-$"
PORT = 9110
ACCOUNT = "10001"


def mask(b):
    return bytes(c ^ KEY[i % 13] for i, c in enumerate(b))


def enc(pid, body=b""):
    h = struct.pack("<H", pid) + b"\x00\x00\x00\x00"
    h += len(body).to_bytes(3, "little") + b"\x00"
    return mask(h + body)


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


def snappy_uncompress(data):
    """解码 mock 的 literal-only snappy 流。"""
    if not data:
        return b""
    n, i = rv(data, 0)
    if n == len(data) - i:
        return data[i:]
    out = bytearray()
    while i < len(data):
        tag = data[i]
        i += 1
        t = tag & 3
        if t == 0:
            ln = (tag >> 2) + 1
            if ln > 60:
                nb = ln - 60
                ln = int.from_bytes(data[i : i + nb], "little") + 1
                i += nb
            out += data[i : i + ln]
            i += ln
        else:
            raise ValueError(f"non-literal snappy tag {t}")
    return bytes(out)


def walk(b, ind, hits):
    i = 0
    while i < len(b):
        k, i = rv(b, i)
        f, w = k >> 3, k & 7
        if w == 0:
            v, i = rv(b, i)
            if f == 37:
                hits.append(("field37-varint", v))
        elif w == 2:
            n, i = rv(b, i)
            sub = b[i : i + n]
            i += n
            if f == 37:
                try:
                    hits.append(("field37-str", sub.decode("utf-8")))
                except UnicodeDecodeError:
                    hits.append(("field37-bytes", sub.hex()))
            elif n:
                walk(sub, ind + 1, hits)
        elif w == 5:
            i += 4
        elif w == 1:
            i += 8
        else:
            return


def main():
    s = socket.create_connection(("127.0.0.1", PORT), timeout=6)
    info = ACCOUNT.encode() + b"|test|android|0.2.30"
    s.sendall(enc(450, bytes([len(info)]) + info))
    buf = b""

    def recv():
        nonlocal buf
        while True:
            while len(buf) < 3:
                buf += s.recv(65536)
            if buf[:3] == MAGIC:
                break
            buf = buf[1:]
        buf = buf[3:]
        while len(buf) < 10:
            buf += s.recv(65536)
        h = mask(buf[:10])
        pid = struct.unpack_from("<H", h, 0)[0]
        ln = int.from_bytes(h[6:9], "little")
        while len(buf) < 10 + ln:
            buf += s.recv(65536)
        raw = mask(buf[: 10 + ln])
        buf = buf[10 + ln :]
        return pid, raw[10:]

    recv()
    s.sendall(enc(501))
    s.settimeout(1.5)
    found = []
    try:
        while True:
            pid, body = recv()
            if pid != 3:
                continue
            cmd, jlen = struct.unpack_from("<II", body, 0)
            jtxt = body[8 : 8 + jlen].decode("utf-8", "replace")
            plen = struct.unpack_from("<I", body, 8 + jlen)[0]
            pb = body[12 + jlen : 12 + jlen + plen]
            if not pb:
                continue
            try:
                raw = snappy_uncompress(pb)
            except ValueError as e:
                print(f"cmd={cmd} pb snappy error: {e}")
                continue
            hits = []
            walk(raw, 0, hits)
            langs = [h for h in hits if h[0] == "field37-str"]
            found.append((cmd, jtxt[:40], langs))
            print(f"cmd={cmd} json={jtxt[:40]!r} pb={len(pb)}B raw={len(raw)}B field37={langs}")
    except (socket.timeout, TimeoutError):
        pass
    finally:
        s.close()

    if not found:
        print("no pb received")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
