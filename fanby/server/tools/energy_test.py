"""回归：卡牌体力（AttrHero.energy / AttrUser.regTime）。

需求（用户原话）：
  1) 出征必须消耗卡牌体力；
  2) 新手区：出征一次、每张出战卡 -10；
  3) 新手区过后：出征一次、每张出战卡 -20；
  4) 出征中途撤回：-10；
  5) 卡牌体力上限 150。

体力单位是「万分之一体力」（客户端显示 floor(energy)/10000），
所以 150 = 1_500_000，10 = 100_000，20 = 200_000。

跑法（需先起一个隔离实例，端口 19100，见 fix_1114_test.py 头部）：
    python server/tools/energy_test.py 19100

脚本会重写隔离实例的 characters.txt / newbie.txt，不碰正式存档。
"""
import json
import os
import struct
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fix_1114_test as base  # noqa: E402

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 19100
ENERGY_MAX = 1_500_000
COST_NEWBIE = 100_000
COST_MOVE = 200_000
COST_RETREAT = 100_000
NEWBIE_SECS = 43_200

CITY_WID = 290 * 10000 + 290
ARMY_ID = CITY_WID * 10 + 1
WID = 1450915
# 三张卡放在第 1 队：后/中/前 = 11/12/13 号槽位。
TEAM_HEROES = [1, 21, 29]
DEPLOYS = "11:1;12:21;13:29"


def write_save(deploys=DEPLOYS, born=None):
    """按 fix_1114_test.seed_save 的格式重写存档，但自定义布阵与出生时间。"""
    if born is None:
        born = int(time.time())
    write_save.last_born = born
    h = lambda uid, hid, lvl, adv=0: (  # noqa: E731
        f"{uid}:{hid}:{lvl}:{adv}:1:200001,1|:0:0:0:0:0:0:0:0"
    )
    heroes = ";".join([h(1, 100003, 5), h(21, 100004, 1), h(29, 100005, 1),
                       h(2, 100006, 1, 9), h(31, 100007, 1), h(32, 100008, 1),
                       h(33, 100009, 1), h(34, 100010, 1), h(35, 100011, 1),
                       h(36, 100012, 1)])
    cols = [base.ACCOUNT, "10001", "测试", "1", "290", "290", "15", "1",
            base.LANDS, deploys, heroes, "0", "0", "1200", ""]
    os.makedirs(os.path.dirname(base.CHARS), exist_ok=True)
    with open(base.CHARS, "w", encoding="utf-8") as f:
        f.write("\t".join(cols) + "\n")
    with open(os.path.join(os.path.dirname(base.CHARS), "newbie.txt"),
              "w", encoding="utf-8") as f:
        f.write(f"{base.ACCOUNT}\t{born}\n")


def user_row_from_pb(pb):
    """90005 的 AttrUpdateList 里取 AttrUser {字段号: 值}（含 regTime=27）。"""
    out = {}
    try:
        raw = base.snappy_uncompress(pb)
    except Exception:
        return out
    for f, w, sub in base.fields(raw):
        if f != 1 or w != 2:
            continue
        name, payload = None, None
        for a, aw, av in base.fields(sub):
            if a == 1 and aw == 2:
                name = av.decode("utf-8", "replace")
            elif a == 6 and aw == 2:
                payload = av
        if name != "AttrUser" or payload is None:
            continue
        for a, aw, av in base.fields(payload):
            if aw == 0:
                out[a] = av
    return out


def army_state_from_pb(pb):
    """90005 的 AttrUpdateList 里取 {armyId: state}（AttrArmy field 18）。"""
    out = {}
    try:
        raw = base.snappy_uncompress(pb)
    except Exception:
        return out
    for f, w, sub in base.fields(raw):
        if f != 1 or w != 2:
            continue
        name, payload = None, None
        for a, aw, av in base.fields(sub):
            if a == 1 and aw == 2:
                name = av.decode("utf-8", "replace")
            elif a == 4 and aw == 2:
                payload = av
        if name != "AttrArmy" or payload is None:
            continue
        aid = state = None
        for a, aw, av in base.fields(payload):
            if aw == 0 and a == 4:
                aid = av
            elif aw == 0 and a == 18:
                state = av
        if aid is not None:
            out[aid] = state
    return out


