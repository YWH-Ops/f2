"""模拟客户端 TCP 登录握手（450/403/501），验证游戏端口响应。"""
import socket
import struct
import sys

KEY = b"Pinot20161213"
MAGIC = b"$-$"


def mask(b):
    return bytes(c ^ KEY[i % 13] for i, c in enumerate(b))


def enc(pid, body=b""):
    h = struct.pack("<H", pid) + b"\x00\x00\x00\x00"
    h += len(body).to_bytes(3, "little") + b"\x00"
    return mask(h + body)


def recv_pkt(s, buf):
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
    return pid, raw[10:], buf[10 + ln:]


host, port = sys.argv[1], int(sys.argv[2])
s = socket.create_connection((host, port), timeout=5)
print("connected, sending 450 CLAskLogin...")
info = b"10001|test|android|0.2.30"
s.sendall(enc(450, bytes([len(info)]) + info))
pid, body, buf = recv_pkt(s, b"")
print("recv pid=%d bodylen=%d" % (pid, len(body)))
# 403 之后发 501（登录请求），服务端会推表数据
s.sendall(enc(501))
got = []
while True:
    try:
        s.settimeout(2.0)
        pid, body, buf = recv_pkt(s, buf)
        got.append(pid)
        if pid == 3:
            import struct as st
            cmd, jlen = st.unpack_from("<II", body, 0)
            js = body[8 : 8 + jlen][:60]
            print("  GCJsonCmd cmd=%d json=%s..." % (cmd, js))
        else:
            print("  pkt pid=%d len=%d" % (pid, len(body)))
    except socket.timeout:
        break
print("done, pids:", got[:20])
s.close()
