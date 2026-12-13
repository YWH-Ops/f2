"""新手引导全流程回放（区服 #2 / 9110）。

按 data/guide_chain.txt 的主链顺序把客户端会发的命令发一遍，每一步都去
data/server_2/characters.txt 核对 guide 值，并检查这一步有没有落到 default_reply。
跑完还原存档，不影响手动测试的账号。
"""
import io
import os
import shutil
import socket
import struct
import sys
import time

KEY = b"Pinot20161213"
MAGIC = b"$-$"
PORT = 9110
DATA_DIR = "data/server_2"
CHARS = os.path.join(DATA_DIR, "characters.txt")
ACCOUNT = "10001"

failed = []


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
            d = self.s.recv(65536)
            if not d:
                raise EOFError("closed")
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

    def cmd(self, cid, payload):
        b = payload.encode()
        self.send(505, struct.pack("<II", cid, len(b)) + b)

    def drain(self, quiet=0.6):
        out = []
        self.s.settimeout(quiet)
        try:
            while True:
                pid, body = self.recv()
                if pid != 3:
                    continue
                cmd, jlen = struct.unpack_from("<II", body, 0)
                js = body[8 : 8 + jlen].decode("utf-8", "replace")
                plen = struct.unpack_from("<I", body, 8 + jlen)[0]
                pb = body[12 + jlen : 12 + jlen + plen]
                out.append((cmd, js, pb))
        except (socket.timeout, TimeoutError):
            pass
        finally:
            self.s.settimeout(6)
        return out

    def call(self, cid, payload="[]", quiet=0.6):
        self.cmd(cid, payload)
        return self.drain(quiet)


def snappy_literal(b):
    """解码 mock 的 literal-only snappy 流。"""
    i = 0
    n = 0
    s = 0
    while True:
        c = b[i]
        i += 1
        n |= (c & 0x7F) << s
        s += 7
        if not c & 0x80:
            break
    out = bytearray()
    while i < len(b):
        t = b[i]
        i += 1
        ln = (t >> 2) + 1
        if ln > 60:
            nb = ln - 60
            ln = int.from_bytes(b[i : i + nb], "little") + 1
            i += nb
        out += b[i : i + ln]
        i += ln
    assert len(out) == n, (len(out), n)
    return bytes(out)


def guide():
    if not os.path.exists(CHARS):
        return None
    for line in io.open(CHARS, encoding="utf-8"):
        if line.startswith("#") or not line.strip():
            continue
        f = line.rstrip("\n").split("\t")
        if len(f) > 7 and f[0] == ACCOUNT:
            return int(f[6])
    return None


def check(name, cond, extra=""):
    print(("  PASS  " if cond else "  FAIL  ") + name + ("" if cond else "  :: " + str(extra)))
    if not cond:
        failed.append(name)


backup = None
if os.path.exists(CHARS):
    backup = CHARS + ".guidetest.bak"
    shutil.copyfile(CHARS, backup)
    # The replay must start from a virgin account ("第一次进入游戏"). Leftover
    # rows from earlier manual runs keep lands/heroes/deploys, which makes the
    # first cmd 6 count 2 lands and jumps the guide to phase 8 immediately.
    with io.open(CHARS, "rb") as f:
        raw = f.read()
    lines = [l for l in raw.split(b"\n") if not l.startswith(ACCOUNT.encode() + b"\t")]
    with io.open(CHARS, "wb") as f:
        f.write(b"\n".join(lines))
    print("[prepare] %s 已移除 %s 旧行" % (CHARS, ACCOUNT))

