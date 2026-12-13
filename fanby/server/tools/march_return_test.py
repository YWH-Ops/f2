"""回归：占领（cmd 6）后队伍返程回城，不再原地驻守。

跑法（需先起一个隔离实例，端口 19100）：
    cd server/_selftest
    ../target/release/stardust-mock.exe \
        --game-port 19100 --http-port 19090 --update-port 19800 \
        --admin-port 0 --data-dir data/_selftest --advertise-host 127.0.0.1
    python server/tools/march_return_test.py 19100

断言（读 AttrArmy 的 armyState/resideWid/targetWid/endTime）：
  CommonData.armyState 是 0-based 枚举（commondata.dis）：
  0 normal、1 chuzhenging、2 zhuzhaing、3 yuanjuning、4 returning、
  5 zhuzhaed、6 yuanjuned、7 fighting、8 waiting。
  1. 发 cmd 6 后先推 state=1 chuzhenging（resideWid=主城, targetWid=地块）
     —— 客户端 ArmySign 取 from=resideWid, to=targetWid 画行军路线 + 到达倒计时；
  2. 行军时长（8s）过后推 state=4 returning（resideWid=主城, targetWid=地块,
     endTime 在未来）—— 客户端对 returning 自行交换（sign.from=targetWid,
     sign.to=resideWid；ArmyListContent 的 lblFrom/lblTo 同理）画回程路线 +
     返回倒计时。两阶段 wid 取值相同是刻意的：服务端若也交换，回程方向会画反；
  3. 再一个行军时长后推 state=0 且 resideWid=主城 —— 军队标消失、归位待命；
  4. 全过程不再出现 state=5 zhuzhaed（旧实现打完地就永远驻守）。
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fix_1114_test as base  # noqa: E402

MARCH_SECONDS = 8              # 与 logic.rs 的 MARCH_SECONDS 一致
WID = 1450915                  # 不在预置 4 块地里的新地块
CITY_WID = 290 * 10000 + 290   # seed_save 的出生点 (290,290)
ARMY_ID = CITY_WID * 10 + 1    # 队伍 1

FIELD_MAP = {4: "armyId", 8: "begin", 10: "end", 16: "reside",
             18: "state", 20: "target"}


def army_full_rows(pb):
    """从 90005 的 AttrUpdateList 提取 {armyId: AttrArmy 全字段}。"""
    raw = base.snappy_uncompress(pb)
    out = {}
    for f, w, sub in base.fields(raw):
        if f != 1 or w != 2:
            continue
        name, army = None, None
        for a, aw, av in base.fields(sub):
            if a == 1 and aw == 2:
                name = av.decode("utf-8", "replace")
            elif a == 4 and aw == 2:
                army = av
        if name != "AttrArmy" or army is None:
            continue
        row = {}
        for a, aw, av in base.fields(army):
            if aw == 0 and a in FIELD_MAP:
                row[FIELD_MAP[a]] = av
        if "armyId" in row:
            out[row["armyId"]] = row
    return out


def main():
    base.seed_save()
    import json
    import time
    c = base.C()
    info = json.dumps(
        [0, base.ACCOUNT, ["zh-test"], 1, "0.2.30.7740", "", "android", "cn", "zh"]
    ).encode()
    c.send(450, bytes([len(info)]) + info)
    c.drain(0.6)
    c.send(501, b"")
    c.drain(0.6)

    js = f"[{WID},{ARMY_ID}]".encode()
    c.send(505, struct.pack("<II", 6, len(js)) + js)
    t0 = time.time()

    events = []      # [(t, state, row)]
    deadline = t0 + MARCH_SECONDS * 2 + 8
    while time.time() < deadline:
        for pid, body in c.drain(0.3):
            if pid != 3:
                continue
            g = base.gc_json(body)
            if not g:
                continue
            cid, _, pb = g
            if cid != 90005 or not pb:
                continue
            row = army_full_rows(pb).get(ARMY_ID)
            if row is None:
                continue
            last = events[-1][2] if events else None
            if last is None or last.get("state") != row.get("state"):
                events.append((round(time.time() - t0, 1), row.get("state"), row))

    c.s.close()
    states = [e[1] for e in events]
    print("army row events (t, state):", [(e[0], e[1]) for e in events])

    ok = True

    def check(label, cond, detail=""):
        nonlocal ok
        ok = ok and cond
        print(("PASS  " if cond else "FAIL  ") + label + ("  " + detail if detail else ""))

    if not events:
        check("收到 cmd 6 的行军推送", False, "一条 AttrArmy 都没收到")
        sys.exit(1)

    first = events[0][2]
    check("阶段1 行军中 state=1 chuzhenging", states[0] == 1, str(first))
    check("阶段1 resideWid=主城 targetWid=地块",
          first.get("reside") == CITY_WID and first.get("target") == WID,
          f"reside={first.get('reside')} target={first.get('target')}")

    ret = next((e for e in events if e[1] == 4), None)
    check("阶段2 出现返程 state=4 returning", ret is not None, str(states))
    if ret:
        check("阶段2 出现在行军结束之后 (~>=8s)", ret[0] >= MARCH_SECONDS - 1,
              f"t={ret[0]}s")
        check("阶段2 resideWid=主城 targetWid=地块（与去程同向，客户端自行翻转）",
              ret[2].get("reside") == CITY_WID and ret[2].get("target") == WID,
              f"reside={ret[2].get('reside')} target={ret[2].get('target')}")
        # 用事件发生的时刻判断，而不是检查时的时刻：脚本要跑到阶段3 才
        # 统一断言，那时 end 早已过去，会误报。
        now = t0 + ret[0]
        check("阶段2 endTime 在未来（客户端才有返回倒计时）",
              ret[2].get("end", 0) > now - 2,
              f"end={ret[2].get('end')} now≈{int(now)}")

    home = next((e for e in events if e[1] == 0 and e[2].get("reside") == CITY_WID), None)
    check("阶段3 归位 state=0 且 resideWid=主城", home is not None, str(states))
    if home:
        check("阶段3 出现在返程之后 (~>=16s，留 1s 轮询粒度余量)",
              ret is not None and home[0] > ret[0] >= 0
              and home[0] >= MARCH_SECONDS + ret[0] - 1,
              f"t={home[0]}s")

    check("全程不再出现旧实现的 state=5 zhuzhaed 永驻", 5 not in states, str(states))

    print("RESULT", "PASS" if ok else "FAIL")
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
