import io
import json
import socket
import struct
import sys

KEY = b"Pinot20161213"
HDR = 10


def mask(b):
    return bytes(c ^ KEY[i % 13] for i, c in enumerate(b))


def enc(pid, body=b"", flags=0):
    h = struct.pack("<H", pid) + b"\x00\x00\x00\x00"
    h += len(body).to_bytes(3, "little") + bytes([flags])
    return mask(h + body)


class C:
    def __init__(self, host, port):
        self.s = socket.create_connection((host, port), timeout=5)
        self.buf = b""

    def send(self, pid, body=b""):
        self.s.sendall(enc(pid, body))

    def recv(self):
        while True:
            while len(self.buf) < 3 + HDR:
                d = self.s.recv(4096)
                if not d:
                    return None
                self.buf += d
            if self.buf[:3] != b"$-$":
                raise ValueError("missing magic: %r" % self.buf[:3])
            self.buf = self.buf[3:]
            h = mask(self.buf[:HDR])
            pid = struct.unpack_from("<H", h, 0)[0]
            ln = int.from_bytes(h[6:9], "little")
            total = HDR + ln
            while len(self.buf) < total:
                d = self.s.recv(4096)
                if not d:
                    return None
                self.buf += d
            raw = mask(self.buf[:total])
            self.buf = self.buf[total:]
            return pid, raw[HDR:]

    def json_cmd(self, cmd_id, js):
        b = js.encode()
        self.send(505, struct.pack("<II", cmd_id, len(b)) + b)
        pid, body = self.recv()
        assert pid == 3, pid
        got, jlen = struct.unpack_from("<II", body, 0)
        assert got == cmd_id, (got, cmd_id)
        text = body[8:8 + jlen].decode()
        off = 8 + jlen
        plen = struct.unpack_from("<I", body, off)[0]
        pb = body[off + 4:off + 4 + plen]
        return text, pb


def snappy_literal(pb):
    if not pb:
        return b""
    # skip uncompressed length varint
    i = 0
    while pb[i] & 0x80:
        i += 1
    i += 1
    out = b""
    while i < len(pb):
        tag = pb[i]
        i += 1
        if tag & 3:
            raise ValueError("not a literal-only snappy stream")
        code = tag >> 2
        if code < 60:
            n = code + 1
        else:
            extra = code - 59
            val = 0
            for k in range(extra):
                val |= pb[i] << (8 * k)
                i += 1
            n = val + 1
        out += pb[i:i + n]
        i += n
    return out


def pb_bool_field(msg, field):
    i = 0
    val = None
    while i < len(msg):
        tag = msg[i]
        i += 1
        f, wire = tag >> 3, tag & 7
        if wire == 0:
            v = 0
            shift = 0
            while True:
                b = msg[i]
                i += 1
                v |= (b & 0x7F) << shift
                shift += 7
                if not b & 0x80:
                    break
            if f == field:
                val = v
        elif wire == 2:
            ln = 0
            shift = 0
            while True:
                b = msg[i]
                i += 1
                ln |= (b & 0x7F) << shift
                shift += 7
                if not b & 0x80:
                    break
            i += ln
        else:
            raise ValueError(wire)
    return val


def login(c, account):
    info = json.dumps([0, account, ["zh-test"], 1, "0.2.30.7740", "", "android", "cn", "zh"]).encode()
    c.send(450, bytes([len(info)]) + info)
    pid, body = c.recv()
    assert pid == 403, pid
    return body


def connect(c):
    c.send(501, b"")
    pid, body = c.recv()
    assert pid == 3, pid
    cmd, jlen = struct.unpack_from("<II", body, 0)
    js = body[8:8 + jlen].decode()
    off = 8 + jlen
    plen = struct.unpack_from("<I", body, off)[0]
    pb = body[off + 4:off + 4 + plen]
    return cmd, js, snappy_literal(pb)


