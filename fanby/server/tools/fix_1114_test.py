"""回归：2026-11-14 修复（兵力 / 保护勾选 / 多材料进阶 / 上阵或被保护主卡可进阶）。

跑法（需先起一个隔离实例，端口 19100）。倒计时用例依赖 3 秒升级耗时：
    cd server/_selftest
    STARDUST_BUILD_SECS=3 ../target/release/stardust-mock.exe \
        --game-port 19100 --http-port 19090 --update-port 19800 \
        --admin-port 0 --data-dir data/_selftest --advertise-host 127.0.0.1
    python server/tools/fix_1114_test.py 19100

脚本会重写隔离实例的 characters.txt，不碰正式存档。
"""
import json
import os
import socket
import struct
import sys
import time

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 19100
HOST = "127.0.0.1"
KEY = b"Pinot20161213"
MAGIC = b"$-$"
# 区服 #1 的 data_dir() 固定为 cwd 下的 data/，不跟随 --data-dir。
CHARS = os.path.abspath(
    os.path.join(os.path.dirname(__file__), "..", "_selftest", "data", "characters.txt")
)
ACCOUNT = "selftest1114"
# 预置 4 块地：等级码 73 / 64 / 52 / 11（与客户端 TerrainResourceData 一致），
# 用来验证「每块地对应自己的守军与资源加成」而不是一个全局固定值。
# 1490918=Lv7铁矿(铁+1600) 1470918=Lv6粮田(粮+1550)
# 1460918=Lv5石料(石+1200) 1500915=Lv1(木+45/铁+45/石+45)
LANDS = "1490918:1794000000;1470918:1794000001;1460918:1794000002;1500915:1794000003"
EXPECT_FIELD = [45, 1245, 1645, 1550]  # [wood, stone, iron, food]


def mask(b):
    return bytes(c ^ KEY[i % 13] for i, c in enumerate(b))


def enc(pid, body=b""):
    h = struct.pack("<H", pid) + b"\x00\x00\x00\x00"
    h += len(body).to_bytes(3, "little") + b"\x00"
    return mask(h + body)


def rv(b, i):
    v, s = 0, 0
    while True:
        c = b[i]
        i += 1
        v |= (c & 0x7F) << s
        if not c & 0x80:
            return v, i
        s += 7


def snappy_uncompress(data):
    if not data:
        return b""
    n, i = rv(data, 0)
    if n == len(data) - i:
        return data[i:]
    out = bytearray()
    while i < len(data):
        tag = data[i]
        i += 1
        if tag & 3:
            raise ValueError("non-literal snappy tag")
        ln = (tag >> 2) + 1
        if ln > 60:
            nb = ln - 60
            ln = int.from_bytes(data[i:i + nb], "little") + 1
            i += nb
        out += data[i:i + ln]
        i += ln
    return bytes(out)


def fields(b):
    """产出 (field_no, wire, value)；wire=2 时 value 为 bytes。"""
    i = 0
    while i < len(b):
        k, i = rv(b, i)
        f, w = k >> 3, k & 7
        if w == 0:
            v, i = rv(b, i)
            yield f, w, v
        elif w == 2:
            n, i = rv(b, i)
            yield f, w, b[i:i + n]
            i += n
        elif w == 5:
            i += 4
        elif w == 1:
            i += 8
        else:
            return


def hero_rows_from_pb(pb):
    """从 90005 的 AttrUpdateList 里取 {heroUid: {hp, advance, lock, armyId}}。"""
    out = {}
    try:
        raw = snappy_uncompress(pb)
    except Exception:
        return out
    for f, w, sub in fields(raw):
        if f != 1 or w != 2:
            continue
        name, hero = None, None
        for a, aw, av in fields(sub):
            if a == 1 and aw == 2:
                name = av.decode("utf-8", "replace")
            elif a == 5 and aw == 2:
                hero = av
        if name != "AttrHero" or hero is None:
            continue
        row = {}
        for a, aw, av in fields(hero):
            if aw == 0 and a in (1, 3, 4, 17, 23):
                row[{1: "uid", 3: "advance", 4: "armyId", 17: "hp", 23: "lock"}[a]] = av
        if "uid" in row:
            out[row["uid"]] = row
    return out


def res_rows_from_pb(pb):
    """从 90005 的 AttrUpdateList 里取 AttrUserRes {字段号: 值}。"""
    out = {}
    try:
        raw = snappy_uncompress(pb)
    except Exception:
        return out
    for f, w, sub in fields(raw):
        if f != 1 or w != 2:
            continue
        name, res = None, None
        for a, aw, av in fields(sub):
            if a == 1 and aw == 2:
                name = av.decode("utf-8", "replace")
            elif a == 7 and aw == 2:
                res = av
        if name != "AttrUserRes" or res is None:
            continue
        for a, aw, av in fields(res):
            if aw == 0:
                out[a] = av
    return out


def army_rows_from_pb(pb):
    """从 90005 的 AttrUpdateList 里取 {armyId: {base, middle, front}}。"""
    out = {}
    try:
        raw = snappy_uncompress(pb)
    except Exception:
        return out
    for f, w, sub in fields(raw):
        if f != 1 or w != 2:
            continue
        name, army = None, None
        for a, aw, av in fields(sub):
            if a == 1 and aw == 2:
                name = av.decode("utf-8", "replace")
            elif a == 4 and aw == 2:
                army = av
        if name != "AttrArmy" or army is None:
            continue
        row = {}
        for a, aw, av in fields(army):
            if aw == 0 and a in (4, 5, 6, 7):
                row[{4: "armyId", 5: "base", 6: "middle", 7: "front"}[a]] = av
        if "armyId" in row:
            out[row["armyId"]] = row
    return out


