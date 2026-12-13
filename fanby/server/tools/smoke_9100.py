"""主服只读冒烟：确认放弃/守军/战报修复的二进制已在 9100 生效。不修改存档。"""
import importlib.util, json, sys, time

spec = importlib.util.spec_from_file_location(
    "fixtest", r"E:/f2/fanby/server/tools/fix_1114_test.py")
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)
m.PORT = 9100

c = m.C()
info = json.dumps([0, "10001", ["zh-test"], 1, "0.2.30.7740", "", "android", "cn", "zh"]).encode()
c.send(450, bytes([len(info)]) + info)
c.drain(0.6)
c.send(501, b"")
c.drain(0.8)

ok = True
def chk(label, cond, detail=""):
    global ok
    ok &= bool(cond)
    print(("PASS  " if cond else "FAIL  ") + label + ("  " + detail if detail else ""))

# 用服务端同源算法找一块未占领的 Lv7 地，验证 cmd21/cmd22 同值
import re
terr = open(r"E:/f2/fanby/server/data/terrain_resource.txt", encoding="utf-8").read()
chars = "abcdefghijklmnopqrstuvwxyzABCDEFGH"
codes = [91,92,93,94,81,82,83,84,71,72,73,74,61,62,63,64,51,52,53,54,41,42,43,44,31,32,33,34,22,23,24,25,11,12]
owned = {1490916,1480915,1500915,1490915,1490918,1470918,1460918,1460917}
target = None
for x in range(140, 160):
    for y in range(900, 940):
        i = (x-1)*1251 + (y-1)
        if i < 0 or i >= len(terr):
            continue
        ch = terr[i]
        if ch not in chars:
            continue
        code = codes[chars.index(ch)]
        if code // 10 == 7:  # Lv7
            wid = x*10000 + y
            if wid not in owned:
                target = (x, y, wid)
                break
    if target:
        break
print("选定未占领 Lv7 地:", target)

if target:
    x, y, wid = target
    r21, _ = c.json_cmd(21, json.dumps([x, y]))
    a21 = json.loads(r21)
    r22, _ = c.json_cmd(22, json.dumps([wid]))
    a22 = json.loads(r22)[0]
    # 守军三处同源：cmd21.cur == cmd22 == level*200；cmd21.max == 全局上限 2000
    expect = 7 * 200  # 1400
    chk(f"cmd21 未占领 Lv7地({x},{y}): cur={expect} / max=2000",
        a21[10] == expect and a21[11] == 2000, str(a21[:12]))
    chk(f"cmd22 未占领 Lv7地({wid}): 守军={expect}", a22 == expect, str(a22))
    chk("守军同源 cmd21.cur == cmd22", a21[10] == a22,
        f"cmd21.cur={a21[10]} cmd22={a22}")

# 已占领地：cmd21 cur=0（被击溃），max=2000
r21o, _ = c.json_cmd(21, "[149,918]")
a21o = json.loads(r21o)
chk("cmd21 已占领地(1490918): cur=0（守军被击溃）/ max=2000",
    a21o[10] == 0 and a21o[11] == 2000, str(a21o[:12]))

# 资源加成一致性
c.json_cmd(33, "[]")
res = c.last_res
wf, sf, iff, ff = res.get(40), res.get(31), res.get(15), res.get(6)
wa, sa, ia, fa = res.get(36), res.get(27), res.get(11), res.get(2)
chk("AttrUserRes 领地产量四项非空", all(v is not None for v in (wf, sf, iff, ff)),
    f"field=[{wf},{sf},{iff},{ff}]")
chk("AttrUserRes 总产量 = 150 + 领地产量",
    wa == 150+(wf or 0) and sa == 150+(sf or 0) and ia == 150+(iff or 0) and fa == 150+(ff or 0),
    f"add=[{wa},{sa},{ia},{fa}]")

# 触发心跳，拉取 Tb_world_city 行，确认 belong_city=0（放弃按钮可见前提）
c.json_cmd(90003, "[]")
wc = c.table_rows.get("Tb_world_city", [])
belong = [d.get("belong_city") for d in wc]
wid_in = [d.get("wid") for d in wc]
chk("Tb_world_city 行存在且 belong_city 全为 0",
    len(wc) > 0 and set(belong) == {0}, f"rows={len(wc)} belong={belong[:6]} wids={wid_in[:6]}")

c.s.close()
print("\n== " + ("全部通过" if ok else "存在失败") + " ==")
sys.exit(0 if ok else 1)