def main():
    host = sys.argv[1] if len(sys.argv) > 1 else "127.0.0.1"
    port = int(sys.argv[2]) if len(sys.argv) > 2 else 19100
    account = "88888"
    # The mock persists characters in data/characters.txt; drop the test row so
    # the run always starts from a brand-new account.
    path = "data/characters.txt"
    try:
        with io.open(path, encoding="utf-8") as f:
            lines = f.readlines()
        with io.open(path, "w", encoding="utf-8", newline="\n") as f:
            for line in lines:
                if not line.startswith(account + "\t"):
                    f.write(line)
    except FileNotFoundError:
        pass

    c = C(host, port)
    login(c, account)
    cmd, js, pb = connect(c)
    doc = json.loads(js)
    assert cmd == 1 and doc[2] == 0, (cmd, doc[2])
    assert pb_bool_field(pb, 4) == 0, "new account must abort world entry"
    print("new login: type=0 regionState=0 payload", type(doc[3]).__name__)

    js, _ = c.json_cmd(3, '["TestLord",false]')
    assert json.loads(js)["result"] == 0, js
    js, pb = c.json_cmd(2, "[7,0]")
    doc = json.loads(js)
    assert doc[0] == 1, js
    assert pb, "create must carry Msg.Create"
    print("create:", js[:90], "... pb", len(pb))

    js, _ = c.json_cmd(504, "[3]")
    assert json.loads(js)["result"] == 0

    js, _ = c.json_cmd(711, "[]")
    hist = json.loads(js)
    assert len(hist) == 9, len(hist)
    assert hist[0] and hist[2], "world (position 0) and region (position 2) slots must be present"
    world_vo = hist[0][0][1]
    assert world_vo[11] == 0, world_vo
    assert hist[2][0][1][11] == 3
    print("chat history slots:", [len(x) for x in hist], "world indeed", world_vo[11])

    js, _ = c.json_cmd(710, '[0,0,"hello mock",0]')
    assert json.loads(js)["result"] == 0
    pid, body = c.recv()
    assert pid == 3
    cmd, jlen = struct.unpack_from("<II", body, 0)
    assert cmd == 2100, cmd
    push = json.loads(body[8:8 + jlen])
    assert push[0] == 0 and push[1][4] == "hello mock", push
    print("chat echo push:", body[8:8 + jlen][:100])
    c.s.close()

    c = C(host, port)
    login(c, account)
    cmd, js, pb = connect(c)
    doc = json.loads(js)
    assert cmd == 1 and doc[2] == 7, (cmd, doc[2])
    assert pb_bool_field(pb, 4) == 1, "returning account must enter world"
    userdata = json.dumps(doc[3])
    assert "Tb_user_stuff" in userdata and "joined_custom_channel" in userdata
    print("return login: type=7 regionState=1 userdata ok")

    # The real client logs in on one socket and plays on another; the gameplay
    # socket must resume the same persisted character without CL_ASK_LOGIN.
    c2 = C(host, port)
    cmd, js, pb2 = connect(c2)
    doc2 = json.loads(js)
    assert cmd == 1 and doc2[2] == 7, (cmd, doc2[2])
    assert pb_bool_field(pb2, 4) == 1, "second socket must resume the character"
    print("second socket: resumed account ok")
    c2.s.close()

    with io.open("data/characters.txt", encoding="utf-8") as f:
        row = [l for l in f if l.startswith(account + "\t")]
    assert row, "character row must be keyed by the login account"
    print("persisted row:", row[0].strip().split("\t")[:4])

    c.json_cmd(5, "[273,307,275,305]")
    seen = []
    for _ in range(3):
        pid, body = c.recv()
        assert pid == 3
        cmd, jlen = struct.unpack_from("<II", body, 0)
        text = body[8:8 + jlen].decode()
        seen.append((cmd, text))
    world = [t for cid, t in seen if cid == 2008][0]
    db = [t for cid, t in seen if cid == 90005][0]
    # region 7 -> world_spawn.txt spawn (1112,457), wid 11120457
    assert "TestLord" in world and "11120457" in world, world
    assert "(x_min)" not in world and "{" not in world.split('"63')[0], world
    assert '"region":7' in db and "{region}" not in db, db[:200]
    assert '"wid":11120457' in db and "{city_wid}" not in db
    print("world view push: name/city/region substituted ok")
    c.s.close()


if __name__ == "__main__":
    main()