c = None
try:
    c = C("127.0.0.1", PORT)
    info = ACCOUNT.encode() + b"|test|android|0.2.30"
    c.send(450, bytes([len(info)]) + info)
    pid, _ = c.recv()
    check("450 CLAskLogin -> 403", pid == 403, pid)
    c.send(501)
    c.drain(1.2)

    # 建号：guide 归零，客户端从 1001 开场
    rep = c.call(2, "[1]")
    check("cmd 2 建号", any(j.startswith("[1,") for _, j, _ in rep), rep[:1])
    check("建号后 guide=0", guide() == 0, guide())
    # 旧存档的占地/英雄/部署必须清空，否则第一次出征就跳到 phase 8
    row = next(
        (l.rstrip("\n").split("\t") for l in io.open(CHARS, encoding="utf-8") if l.startswith(ACCOUNT + "\t")),
        None,
    )
    check("建号后无残留占地/英雄/部署", row is not None and row[8] == "" and row[9] == "" and row[10] == "", row)

    steps = [
        ("301 招募(第一将)", 301, "[700101,101,0,0,0]", 2, None),
        ("30 上阵(第一队)", 30, "[1480917,1,1,1]", 3, None),
        ("6 出征(第一块地)", 6, "[1490916,1]", 4, None),
        ("10 战报列表", 10, "[[1]]", 4, "pb"),
        ("11 战报详情", 11, "[1]", 4, "pb"),
        ("504 记录阶段5(读完首份战报)", 504, "[5]", 5, None),
        ("301 招募(第二将)", 301, "[700101,101,0,0,0]", 6, None),
        ("30 上阵(第二队)", 30, "[1480917,2,2,2]", 7, None),
        ("6 出征(第二块地)", 6, "[1470916,2]", 8, None),
        ("504 记录阶段9(读完第二份战报)", 504, "[9]", 9, None),
        ("33 征兵", 33, "[1480917,100]", 10, "ok"),
        ("14 兵营升级", 14, "[148091710]", 10, "ok"),
        ("552 科技升级", 552, "[1,1]", 10, "ok"),
        ("6 出征(第三块地)", 6, "[1490915,1]", 11, None),
        ("301 招募(金币卡包)", 301, "[700211,211,3,0,0]", 12, None),
        ("30 上阵(调整)", 30, "[1480917,1,1,1]", 13, None),
        ("6 出征(第四块地)", 6, "[1470915,1]", 14, None),
        ("6 出征(第五块地)", 6, "[1490914,2]", 15, None),
    ]

    for name, cid, payload, want, expect in steps:
        rep = c.call(cid, payload)
        got = guide()
        jsons = [j for k, j, _ in rep if k == cid]
        check(f"{name} -> guide={want}", got == want, f"got {got} reply={jsons[:1]}")
        if expect == "pb":
            pb = next((p for k, _, p in rep if k == cid), b"")
            check(f"  {name} 带 pb", len(pb) > 0, len(pb))
            if cid == 11:
                raw = snappy_literal(pb)
                # field1 varint(battleId=1)=0x08 0x01, field2 LDelim=0x12
                check("  战报详情回包含 battleId 字段", b"\x08\x01\x12" in raw, raw[:8].hex())
                check("  战报详情 report 为中文", "守军".encode() in raw and b"#" not in raw, raw[:80])
        if expect == "ok":
            check(f"  {name} 不是 default_reply", jsons and '{"result":1}' in jsons[0], jsons[:1])

    # 中文地名：列表 pb 与 90005 行里都要是中文
    rep = c.call(10, "[[1,2,3,4,5]]")
    pb = next((p for k, _, p in rep if k == 10), b"")
    check("战报 pb 中 defendName=守军", "守军".encode() in pb, pb[:80])
    check("战报 pb 中 widName=野地", "野地".encode() in pb, pb[:80])
    rep = c.call(90003, "{}")
    rows = "".join(j for k, j, _ in rep if k == 90005)
    check("90005 行中 defendName=守军", "守军" in rows, rows[:120])
    check("90005 行中 widName=野地", "野地" in rows, rows[:120])
    check("90005 行中不再有 ' wilderness'", " wilderness" not in rows, "")

    # 出征推送（data/pushes.txt 的 6=90005 行）走的是另一条路径，
    # 和心跳的 battle_report_rows_json 不是同一份模板，这里单独验一次。
    rep = c.call(6, "[1490913,2]")
    push6 = "".join(j for k, j, _ in rep if k == 90005)
    check("出征推送里 defendName=守军", "守军" in push6, push6[:120])
    check("出征推送里 widName=野地", "野地" in push6, push6[:120])
    check("出征推送里不再有 ' wilderness'/' field'", " wilderness" not in push6 and '" field"' not in push6, "")
finally:
    if c is not None:
        try:
            c.s.close()
        except OSError:
            pass
    time.sleep(0.2)
    if backup and os.path.exists(backup):
        shutil.move(backup, CHARS)
        print("[restore] %s 已还原" % CHARS)
    elif os.path.exists(CHARS):
        os.remove(CHARS)
        print("[restore] 删除测试建出的 %s" % CHARS)

print()
if failed:
    print("FAILED %d: %s" % (len(failed), failed))
    sys.exit(1)
print("GUIDE FLOW OK")