def hero_energy_from_pb(pb):
    """90005 的 AttrUpdateList 里取 {heroUid: energy}（AttrHero field 10）。"""
    out = {}
    try:
        raw = base.snappy_uncompress(pb)
    except Exception:
        return out
    for f, w, sub in base.fields(raw):
        if f != 1 or w != 2:
            continue
        name, payload = None, None
        for a, aw, av in base.fields(sub):
            if a == 1 and aw == 2:
                name = av.decode("utf-8", "replace")
            elif a == 5 and aw == 2:
                payload = av
        if name != "AttrHero" or payload is None:
            continue
        uid = energy = None
        for a, aw, av in base.fields(payload):
            if aw == 0 and a == 1:
                uid = av
            elif aw == 0 and a == 10:
                energy = av
        if uid is not None:
            out[uid] = energy
    return out


def hero_energy_add_from_pb(pb):
    """AttrHero field 11 = energyAdd（客户端每秒恢复量）。

    这个值必须恒为 0：客户端 getHeroEnergy 会按
    (serverTime - energyTime) * energyAdd 把体力「回满」，非 0 时
    出征扣掉的体力几十秒就补回来，表现为「体力没有任何减少」。
    """
    out = {}
    try:
        raw = base.snappy_uncompress(pb)
    except Exception:
        return out
    for f, w, sub in base.fields(raw):
        if f != 1 or w != 2:
            continue
        name, payload = None, None
        for a, aw, av in base.fields(sub):
            if a == 1 and aw == 2:
                name = av.decode("utf-8", "replace")
            elif a == 5 and aw == 2:
                payload = av
        if name != "AttrHero" or payload is None:
            continue
        uid = add = None
        for a, aw, av in base.fields(payload):
            if aw == 0 and a == 1:
                uid = av
            elif aw == 0 and a == 11:
                add = av
        if uid is not None:
            out[uid] = add
    return out


class C(base.C):
    def refresh(self, cmd_id=82, js="[1,true]"):
        """发一个会触发 90005 attr refresh 的命令，顺便把 pb 里的
        AttrHero/AttrUser 都解析出来（base.C.consume 只留了少数字段）。"""
        b = js.encode()
        self.send(505, struct.pack("<II", cmd_id, len(b)) + b)
        heroes, user, armies = {}, {}, {}
        self.last_energy_add = {}
        for pid, body in self.drain(0.8):
            if pid != 3:
                continue
            g = base.gc_json(body)
            if not g:
                continue
            cid, _, pb = g
            if cid != 90005 or not pb:
                continue
            heroes.update(hero_energy_from_pb(pb))
            self.last_energy_add.update(hero_energy_add_from_pb(pb))
            armies.update(army_state_from_pb(pb))
            u = user_row_from_pb(pb)
            if u:
                user = u
        self.armies.update(armies)
        return heroes, user


def login():
    c = C()
    info = json.dumps(
        [0, base.ACCOUNT, ["zh-test"], 1, "0.2.30.7740", "", "android", "cn", "zh"]
    ).encode()
    c.send(450, bytes([len(info)]) + info)
    c.drain(0.6)
    c.send(501, b"")
    c.drain(0.8)
    return c


def saved_energy():
    """直接读存档第 21 列（energy），验证落盘。"""
    with open(base.CHARS, encoding="utf-8") as f:
        for line in f:
            p = line.rstrip("\n").split("\t")
            if p[0] == base.ACCOUNT:
                return {int(e.split(":")[0]): e.split(":")[20]
                        for e in p[10].split(";") if len(e.split(":")) > 20}
    return {}


