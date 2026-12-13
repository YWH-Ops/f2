"""回归：训练（演武）EXERCISE 命令族（2026-11-17 实现）。

跑法（需先起一个隔离实例，端口 19100）：
    cd server/_selftest
    STARDUST_BUILD_SECS=3 ../target_check/release/stardust-mock.exe \
        --game-port 19100 --http-port 19090 --update-port 19800 \
        --admin-port 0 --data-dir data --advertise-host 127.0.0.1
    python ../tools/exercise_test.py 19100

（--data-dir data：脚本 seed 的 characters.txt / exercise.txt 都在
 _selftest/data/ 下，与本目录 servers.txt 注册表端口 19100 一致。）

覆盖：
  1) 登录推送 Tb_user_exercise（cur_exercise_id=11 教学第 1 关）+ 16 条 land 行
  2) 825 记录目标格 -> cur_coordinate 更新
  3) 826 敌军阵容回包 [0, [...]]（heroId/level/advance_num/heroHp 字段齐全）
  4) 827 开战 -> [won, [battleId>=1000001]] + Tb_battle_report_exersice 行推送
  5) 胜利清格（land_type=3，army_id 保留供客户端 BFS 链延伸）
  6) 16 格全部打通后 reward_state=1
  7) 824 下一轮 -> cur_exercise_id 推进、地图重建
  8) 训练战报与普通战报隔离（Tb_battle_report_attack 不含 >=1000001）
  9) 存档持久化 data/exercise.txt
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
CHARS = os.path.abspath(
    os.path.join(os.path.dirname(__file__), "..", "_selftest", "data", "characters.txt")
)
EXERCISE_TXT = os.path.abspath(
    os.path.join(os.path.dirname(__file__), "..", "_selftest", "data", "exercise.txt")
)
ACCOUNT = "selftest_ex"
EX_BASE = 1000001


def mask(b):
    return bytes(c ^ KEY[i % 13] for i, c in enumerate(b))


def enc(pid, body=b""):
    h = struct.pack("<H", pid) + b"\x00\x00\x00\x00"
    h += len(body).to_bytes(3, "little") + b"\x00"
    return mask(h + body)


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
        # 所有 90005 表行按表名归档
        self.table_rows = {}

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
        reply = None
        for pid, body in pkts:
            if pid != 3:
                continue
            g = gc_json(body)
            if not g:
                continue
            cid, jtxt, pb = g
            if cid == cmd_id and reply is None:
                reply = jtxt.decode("utf-8", "replace")
            if cid == 90005 and jtxt:
                try:
                    for row in json.loads(jtxt.decode("utf-8", "replace")):
                        if isinstance(row, list) and len(row) >= 3 and isinstance(row[2], dict):
                            self.table_rows.setdefault(row[1], []).append(row[2])
                except Exception:
                    pass
        return reply

    def json_cmd(self, cmd_id, js, wait=0.7):
        b = js.encode()
        self.send(505, struct.pack("<II", cmd_id, len(b)) + b)
        return self.consume(self.drain(wait), cmd_id)


def seed_save():
    h = lambda uid, hid, lvl, adv=0: (
        f"{uid}:{hid}:{lvl}:{adv}:1:200001,1|:0:0:0:0:0:0:0:0:0:0:0:0:0:0:0:0:0"
    )
    heroes = ";".join([h(1, 100003, 10), h(2, 100004, 10), h(3, 100005, 10)])
    cols = [ACCOUNT, "10001", "训练测试", "1", "290", "290", "15", "1", "", "91:1;92:2;93:3", heroes, "0", "0", "1200", ""]
    os.makedirs(os.path.dirname(CHARS), exist_ok=True)
    with open(CHARS, "w", encoding="utf-8") as f:
        f.write("\t".join(cols) + "\n")
    # 清掉隔离实例上一轮的训练存档
    if os.path.exists(EXERCISE_TXT):
        os.remove(EXERCISE_TXT)


def last_ex_rows(c):
    return c.table_rows.get("Tb_user_exercise", [])


def last_land_rows(c):
    return c.table_rows.get("Tb_user_exercise_land", [])


def last_ex_reports(c):
    return c.table_rows.get("Tb_battle_report_exersice", [])


def last_attack_reports(c):
    return c.table_rows.get("Tb_battle_report_attack", [])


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
    c.drain(1.0)
    ok_all = True

    # 1) 登录推送训练行
    ex = last_ex_rows(c)
    lands = last_land_rows(c)
    ok_all &= check("登录推送 Tb_user_exercise 行", len(ex) >= 1, str(ex[:1]))
    ok_all &= check("初始 cur_exercise_id=11（教学第 1 关）",
                    any(r.get("cur_exercise_id") == 11 for r in ex), str(ex))
    ok_all &= check("登录推送 16 条 Tb_user_exercise_land 行", len(lands) == 16,
                    f"got {len(lands)}")
    # 教学关（kind=0）空格循环复用本关敌军池补满（客户端 getExerciseLandList
    # 的 BFS 收尾要求计数到 16，稀疏布局会让主线程死循环）；出生城格 4 的
    # 1104 是 DB 自带的第一支敌军，保留不清。
    armies = sorted(r.get("army_id") for r in lands if r.get("army_id"))
    ok_all &= check("教学第 1 关 16 格全为守军（1104/1108/1111 循环补齐）",
                    len(armies) == 16 and set(armies) == {1104, 1108, 1111},
                    str(armies))
    ok_all &= check("出生地格 id=4 是城格 land_type=2",
                    any(r.get("id") == 1000104 and r.get("land_type") == 2 for r in lands))
    ok_all &= check("land 行 id = userId*100+格号",
                    all(r.get("id") == 1000100 + i for i, r in enumerate(lands, start=1)),
                    str([r.get("id") for r in lands]))

    # 2) 825 记录目标格
    r = c.json_cmd(825, "[1104]")
    ok_all &= check("825 回 result:1", r is not None and "1" in (r or ""), str(r))
    ok_all &= check("825 后 cur_coordinate=4（landId 1104 -> 格 4）",
                    any(r.get("cur_coordinate") == 4 for r in last_ex_rows(c)))

    # 3) 826 敌军阵容
    r = c.json_cmd(826, "[1104,0]")
    ok_all &= check("826 敌军阵容回包首元素 0", r is not None and r.startswith("[0,"), str(r))
    try:
        arr = json.loads(r)[1]
        heroes = [h for h in arr[1:] if isinstance(h, dict)]
        ok_all &= check("826 敌军英雄列表非空", len(heroes) >= 1, str(arr[:2]))
        ok_all &= check("敌军英雄字段齐全（heroId/level/advance_num/heroHp）",
                        all(k in heroes[0] for k in ("heroId", "level", "advance_num", "heroHp")),
                        str(heroes[0]))
        ok_all &= check("敌军兵力取 DB_exercise_army（格 1104）",
                        any(h.get("heroHp", 0) > 0 for h in heroes),
                        str([h.get("heroHp") for h in heroes]))
    except Exception as e:
        ok_all &= check("826 敌军阵容 JSON 解析", False, f"{e} raw={r}")

    # 4) 827 开战（先上阵 3 张卡到 team 9 —— 训练阵容）
    c.json_cmd(30, "[91,1]")
    c.json_cmd(30, "[92,2]")
    c.json_cmd(30, "[93,3]")
    r = c.json_cmd(827, "[]", wait=1.0)
    ok_all &= check("827 回包 [won, [battleId]]", r is not None and r.startswith("[") and "]" in r, str(r))
    battle_id = 0
    won = 0
    try:
        won, ids = json.loads(r)
        battle_id = ids[-1]
        ok_all &= check("训练战报 battleId >= 1000001", battle_id >= EX_BASE, f"id={battle_id}")
    except Exception as e:
        ok_all &= check("827 回包 JSON 解析", False, f"{e} raw={r}")

    # 5) 训练战报行推送 + 与普通战报隔离
    rep = last_ex_reports(c)
    ok_all &= check("Tb_battle_report_exersice 行已推送", len(rep) >= 1, f"rows={len(rep)}")
    if rep:
        ok_all &= check("训练战报 read=1 userid 下发",
                        rep[-1].get("read") == 1 and rep[-1].get("attack_user_id") == 10001,
                        str({k: rep[-1].get(k) for k in ("battleId", "read", "attack_user_id")}))
    ok_all &= check("普通战报列表不含训练 battleId",
                    all(r.get("battleId", 0) < EX_BASE for r in last_attack_reports(c)),
                    str([r.get("battleId") for r in last_attack_reports(c)]))

    # 6) 胜利清格：把剩余格全部打赢（循环最多 20 次）。
    # land 行是累积推送，同一格取最后一行；army_id 胜利后保留（客户端 BFS
    # 链靠它延伸），已通关由 land_type=3 表达，筛选时排除。825 传 land 行
    # id（userId*100+格号），因为补齐后同一 army_id 会出现在多个格上。
    def alive_targets():
        latest = {}
        for r in last_land_rows(c):
            latest[r["id"]] = r
        return [(r["id"], r["army_id"]) for r in sorted(latest.values(), key=lambda x: x["id"])
                if r.get("army_id") and r.get("land_type") != 3]

    cleared = 0
    for i in range(20):
        alive = alive_targets()
        if not alive:
            break
        land_id, army_id = alive[0]
        c.json_cmd(825, f"[{land_id}]")
        c.json_cmd(826, f"[{army_id},0]")
        r = c.json_cmd(827, "[]", wait=1.0)
        try:
            won_i, ids_i = json.loads(r)
            if won_i:
                cleared += 1
        except Exception:
            pass
    ex = last_ex_rows(c)
    ok_all &= check("16 格全部打通后 reward_state=1",
                    any(r.get("exercise_reward_state") == 1 for r in ex), str(ex))

    # 7) 824 下一轮：教学第 2 关（id 12）
    r = c.json_cmd(824, "[12]")
    ok_all &= check("824 回 result:1", r is not None and "1" in (r or ""), str(r))
    ex = last_ex_rows(c)
    lands = last_land_rows(c)
    ok_all &= check("824 后 cur_exercise_id=12",
                    any(r.get("cur_exercise_id") == 12 for r in ex), str(ex))
    # 824 后重推 16 行覆盖旧状态：第 2 关非城格循环补齐为 1203/1207/1211，
    # 出生城格（land_type=2）按实现不补、army_id=0（客户端 BFS 对城格直接
    # 计入，不依赖 army_id）。
    latest = {}
    for r in last_land_rows(c):
        latest[r["id"]] = r
    rows2 = sorted(latest.values(), key=lambda x: x["id"])
    armies = [r.get("army_id") for r in rows2]
    ok_all &= check("824 后第 2 关 15 个非城格全为守军（1203/1207/1211 循环补齐）",
                    len(rows2) == 16
                    and len([a for a in armies if a]) == 15
                    and set(a for a in armies if a) == {1203, 1207, 1211},
                    str(armies))
    ok_all &= check("824 后 land 行已重推（16 格覆盖、旧第 1 关敌军清空）",
                    len(rows2) == 16 and not any(a in (1104, 1108, 1111) for a in armies),
                    str(armies))

    # 8) 训练战报回放：826 mode=1 返回我方阵容（带 heroUid）
    r = c.json_cmd(826, "[1203,1]")
    ok_all &= check("826 mode=1 回包首元素非 0（viewHeroInfo 分支）",
                    r is not None and r.startswith("[1,"), str(r))
    try:
        arr = json.loads(r)[1]
        uids = [h.get("heroUid") for h in arr[1:] if isinstance(h, dict)]
        ok_all &= check("回放英雄 heroUid 为真实上阵卡（1/2/3）",
                        set(uids) <= {1, 2, 3} and len(uids) >= 1, str(uids))
    except Exception as e:
        ok_all &= check("826 mode=1 解析", False, f"{e} raw={r}")

    # 9) 存档持久化
    ok_all &= check("exercise.txt 已落盘", os.path.exists(EXERCISE_TXT))
    if os.path.exists(EXERCISE_TXT):
        with open(EXERCISE_TXT, encoding="utf-8") as f:
            body = f.read()
        ok_all &= check("存档行含账号与 cur_id=12", "selftest_ex\t12\t" in body, body[:80])

    print("\n===", "ALL PASS" if ok_all else "HAS FAILURES", "===")
    sys.exit(0 if ok_all else 1)


if __name__ == "__main__":
    main()