def gc_json(body):
    if len(body) < 12:
        return None
    cmd, jlen = struct.unpack_from("<II", body, 0)
    off = 8 + jlen
    if off + 4 > len(body):
        return None
    plen = struct.unpack_from("<I", body, off)[0]
    return cmd, body[8:8 + jlen], body[off + 4:off + 4 + plen]


class C:
    def __init__(self):
        self.s = socket.create_connection((HOST, PORT), timeout=4)
        self.buf = bytearray()
        self.armies = {}
        self.tables = {}
        # 最近一次 90005 推下来的 Tb_build 行：{build_id: level} / 完整行
        self.build_levels = {}
        self.build_rows = {}
        self.last_armies = {}
        self.last_tables = {}
        # 所有 90005 表行按表名归档（同名多行不互相覆盖）
        self.table_rows = {}
        # 最近一次 AttrUserRes 行：{字段号: 值}
        self.last_res = {}
        # 2008 世界视图原文（放弃领地后核对地块是否消失）
        self.world_views = []
        # 90005 里的 DELETE 行 (op=3)：[3, "表名", 主键]
        self.remove_rows = []

    def send(self, pid, body=b""):
        self.s.sendall(enc(pid, body))

    def drain(self, seconds=0.7):
        self.s.settimeout(0.2)
        end = time.time() + seconds
        while time.time() < end:
            try:
                d = self.s.recv(65536)
            except socket.timeout:
                continue
            if not d:
                break
            self.buf += d
        pkts = []
        i = 0
        while True:
            j = self.buf.find(MAGIC, i)
            if j < 0:
                break
            p = j + 3
            if len(self.buf) < p + 10:
                break
            h = mask(self.buf[p:p + 10])
            pid = struct.unpack_from("<H", h, 0)[0]
            ln = int.from_bytes(h[6:9], "little")
            total = p + 10 + ln
            if len(self.buf) < total:
                break
            raw = mask(self.buf[p:total])
            pkts.append((pid, raw[10:]))
            i = total
        del self.buf[:i]
        return pkts

    def consume(self, pkts, cmd_id=None):
        """统一解析回包与 90005 推送，供「发请求」和「纯等推送」复用。"""
        reply, heroes = None, {}
        for pid, body in pkts:
            if pid != 3:
                continue
            g = gc_json(body)
            if not g:
                continue
            cid, jtxt, pb = g
            if cid == 2008 and jtxt:
                self.world_views.append(jtxt.decode("utf-8", "replace"))
            if cid == cmd_id and reply is None:
                reply = jtxt.decode("utf-8", "replace")
            if cid == 90005 and pb:
                heroes.update(hero_rows_from_pb(pb))
                self.armies.update(army_rows_from_pb(pb))
                r = res_rows_from_pb(pb)
                if r:
                    self.last_res = r
            if cid == 90005 and jtxt:
                try:
                    for row in json.loads(jtxt.decode("utf-8", "replace")):
                        if isinstance(row, list) and len(row) >= 3 and row[0] == 3:
                            self.remove_rows.append(row)
                        if isinstance(row, list) and len(row) >= 3 and isinstance(row[2], dict):
                            self.tables[row[1]] = row[2]
                            self.table_rows.setdefault(row[1], []).append(row[2])
                            if row[1] == "Tb_build":
                                d = row[2]
                                bid = d.get("build_id")
                                if bid is None and d.get("build_id_u"):
                                    bid = int(d["build_id_u"]) % 100
                                if bid is not None:
                                    bid = int(bid)
                                    self.build_levels[bid] = int(d.get("level", 0))
                                    self.build_rows[bid] = d
                except Exception:
                    pass
        self.last_armies = self.armies
        self.last_tables = self.tables
        return reply, heroes

    def json_cmd(self, cmd_id, js, wait=0.7):
        b = js.encode()
        self.send(505, struct.pack("<II", cmd_id, len(b)) + b)
        self.build_levels = {}
        self.build_rows = {}
        return self.consume(self.drain(wait), cmd_id)

    def wait_pushes(self, seconds):
        """不发任何请求，只收服务端定时推送（倒计时到期结算）。"""
        self.build_levels = {}
        self.build_rows = {}
        return self.consume(self.drain(seconds))


def seed_save():
    # heroes: uid:heroId:level:advance:type:skill:pointLeft:awake:lock:atk:def:des:int:spd
    h = lambda uid, hid, lvl, adv=0: (
        f"{uid}:{hid}:{lvl}:{adv}:1:200001,1|:0:0:0:0:0:0:0:0"
    )
    heroes = ";".join([h(1, 100003, 5), h(21, 100004, 1), h(29, 100005, 1),
                       h(2, 100006, 1, 9), h(31, 100007, 1), h(32, 100008, 1),
                       h(33, 100009, 1), h(34, 100010, 1), h(35, 100011, 1),
                       h(36, 100012, 1)])
    cols = [ACCOUNT, "10001", "测试", "1", "290", "290", "15", "1", LANDS,
            "1:1", heroes, "0", "0", "1200", ""]
    os.makedirs(os.path.dirname(CHARS), exist_ok=True)
    with open(CHARS, "w", encoding="utf-8") as f:
        f.write("\t".join(cols) + "\n")
    # 隔离实例可能残留上一轮自测的升级队列 / 建筑等级。不重置就会出现
    # 「兵站 1 级」用例实际读到 40:3、统帅厅 42:5 的假失败。
    data_dir = os.path.dirname(CHARS)
    q = os.path.join(data_dir, "build_queue.txt")
    if os.path.exists(q):
        os.remove(q)
    default_builds = ";".join(
        f"{bid}:{lv}" for bid, lv in (
            (10, 6), (13, 6), (20, 3), (21, 3), (22, 3), (23, 3), (24, 3),
            (25, 2), (30, 1), (31, 1), (32, 1), (33, 1), (34, 1), (35, 1),
            (36, 1), (37, 1), (40, 1), (42, 1), (43, 1), (44, 1),
            (51, 1), (52, 1), (53, 1), (54, 1), (61, 1),
        ))
    with open(os.path.join(data_dir, "builds.txt"), "w", encoding="utf-8") as f:
        f.write(f"{ACCOUNT}\t{default_builds}\n")
    # 出生时间：新手保护期/放弃耗时都按它算，默认写成「刚刚出生」，
    # 否则隔离实例上一轮留下的 old born 会让新手期用例失效。
    with open(os.path.join(data_dir, "newbie.txt"), "w", encoding="utf-8") as f:
        f.write(f"{ACCOUNT}\t{int(time.time())}\n")