def main():
    ok_all = True

    def check(label, cond, detail=""):
        nonlocal ok_all
        ok_all = ok_all and cond
        print(("PASS  " if cond else "FAIL  ") + label + ("  " + detail if detail else ""))

    # ---- 场景 A：新手区（born = now）-------------------------------------
    write_save(born=int(time.time()))
    c = login()
    heroes, user = c.refresh()
    print("login energy:", {k: heroes.get(k) for k in TEAM_HEROES},
          "regTime:", user.get(27))
    check("登录后每张卡体力 = 150（1_500_000）",
          all(heroes.get(u) == ENERGY_MAX for u in TEAM_HEROES),
          str({u: heroes.get(u) for u in TEAM_HEROES}))
    check("AttrHero.energy 字段 10 已下发", all(u in heroes for u in TEAM_HEROES))
    # energyAdd 非 0 会让客户端按秒回血，出征扣的体力几十秒就补回来
    check("AttrHero.energyAdd(11) 恒为 0（否则客户端会自动回满）",
          all(c.last_energy_add.get(u) == 0 for u in TEAM_HEROES),
          str({u: c.last_energy_add.get(u) for u in TEAM_HEROES}))
    check("AttrUser.regTime(27) 已下发且 = 出生时间",
          user.get(27) == write_save.last_born,
          f"regTime={user.get(27)} born={write_save.last_born}")

    # 出征：新手区每卡 -10
    c.json_cmd(6, json.dumps([WID, ARMY_ID]), wait=0.5)
    heroes, _ = c.refresh()
    check("新手区出征后每卡 -10（1_400_000）",
          all(heroes.get(u) == ENERGY_MAX - COST_NEWBIE for u in TEAM_HEROES),
          str({u: heroes.get(u) for u in TEAM_HEROES}))
    check("出征体力已落盘", all(saved_energy().get(u) == str(ENERGY_MAX - COST_NEWBIE)
                              for u in TEAM_HEROES), str(saved_energy()))

    # 中途撤回：每卡 -10
    c.json_cmd(63, json.dumps([ARMY_ID]), wait=0.5)
    heroes, _ = c.refresh()
    check("中途撤回后每卡再 -10（1_300_000）",
          all(heroes.get(u) == ENERGY_MAX - COST_NEWBIE - COST_RETREAT
              for u in TEAM_HEROES),
          str({u: heroes.get(u) for u in TEAM_HEROES}))
    # 撤回后部队应归位（state=0）
    check("撤回后 AttrArmy state=0（归位）",
          c.armies.get(ARMY_ID) == 0, str(c.armies.get(ARMY_ID)))

    # 无部队在途时再撤不该扣体力
    c.json_cmd(64, json.dumps([ARMY_ID]), wait=0.5)
    heroes, _ = c.refresh()
    check("无在途部队时撤回不扣体力",
          all(heroes.get(u) == ENERGY_MAX - COST_NEWBIE - COST_RETREAT
              for u in TEAM_HEROES),
          str({u: heroes.get(u) for u in TEAM_HEROES}))
    c.s.close()

    # ---- 场景 B：新手区过后（born = now - 43201）-------------------------
    write_save(born=int(time.time()) - NEWBIE_SECS - 1)
    c = login()
    c.json_cmd(6, json.dumps([WID, ARMY_ID]), wait=0.5)
    heroes, _ = c.refresh()
    check("新手区过后出征每卡 -20（1_300_000）",
          all(heroes.get(u) == ENERGY_MAX - COST_MOVE for u in TEAM_HEROES),
          str({u: heroes.get(u) for u in TEAM_HEROES}))
    c.json_cmd(62, json.dumps([ARMY_ID]), wait=0.5)
    heroes, _ = c.refresh()
    check("新手区过后撤回仍每卡 -10（1_200_000）",
          all(heroes.get(u) == ENERGY_MAX - COST_MOVE - COST_RETREAT
              for u in TEAM_HEROES),
          str({u: heroes.get(u) for u in TEAM_HEROES}))
    c.s.close()

    # ---- 场景 C：队伍里没有卡时不扣体力 ----------------------------------
    # 注意 load() 会把旧的 1..9 号槽位迁移成 team*10+1（见 logic.rs），
    # 所以「1:1」其实落在队伍 1。这里改用一支真正空着的队伍 2。
    write_save(born=int(time.time()))
    c = login()
    before, _ = c.refresh()
    empty_army = CITY_WID * 10 + 2
    c.json_cmd(6, json.dumps([WID, empty_army]), wait=0.5)
    after, _ = c.refresh()
    check("空队伍（队伍 2）出征不扣任何卡体力",
          all(after.get(u) == before.get(u) for u in TEAM_HEROES),
          f"before={before} after={after}")
    c.s.close()

    # ---- 场景 D：体力下限 clamp 在 0 ------------------------------------
    write_save(born=int(time.time()))
    c = login()
    last = None
    for i in range(30):
        c.json_cmd(6, json.dumps([WID, ARMY_ID]), wait=0.35)
        c.json_cmd(63, json.dumps([ARMY_ID]), wait=0.35)
        heroes, _ = c.refresh()
        cur = [heroes.get(u) for u in TEAM_HEROES]
        if cur == last:
            break
        last = cur
    check("反复出征/撤回后体力停在 0，不为负",
          all(v == 0 for v in last), f"iterations={i + 1} energy={last}")
    check("0 体力落盘也不为负",
          all(int(v) >= 0 for v in saved_energy().values()), str(saved_energy()))
    c.s.close()

    print("RESULT", "PASS" if ok_all else "FAIL")
    sys.exit(0 if ok_all else 1)


if __name__ == "__main__":
    main()
