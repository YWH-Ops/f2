"""征兵链路探针：登录 -> cmd 33 ARMY_RECRUIT -> 核对回包与服务端日志。

用途：模拟器里滑条没法用 adb 拖动，这里直接走协议验证服务端征兵结算
（扣资源 / 置 Hero.state / 到期补兵）是否成立。

用法：python server/tools/conscript_probe.py [port] [account]
"""
import importlib.util
import json
import sys

spec = importlib.util.spec_from_file_location(
    "fixtest", r"E:/f2/fanby/server/tools/fix_1114_test.py")
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 9100
ACCOUNT = sys.argv[2] if len(sys.argv) > 2 else "10001"
m.PORT = PORT

c = m.C()
info = json.dumps([0, ACCOUNT, ["zh-test"], 1, "0.2.30.7740", "", "android", "cn", "zh"]).encode()
c.send(450, bytes([len(info)]) + info)
c.drain(0.6)
c.send(501, b"")
c.drain(0.8)

print("登录完成，account =", ACCOUNT)
reply, pushed = c.json_cmd(90003, "{}", wait=0.8)
print("心跳回的 AttrUserRes:", c.last_res)

reply, _ = c.json_cmd(33, "[]", wait=1.2)
print("cmd 33 reply =", reply)
print("cmd 33 之后 AttrUserRes:", c.last_res)

# 取消征兵，避免账号一直卡在征兵中
reply, _ = c.json_cmd(35, "[]", wait=0.8)
print("cmd 35 reply =", reply)