def save_heroes():
    with open(CHARS, encoding="utf-8") as f:
        for line in f:
            p = line.rstrip("\n").split("\t")
            if p[0] == ACCOUNT:
                return {int(e.split(":")[0]): [int(x) for x in e.split(":")[:5]]
                        for e in p[10].split(";") if e}
    return {}


def deploys_of():
    with open(CHARS, encoding="utf-8") as f:
        for line in f:
            p = line.rstrip("\n").split("\t")
            if p[0] == ACCOUNT:
                return p[9]
    return ""


def check(label, ok, detail=""):
    print(("PASS  " if ok else "FAIL  ") + label + ("  " + detail if detail else ""))
    return ok


def main():
    seed_save()
    c = C()
    info = json.dumps([0, ACCOUNT, ["zh-test"], 1, "0.2.30.7740", "", "android", "cn", "zh"]).encode()
    c.send(450, bytes([len(info)]) + info)
    c.drain(0.6)
    c.send(501, b"")
    c.drain(0.8)
    ok_all = True

    # 1) 保护勾选：true -> 1, false -> 0（旧实现两者都写成 1）
    _, heroes = c.json_cmd(82, "[1,true]")
    ok_all &= check("保护 true 写入 lockState=1", _lock(save_heroes(), 1, 8) == 1,
                    "存档 lock 字段")
    _, heroes = c.json_cmd(82, "[1,false]")
    ok_all &= check("保护 false 写入 lockState=0", _lock(save_heroes(), 1, 8) == 0)
    ok_all &= check("90005 回推 lockState=0", heroes.get(1, {}).get("lock") == 0,
                    f"pb={heroes.get(1)}")

    # 2) 未上阵卡兵力为 0，上阵未征兵 = 基础兵力 level*100（uid 1 是 5 级 = 500）。
    #    旧公式「上限*2/5」会算出碎数（1 级上限 100 时 = 40），已废弃。
    ok_all &= check("未上阵卡 heroHp=0", all(heroes.get(u, {}).get("hp") == 0 for u in (21, 29, 31)),
                    f"21={heroes.get(21)} 29={heroes.get(29)}")
    ok_all &= check("已上阵未征兵 heroHp=level*100=500", heroes.get(1, {}).get("hp") == 500,
                    f"pb={heroes.get(1)}")

    # 3) 征兵后补满，但不会自动等于「等级上限」之前就满编
    _, h2 = c.json_cmd(33, "[]")
    ok_all &= check("征兵后上阵卡 heroHp=level*100=500", h2.get(1, {}).get("hp") == 500,
                    f"pb={h2.get(1)}")
    ok_all &= check("征兵不改变未上阵卡 0 兵", all(h2.get(u, {}).get("hp") == 0 for u in (21, 29)))

    # 4) 多材料进阶：2 张 -> 2 星 / 20 点；两张材料都被消耗
    r, _ = c.json_cmd(83, "[1,[21,29]]")
    hs = save_heroes()
    ok_all &= check("多材料进阶回包成功", r is not None and '"result":1' in r.replace(" ", ""), str(r))
    ok_all &= check("2 张材料 -> advanceNum=2", hs[1][3] == 2, f"advance={hs[1][3]}")
    ok_all &= check("2 张材料 -> pointLeft=20", _col(hs, 1, 6) == 20, f"pointLeft={_col(hs, 1, 6)}")
    ok_all &= check("两张材料都被消耗", 21 not in hs and 29 not in hs, f"剩余={sorted(hs)}")

    # 5) 满星边界：room=1，只消耗 1 张，另两张不浪费
    r, _ = c.json_cmd(83, "[2,[31,32,33]]")
    hs = save_heroes()
    ok_all &= check("满星只加 1 星到 10", hs[2][3] == 10, f"advance={hs[2][3]}")
    left = [u for u in (31, 32, 33) if u in hs]
    ok_all &= check("满星后多余材料保留不浪费", len(left) == 2, f"保留={left}")

    # 6) 被保护 + 已上阵的主卡依然可以自己进阶。旧实现查主卡
    #    `lock_state == 0`，实机表现成「上阵的卡要撤下来才能进阶」。
    #    seed 里 deploys="1:1"，uid 1 一直在阵上。
    c.json_cmd(82, "[1,true]")
    before = _col(hs, 1, 3)
    r, pushed = c.json_cmd(83, "[1,[34]]")
    hs = save_heroes()
    ok_all &= check("被保护+上阵主卡可进阶",
                    r is not None and '"result":1' in r.replace(" ", "")
                    and _col(hs, 1, 3) == before + 1,
                    f"reply={r} advance={_col(hs, 1, 3)}")
    ok_all &= check("90005 回推主卡新星级",
                    pushed.get(1, {}).get("advance") == before + 1,
                    f"pb={pushed.get(1)}")
    ok_all &= check("主卡进阶后仍上阵且仍被保护",
                    _lock(hs, 1, 8) == 1
                    and ("11:1" in deploys_of() or "1:1" in deploys_of()),
                    f"deploys={deploys_of()}")
    ok_all &= check("材料 34 已消耗", 34 not in hs)

    # 7) 上阵/被保护的卡不会被当材料；重复材料去重，按实际可用张数加星
    r, _ = c.json_cmd(83, "[35,[1,36,36]]")
    hs = save_heroes()
    ok_all &= check("上阵卡被过滤、重复材料去重",
                    r is not None and '"result":1' in r.replace(" ", "")
                    and _col(hs, 35, 3) == 1 and 36 not in hs and 1 in hs,
                    f"reply={r} 35.advance={_col(hs, 35, 3)} 剩余={sorted(hs)}")
    c.json_cmd(82, "[2,true]")
    r, _ = c.json_cmd(83, "[35,[2]]")
    hs = save_heroes()
    ok_all &= check("被保护卡不会被当材料",
                    r is not None and '"result":0' in r.replace(" ", "") and 2 in hs,
                    f"reply={r}")

    # 8) 兵站 40 的等级决定 army_max，统帅厅 42 决定 army_pos_front。
    #    DB_build_cost: 4001..4005 -> "401,1;".."401,5;"，
    #                  4201..4205 -> "421,1;".."421,5;"。
    #    客户端设施面板读 Tb_build[cityId*100+40].level，主城编队读
    #    Tb_build_effect_city.army_max，二者必须同源，不能再拿市政厅 10 硬凑。
    WID = 290 * 10000 + 290

    def eff():
        return c.last_tables.get("Tb_build_effect_city", {})

    def result_ok(r):
        return r is not None and '"result":1' in r.replace(" ", "")

    def result_no(r):
        return r is not None and '"result":0' in r.replace(" ", "")

    def build_change(bid, cmd=14):
        """升级/降级现在进队列；旧用例要即时等级，就用 cmd 19 立即完成。"""
        c.json_cmd(cmd, f"[{WID * 100 + bid}]")
        c.json_cmd(19, f"[{WID * 100 + bid}]")

    c.json_cmd(90003, "{}")
    ok_all &= check("兵站 1 级 -> army_max=1", eff().get("army_max") == 1, str(eff()))
    ok_all &= check("统帅厅 1 级 -> army_pos_front=1",
                    eff().get("army_pos_front") == 1, str(eff()))
    ok_all &= check("设施面板兵站 level=1 与 army_max 同源",
                    c.build_levels.get(40) == 1, str(c.build_levels))
    ok_all &= check("设施行含 Tb_user_city / Tb_build / Tb_build_effect_city",
                    all(t in c.last_tables for t in
                        ("Tb_user_city", "Tb_build", "Tb_build_effect_city")),
                    str(sorted(c.last_tables)))

    # 兵站 1 级：第 1 队后/中/前都能上，第 2 队与换将到未解锁队伍应被拒
    for uid, pos in ((33, 1), (35, 2), (2, 3)):
        r, _ = c.json_cmd(30, f"[{WID},{uid},{WID * 10 + 1},{pos}]")
        ok_all &= check(f"兵站1级 第1队阵位{pos} 上阵 uid={uid}", result_ok(r), str(r))
    a1 = c.last_armies.get(WID * 10 + 1, {})
    ok_all &= check("第1队 后/中/前 三阵位全部写入",
                    a1.get("base") == 33 and a1.get("middle") == 35 and a1.get("front") == 2,
                    f"row={a1}")
    r, _ = c.json_cmd(30, f"[{WID},32,{WID * 10 + 2},1]")
    ok_all &= check("兵站1级 第2队上阵被拒绝", result_no(r), str(r))
    r, _ = c.json_cmd(32, f"[{WID},1,1,2,1]")
    ok_all &= check("兵站1级 换将到未解锁队伍被拒绝", result_no(r), str(r))

    # 客户端真实升级格式是单参数 [build_id_u]（旧实现取第 2 参，按钮空转）
    for _ in range(4):
        build_change(40)
    ok_all &= check("升级按钮 [build_id_u] 把兵站升到 5 级",
                    c.build_levels.get(40) == 5, str(c.build_levels))
    ok_all &= check("兵站 5 级 -> army_max=5", eff().get("army_max") == 5, str(eff()))
    for _ in range(4):
        build_change(42)
    ok_all &= check("统帅厅 5 级 -> army_pos_front=5",
                    eff().get("army_pos_front") == 5, str(eff()))

    # 5 队 × 3 阵位恢复可用
    for uid, pos in ((33, 1), (35, 2), (2, 3)):
        r, _ = c.json_cmd(30, f"[{WID},{uid},{WID * 10 + 2},{pos}]")
        ok_all &= check(f"兵站5级 第2队阵位{pos} 上阵 uid={uid}", result_ok(r), str(r))
    a2 = c.last_armies.get(WID * 10 + 2, {})
    ok_all &= check("第2队 后/中/前 三阵位全部写入",
                    a2.get("base") == 33 and a2.get("middle") == 35 and a2.get("front") == 2,
                    f"row={a2}")
    r, _ = c.json_cmd(30, f"[{WID},32,{WID * 10 + 5},3]")
    ok_all &= check("第5队前排可上阵",
                    result_ok(r) and c.last_armies.get(WID * 10 + 5, {}).get("front") == 32,
                    str(c.last_armies.get(WID * 10 + 5)))

    # 下阵：按 heroUid 摘除
    r, _ = c.json_cmd(31, f"[{WID},33,0]")
    ok_all &= check("cmd 31 下阵成功", result_ok(r), str(r))

    # 心跳不会覆盖回静态夹具
    c.json_cmd(90003, "{}")
    ok_all &= check("心跳重推仍是动态 army_max=5", eff().get("army_max") == 5, str(eff()))

    # 给第 1 队留一张专属卡，验证降级只撤越界队伍、不误撤已解锁队伍
    r, _ = c.json_cmd(30, f"[{WID},1,{WID * 10 + 1},1]")
    ok_all &= check("降级前第1队后排上阵 uid=1", result_ok(r), str(r))

    # 降级兵站 -> 越界队伍自动撤军，卡片回卡库（不删除武将）
    for _ in range(4):
        build_change(40, 15)
    ok_all &= check("兵站降回 1 级 -> army_max=1", eff().get("army_max") == 1, str(eff()))
    dep = deploys_of()
    ok_all &= check("越界队伍撤军且第1队保留、卡片不丢",
                    any(s == "11:1" for s in dep.split(";") if s)
                    and all(int(s.split(":")[0]) // 10 == 1 for s in dep.split(";") if s)
                    and all(u in save_heroes() for u in (2, 32, 33, 35)),
                    f"deploys={dep}")
    ok_all &= check("90005 保留第1队、清空越界队伍",
                    c.last_armies.get(WID * 10 + 1, {}).get("base", 0) == 1
                    and all(c.last_armies.get(WID * 10 + t, {}).get("base", 0) == 0
                            for t in (2, 5)),
                    f"rows={ {k: v for k, v in c.last_armies.items()} }")

    BUILDS = os.path.join(os.path.dirname(CHARS), "builds.txt")
    bt = open(BUILDS, encoding="utf-8").read() if os.path.exists(BUILDS) else ""
    ok_all &= check("兵站等级持久化到 builds.txt", "40:1" in bt, bt[:120])

    # 9) 卡片下阵的真实协议是 [cityWid, armyId, pos]。旧实现拿 pos 去匹配
    #    英雄 uid，玩家只要有 uid=1/2/3 的武将就会撤错卡（时灵时不灵）。
    for uid, pos in ((2, 1), (35, 2), (33, 3)):
        c.json_cmd(30, f"[{WID},{uid},{WID * 10 + 1},{pos}]")
    dep_before = deploys_of()
    ok_all &= check("下阵前第1队三阵位就绪",
                    all(s in dep_before for s in ("11:2", "12:35", "13:33")),
                    f"deploys={dep_before}")
    r, _ = c.json_cmd(31, f"[{WID},{WID * 10 + 1},2]")
    dep_after = deploys_of()
    ok_all &= check("下阵中排(armyId,pos=2) 回包成功", result_ok(r), str(r))
    ok_all &= check("只撤中排 uid=35，不误撤 uid=2 的卡",
                    "12:35" not in dep_after and "11:2" in dep_after
                    and "13:33" in dep_after,
                    f"deploys={dep_after}")
    ok_all &= check("90005 第1队中排已空",
                    c.last_armies.get(WID * 10 + 1, {}).get("middle", 0) in (0, None),
                    str(c.last_armies.get(WID * 10 + 1)))

    # 10) 设施升级倒计时：cmd 14 只入队，end_time 到期才结算等级与效果。
    #     隔离实例需用 STARDUST_BUILD_SECS=3 启动，服务端 500ms 定时器主动推。
    now = int(time.time())
    r, _ = c.json_cmd(14, f"[{WID * 100 + 40}]")
    row = c.build_rows.get(40, {})
    city = c.last_tables.get("Tb_user_city", {})
    ok_all &= check("升级请求回包成功", result_ok(r), str(r))
    ok_all &= check("Tb_build.state=1（升级中）", row.get("state") == 1, str(row))
    ok_all &= check("Tb_build.end_time 是未来 unix 秒",
                    int(row.get("end_time", 0)) > now, str(row))
    ok_all &= check("倒计时期间等级不变、army_max 不提前解锁",
                    row.get("level") == 1 and eff().get("army_max") == 1,
                    f"level={row.get('level')} eff={eff()}")
    ok_all &= check("Tb_user_city 进入 building 状态",
                    city.get("state") == 1 and city.get("building") == 40, str(city))
    r2, _ = c.json_cmd(14, f"[{WID * 100 + 42}]")
    ok_all &= check("队列忙时重复升级被拒绝", result_no(r2), str(r2))
    r3, _ = c.json_cmd(16, f"[{WID * 100 + 40}]")
    ok_all &= check("cmd 16 取消：state 归 0、等级不变",
                    result_ok(r3) and c.build_rows.get(40, {}).get("state") == 0
                    and c.build_rows.get(40, {}).get("level") == 1,
                    str(c.build_rows.get(40)))

    c.json_cmd(14, f"[{WID * 100 + 40}]")
    c.wait_pushes(4.5)
    row2 = c.build_rows.get(40, {})
    ok_all &= check("倒计时到期自动结算：state=0 / level=2 / army_max=2",
                    row2.get("state") == 0 and row2.get("level") == 2
                    and eff().get("army_max") == 2,
                    f"row={row2} eff={eff()}")
    q = os.path.join(os.path.dirname(CHARS), "build_queue.txt")
    qt = open(q, encoding="utf-8").read() if os.path.exists(q) else ""
    ok_all &= check("队列到期后已从 build_queue.txt 清空",
                    ACCOUNT not in qt, qt[:120])
    c.json_cmd(14, f"[{WID * 100 + 40}]")
    r4, _ = c.json_cmd(19, f"[{WID * 100 + 40}]")
    ok_all &= check("cmd 19 立即完成把兵站升到 3 级",
                    result_ok(r4) and c.build_rows.get(40, {}).get("level") == 3,
                    str(c.build_rows.get(40)))

    # 11) 拖拽调整位置（cmd 32）真实协议回归。
    #     客户端 ArmyOperationUtil.requestSwitchHero 发的是
    #       [cityWid, armyIdB, posB, armyIdA, posA]，armyId=cityWid*10+队伍号。
    #     旧服务端把 armyId 当队伍号 1..5 校验，所有拖拽都回 result:0。
    def dep_set():
        return {s for s in deploys_of().split(";") if s}

    # 第 8 节把统帅厅升到 5 级了，这里降回 1 级，前排锁定用例才有意义。
    for _ in range(4):
        build_change(42, 15)
    ok_all &= check("统帅厅降回 1 级 -> army_pos_front=1",
                    eff().get("army_pos_front") == 1, str(eff()))
    aid = lambda team: WID * 10 + team
    c.json_cmd(30, f"[{WID},2,{aid(1)},1]")
    c.json_cmd(30, f"[{WID},33,{aid(1)},3]")
    c.json_cmd(31, f"[{WID},{aid(1)},2]")  # 清掉中排，保证 12 是空位
    ok_all &= check("拖拽前阵型就绪 (11:2 / 13:33 / 12 空)",
                    {"11:2", "13:33"} <= dep_set() and not any(s.startswith("12:") for s in dep_set()),
                    str(dep_set()))

    # 同队后排 -> 中排空位（移动）
    r, hs = c.json_cmd(32, f"[{WID},{aid(1)},2,{aid(1)},1]")
    ok_all &= check("真实格式 cmd32 同队拖到空位回包成功", result_ok(r), str(r))
    ok_all &= check("同队拖到空位后 uid=2 落在 12、11 清空",
                    "12:2" in dep_set() and "11:2" not in dep_set(),
                    str(dep_set()))
    a1 = c.last_armies.get(aid(1), {})
    ok_all &= check("90005 AttrArmy 同步刷新 后/中/前",
                    a1.get("base", 0) == 0 and a1.get("middle", 0) == 2
                    and a1.get("front", 0) == 33,
                    str(a1))
    ok_all &= check("AttrHero.armyId 为 cityWid*10+队伍号（拖拽界面会重画）",
                    hs.get(2, {}).get("armyId", 0) // 10 == WID,
                    str(hs.get(2)))

    # 跨队互换：第 2 队后排先放 uid=35，再与第 1 队中排的 uid=2 交换
    c.json_cmd(30, f"[{WID},35,{aid(2)},1]")
    r, _ = c.json_cmd(32, f"[{WID},{aid(2)},1,{aid(1)},2]")
    ok_all &= check("真实格式 cmd32 跨队换将回包成功", result_ok(r), str(r))
    ok_all &= check("跨队互换后 21:2 / 12:35",
                    "21:2" in dep_set() and "12:35" in dep_set()
                    and "12:2" not in dep_set() and "21:35" not in dep_set(),
                    str(dep_set()))
    ok_all &= check("90005 两支队伍行同时更新",
                    c.last_armies.get(aid(1), {}).get("middle", 0) == 35
                    and c.last_armies.get(aid(2), {}).get("base", 0) == 2,
                    str({k: c.last_armies.get(k) for k in (aid(1), aid(2))}))

    r, _ = c.json_cmd(32, f"[{WID},{aid(9)},1,{aid(1)},1]")
    ok_all &= check("拖到未解锁队伍仍被拒绝", result_no(r), str(r))
    r, _ = c.json_cmd(32, f"[{WID},{aid(2)},3,{aid(1)},1]")
    ok_all &= check("统帅厅1级 第2队前排仍被拒绝", result_no(r), str(r))
    r, _ = c.json_cmd(32, f"[{WID},2,1,1,2]")
    ok_all &= check("旧自测的裸队伍号格式仍兼容", result_ok(r), str(r))

    # 12) 地块守军 + 地块资源加成。
    #     cmd 21 = [x,y] -> 13 元数组；cmd 22 = [landId] -> [当前守军数]。
    #     AttrUserRes.<R>FieldAdd = 所有领地的 DB_res_output 之和。
    c.json_cmd(90003, "{}")
    land_rows = {int(d["wid"]): d for d in c.table_rows.get("Tb_sys_world_res", [])
                 if "wid" in d and "land_level" in d}
    ok_all &= check("每块领地都推了 Tb_sys_world_res 明细行",
                    len(land_rows) == 4 and set(land_rows) == {1490918, 1470918, 1460918, 1500915},
                    str(sorted(land_rows)))
    # 守军 = 原版队伍池（Lv7 该 wid 首军选中 3 卡）× 每卡 7000，按客户端
    # DB_army_count 部署 2 支军队（面板「守军强度 Lv.7 x2」）→ 满编 42000。
    ok_all &= check("Lv7 铁矿地：守军满编 42000（2 军 x 3 卡 x 7000）/ 铁+1600",
                    land_rows.get(1490918, {}).get("land_level") == 7
                    and land_rows.get(1490918, {}).get("garrison_hp") == 42000
                    and land_rows.get(1490918, {}).get("iron_add") == 1600,
                    str(land_rows.get(1490918)))
    ok_all &= check("Lv6 粮田：粮+1550；Lv5 石料地：石+1200",
                    land_rows.get(1470918, {}).get("food_add") == 1550
                    and land_rows.get(1460918, {}).get("stone_add") == 1200,
                    f"{land_rows.get(1470918)} / {land_rows.get(1460918)}")
    ok_all &= check("Lv1 地同时产木/铁/石各 45",
                    all(land_rows.get(1500915, {}).get(k) == 45
                        for k in ("wood_add", "iron_add", "stone_add")),
                    str(land_rows.get(1500915)))

    res = c.last_res
    ok_all &= check("AttrUserRes 四项 FieldAdd = 领地逐块累加",
                    [res.get(40), res.get(31), res.get(15), res.get(6)] == EXPECT_FIELD,
                    f"FieldAdd={[res.get(40), res.get(31), res.get(15), res.get(6)]} expect={EXPECT_FIELD}")
    ok_all &= check("AttrUserRes 总产量 = RES_ADD_INIT(150) + FieldAdd",
                    [res.get(36), res.get(27), res.get(11), res.get(2)]
                    == [150 + v for v in EXPECT_FIELD],
                    f"Add={[res.get(36), res.get(27), res.get(11), res.get(2)]}")

    # cmd 21/22：未占领的 Lv1 地与 Lv3 地守军数不同，已占领地守军归零。
    r, _ = c.json_cmd(21, "[148,915]")
    try:
        info = json.loads(r)
    except Exception:
        info = None
    ok_all &= check("cmd21 回包是 13 元位置数组（原来只有 {result:0}）",
                    isinstance(info, list) and len(info) == 13, str(r))
    ok_all &= check("cmd21 未占领 Lv1 地：无主 / 守军 100/100",
                    info and info[1] == "" and info[10] == 100 and info[11] == 100,
                    str(info))
    r, _ = c.json_cmd(21, "[149,918]")
    info2 = json.loads(r)
    ok_all &= check("cmd21 已占领 Lv7 地：归属玩家 / 守军 0/42000",
                    info2[1] == "测试" and info2[10] == 0 and info2[11] == 42000,
                    str(info2))
    r, _ = c.json_cmd(22, "[1480915]")
    ok_all &= check("cmd22 未占领 Lv1 地守军 100", json.loads(r) == [100], str(r))
    r, _ = c.json_cmd(22, "[1490915]")
    ok_all &= check("cmd22 未占领 Lv3 地守军 1800（随地块等级变化）",
                    json.loads(r) == [1800], str(r))
    r, _ = c.json_cmd(22, "[1490918]")
    ok_all &= check("cmd22 已占领地守军归零", json.loads(r) == [0], str(r))

    reports = {int(d["wid"]): d for d in c.table_rows.get("Tb_battle_report_attack", [])
               if "wid" in d}
    d7 = reports.get(1490918, {})
    ok_all &= check("战报守军=第 1 波军队快照（Lv7 单军 3 卡 x 7000=21000 / 等级 36）",
                    d7.get("defendBaseLevel") == 36 and d7.get("defendHp") == 21000
                    and d7.get("defendBaseHeroId", 0) > 0,
                    str({k: d7.get(k) for k in
                         ("defendBaseHeroId", "defendBaseLevel", "defendHp", "defendName")}))
    # 三处显示守军必须是同一个数：cmd21 当前值、cmd22 民兵数、
    # 逐块明细 garrison_hp = 满编守军（每卡 x 全部军队卡数）；
    # 战报 defendHp 是波次快照 = 单支军队（多军地块逐波各一条战报）。
    r, _ = c.json_cmd(21, "[141,910]")  # 未占领的高等级地，见下面 cmd22 同 wid
    g21 = json.loads(r)
    r, _ = c.json_cmd(22, "[1410910]")
    g22 = json.loads(r)
    g7 = land_rows.get(1490918, {}).get("garrison_hp")
    # 1410910 是未占领 Lv6 地(2 军 x 3 卡 x 5500=33000)，1490918 是已占领
    # Lv7 地(满编 42000)；战报快照=单军 21000。
    ok_all &= check("守军同源：cmd21当前=cmd22=逐块明细；战报defendHp=单军快照",
                    g21[10] == g22[0] == 33000
                    and g21[11] == 33000
                    and d7.get("defendHp") == 21000
                    and g7 == 42000,
                    f"Lv6地 cmd21={g21[10]}/{g21[11]} cmd22={g22[0]} | Lv7地 战报={d7.get('defendHp')} 明细={g7}")

    # 13) 放弃领地：按钮显示条件 + cmd 56 协议 + 资源加成/世界视图同步。
    # TerrainMessageUI.isOwnExpandProper 读 Tb_world_city.belong_city，
    # 指向主城且 Tb_user_city[主城] 存在时会直接隐藏「放弃」按钮。
    wc_rows = [d for d in c.table_rows.get("Tb_world_city", [])
               if d.get("wid") in (1490918, 1470918, 1460918, 1500915)]
    ok_all &= check("逐块 Tb_world_city.belong_city=0（放弃按钮不再被隐藏）",
                    len(wc_rows) >= 4
                    and {d.get("wid") for d in wc_rows} == {1490918, 1470918, 1460918, 1500915}
                    and all(d.get("belong_city") == 0 for d in wc_rows),
                    f"行数={len(wc_rows)} 全部 belong_city=0={all(d.get('belong_city') == 0 for d in wc_rows)}")

    # 主城新手保护区：ConfigData.PROTECT_TIME_BORN(48h) 由服务端算好，
    # 2008 主城行第 6 字段与 Tb_world_city.protect_end_time 必须同源，
    # MapSelect_Top 的 truceItem 靠它显示「保护区剩余时间」。
    def last_wc(wid):
        rows = [d for d in c.table_rows.get("Tb_world_city", []) if d.get("wid") == wid]
        return rows[-1] if rows else {}

    # 2008 的 packet[2] 是「扁平」数组：TerrainData.receiveData 按 stride=11
    # 逐行读取（x,y,city_type,userId,name,belong_city,protect,guard,...）。
    wv = json.loads(c.world_views[-1]) if c.world_views else None
    flat = wv[2] if wv and len(wv) > 2 else []
    city_row = flat[0:11] if len(flat) >= 11 else None
    ok_all &= check("主城 2008 行带新手保护区到期时间（第 6 字段 > now）",
                    city_row is not None and city_row[2] == 1
                    and int(city_row[6]) > int(time.time()),
                    str(city_row))
    ok_all &= check("主城 Tb_world_city.protect_end_time 与 2008 第 6 字段一致",
                    city_row is not None
                    and int(last_wc(WID).get("protect_end_time", -1)) == int(city_row[6]),
                    f"row={last_wc(WID).get('protect_end_time')} json={city_row[6] if city_row else None}")

    c.world_views.clear()
    c.remove_rows.clear()
    r, _ = c.json_cmd(308, "[1490918]")
    ok_all &= check("cmd308 对未开始放弃的地块也回成功（客户端只关确认层）",
                    result_ok(r), str(r))

    now = int(time.time())
    r, _ = c.json_cmd(56, "[1490918]", wait=0.9)
    row = last_wc(1490918)
    ok_all &= check("cmd56 开始放弃：回包成功、地块仍在世界视图里",
                    result_ok(r) and bool(c.world_views) and "149,918" in c.world_views[-1],
                    f"reply={r} views={len(c.world_views)}")
    ok_all &= check("放弃中 Tb_world_city.state=2(removing) 且 end_time 在未来",
                    row.get("state") == 2 and int(row.get("end_time", 0)) > now, str(row))
    ok_all &= check("新手期放弃耗时 5 分钟（0 < end_time-now <= 300）",
                    0 < int(row.get("end_time", 0)) - now <= 300,
                    f"余 {int(row.get('end_time', 0)) - now}s")
    r, _ = c.json_cmd(56, "[1490918]")
    row2 = last_wc(1490918)
    ok_all &= check("重复点击放弃不重置倒计时",
                    result_ok(r) and row2.get("end_time") == row.get("end_time"),
                    f"{row.get('end_time')} -> {row2.get('end_time')}")
    r, _ = c.json_cmd(308, "[1490918]", wait=0.8)
    row3 = last_wc(1490918)
    ok_all &= check("cmd308 取消放弃：state 归 0、end_time 归 0",
                    result_ok(r) and row3.get("state") == 0
                    and int(row3.get("end_time", 0)) == 0, str(row3))

    # 到期结算：隔离实例要带 STARDUST_DROP_SECS=3 启动，等 4 秒再发心跳。
    c.world_views.clear()
    c.remove_rows.clear()
    r, _ = c.json_cmd(56, "[1490918]")
    time.sleep(4)
    c.json_cmd(90003, "{}")
    ok_all &= check("倒计时到期后地块从世界视图消失",
                    bool(c.world_views) and "149,918" not in c.world_views[-1],
                    f"views={len(c.world_views)} tail={c.world_views[-1][-160:] if c.world_views else ''}")
    ok_all &= check("到期后推 REMOVE 行删掉逐块表行（战报是历史记录，不删不重排）",
                    any(row[1] == "Tb_world_city" and row[2] == 1490918 for row in c.remove_rows)
                    and any(row[1] == "Tb_sys_world_res" and row[2] == 1490918 for row in c.remove_rows)
                    and not any(row[1] == "Tb_battle_report_attack" for row in c.remove_rows),
                    str(c.remove_rows[:6]))
    # 放弃后心跳重推战报行，被放弃地块的历史战报仍保留（battleId 递增不重排）。
    reports_after = {int(d["wid"]): d for d in c.table_rows.get("Tb_battle_report_attack", [])
                     if "wid" in d}
    ok_all &= check("放弃后历史战报保留（被放弃地块战报仍在列表）",
                    1490918 in reports_after,
                    str(sorted(reports_after)))
    r, _ = c.json_cmd(33, "[]")
    res2 = c.last_res
    ok_all &= check("放弃生效后金属加成从 1645 降到 45",
                    [res2.get(40), res2.get(31), res2.get(15), res2.get(6)] == [45, 1245, 45, 1550],
                    f"FieldAdd={[res2.get(40), res2.get(31), res2.get(15), res2.get(6)]}")
    r, _ = c.json_cmd(21, "[149,918]")
    info3 = json.loads(r)
    ok_all &= check("放弃后该地重新变回无主且守军满编",
                    info3[1] == "" and info3[10] == 42000, str(info3))
    r, _ = c.json_cmd(56, "[1490918]")
    ok_all &= check("对已放弃的地块再发 cmd56 返回 result=0", result_no(r), str(r))

    c.s.close()
    print("\n== 全部通过 ==" if ok_all else "\n== 存在失败项 ==")
    return 0 if ok_all else 1


def _col(hs, uid, idx):
    with open(CHARS, encoding="utf-8") as f:
        for line in f:
            p = line.rstrip("\n").split("\t")
            if p[0] == ACCOUNT:
                for e in p[10].split(";"):
                    parts = e.split(":")
                    if parts and parts[0] == str(uid):
                        return int(parts[idx])
    return -1


def _lock(hs, uid, idx):
    return _col(hs, uid, idx)


if __name__ == "__main__":
    sys.exit(main())
