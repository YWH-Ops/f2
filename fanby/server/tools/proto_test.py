"""临时协议回归：验证重构后的游戏服仍能完成 450/505/90003 往返，且空闲连接不被读超时踢掉。"""
import socket
import struct
import sys
import time

KEY = b"Pinot20161213"
MAGIC = b"$-$"


def mask(b):
    return bytes(c ^ KEY[i % 13] for i, c in enumerate(b))


def enc(pid, body=b""):
    h = struct.pack("<H", pid) + b"\x00\x00\x00\x00"
    h += len(body).to_bytes(3, "little") + b"\x00"
    return mask(h + body)


class C:
    def __init__(self, host, port):
        self.s = socket.create_connection((host, port), timeout=6)
        self.buf = b""

    def send(self, pid, body=b""):
        self.s.sendall(enc(pid, body))

    def _fill(self, n):
        while len(self.buf) < n:
            d = self.s.recv(8192)
            if not d:
                raise EOFError("connection closed")
            self.buf += d

    def recv(self):
        # 服务端每包前面带 3 字节明文魔数，客户端靠它定位包头
        while True:
            self._fill(3)
            if self.buf[:3] == MAGIC:
                break
            self.buf = self.buf[1:]
        self.buf = self.buf[3:]
        self._fill(10)
        h = mask(self.buf[:10])
        pid = struct.unpack_from("<H", h, 0)[0]
        ln = int.from_bytes(h[6:9], "little")
        self._fill(10 + ln)
        raw = mask(self.buf[: 10 + ln])
        self.buf = self.buf[10 + ln :]
        return pid, raw[10:]


def gc_json(body):
    cmd, jlen = struct.unpack_from("<II", body, 0)
    js = body[8 : 8 + jlen]
    off = 8 + jlen
    plen = struct.unpack_from("<I", body, off)[0]
    return cmd, js, body[off + 4 : off + 4 + plen]


failed = []


def check(name, cond, extra=""):
    print(("  PASS  " if cond else "  FAIL  ") + name + ((" :: " + str(extra)) if extra and not cond else ""))
    if not cond:
        failed.append(name)


print("[协议] 登录 + 业务命令 + 空闲保活")
c = C("127.0.0.1", 9100)
info = b"10001|test|android|0.2.30"
c.send(450, bytes([len(info)]) + info)

pid, body = c.recv()
check("登录回 403 LCRetCharLogin", pid == 403, pid)
check("403 正文长度 70", len(body) == 70, len(body))
check("403 里带回 userGuid=10001", int.from_bytes(body[62:70], "little") == 10001, body.hex())

# 客户端第二条连接（CGConnect）才会收到 Login protobuf 推送
c.send(501)
pid, body = c.recv()
cmd, js, pb = gc_json(body) if pid == 3 else (None, b"", b"")
check("CGConnect 后推送 GCJsonCmd", pid == 3, pid)
check("登录 pb 非空", len(pb) > 0, len(pb))

js = b'{"test":1}'
c.send(505, struct.pack("<II", 1234, len(js)) + js)
pid, body = c.recv()
cmd, js, pb = gc_json(body)
check("未知命令回同一 cmdId", cmd == 1234, cmd)
check("未知命令走 default 兜底", js == b'{"result":0}', js)

# 空闲 3 秒：读超时是 500ms 轮询，不能把连接踢掉
time.sleep(3.0)
c.send(505, struct.pack("<II", 100, len(b"[]")) + b"[]")
pid, body = c.recv()
check("空闲 3 秒后连接仍可用", pid == 3, pid)

# 心跳 90003 会触发 90005/2008 推送
c.send(505, struct.pack("<II", 90003, len(b"[]")) + b"[]")
seen = []
for _ in range(6):
    pid, body = c.recv()
    if pid == 3:
        cmd, js, _ = gc_json(body)
        seen.append(cmd)
    if 2008 in seen and 90005 in seen:
        break
check("心跳触发 2008 世界视图推送", 2008 in seen, seen)
check("心跳触发 90005 表数据推送", 90005 in seen, seen)
c.s.close()

print()
if failed:
    print("FAILED %d: %s" % (len(failed), failed))
    sys.exit(1)
print("PROTOCOL OK")
