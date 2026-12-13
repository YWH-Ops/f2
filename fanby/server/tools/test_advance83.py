"""一次性验证：cmd 83 HERO_ADVANCE 进阶 uid20（材料 uid21），确认补 10 点。"""
import json, socket, struct, sys

KEY = b"Pinot20161213"
MAGIC = b"$" + b"-" + b"$"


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
        self.buf = self.buf[10 + ln:]
        return pid, raw[10:]

    def json_cmd(self, cmd_id, js):
        b = js.encode()
        self.send(505, struct.pack("<II", cmd_id, len(b)) + b)
        pid, body = self.recv()
        assert pid == 3, pid
        cmd, jlen = struct.unpack_from("<II", body, 0)
        return cmd, body[8:8 + jlen].decode()


c = C("127.0.0.1", 9100)
info = json.dumps([0, "10001", ["zh-test"], 1, "0.2.30.7740", "", "android", "cn", "zh"]).encode()
c.send(450, bytes([len(info)]) + info)
pid, body = c.recv()
assert pid == 403, pid

c.send(501, b"")
pid, body = c.recv()
assert pid == 3, pid

cmd, js = c.json_cmd(83, "[20,[21]]")
print("cmd", cmd, "resp", js[:200])
