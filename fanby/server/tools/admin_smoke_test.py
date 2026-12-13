"""临时冒烟测试：验证后台的登录/注册、区服启停、玩家改档。跑完即删。"""
import json
import socket
import sys
import urllib.parse
import urllib.request
import urllib.error

BASE = "http://127.0.0.1:8095"
TOKEN = ""
FAILED = []


def call(path, body=None, token=None, method=None):
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(
        BASE + path, data=data, method=method or ("POST" if data is not None else "GET")
    )
    req.add_header("Content-Type", "application/json")
    if token:
        req.add_header("Authorization", "Bearer " + token)
    try:
        with urllib.request.urlopen(req, timeout=5) as r:
            return json.loads(r.read().decode())
    except urllib.error.HTTPError as e:
        return json.loads(e.read().decode())


def check(name, cond, extra=""):
    print(("  PASS  " if cond else "  FAIL  ") + name + ((" :: " + str(extra)) if extra and not cond else ""))
    if not cond:
        FAILED.append(name)


def port_open(port):
    s = socket.socket()
    s.settimeout(1.0)
    try:
        s.connect(("127.0.0.1", port))
        return True
    except OSError:
        return False
    finally:
        s.close()


print("[1] 页面与引导接口")
html = urllib.request.urlopen(BASE + "/", timeout=5).read().decode()
check("GET / 返回后台页面", "运营后台" in html)
boot = call("/api/bootstrap")
check("bootstrap 报告已有管理员", boot["hasAdmin"] is True, boot)
check("bootstrap 报告区服数", boot["servers"] == 2, boot)

print("[2] 未登录访问被拒")
r = call("/api/servers")
check("无 token 访问 /api/servers 被拒", r["ok"] is False, r)

print("[3] 注册（本机）+ 登录")
r = call("/api/register", {"username": "smokeadmin", "password": "smoke1234"})
check("本机注册管理员成功", r["ok"] is True, r)
r = call("/api/register", {"username": "smokeadmin", "password": "smoke1234"})
check("重复注册被拒", r["ok"] is False, r)
r = call("/api/login", {"username": "smokeadmin", "password": "wrong"})
check("错误密码被拒", r["ok"] is False, r)
r = call("/api/login", {"username": "smokeadmin", "password": "smoke1234"})
check("登录成功", r["ok"] is True, r)
TOKEN = r["token"]
me = call("/api/me", token=TOKEN)
check("/api/me 返回当前管理员", me.get("user") == "smokeadmin", me)

print("[4] 区服列表")
srv = call("/api/servers", token=TOKEN)
check("读到 2 个区服", len(srv["servers"]) == 2, srv)
s1 = [s for s in srv["servers"] if s["id"] == 1][0]
check("区服 #1 自动启动且在运行", s1["running"] is True, s1)
check("区服 #1 统计到 1 个角色", s1["players"] == 1, s1)
s2 = [s for s in srv["servers"] if s["id"] == 2][0]
check("区服 #2 未运行（maintenance 不自启）", s2["running"] is False, s2)

print("[5] 创建区服")
r = call("/api/servers/save", {
    "id": 0, "name": "S3 测试服", "status": "open", "host": "10.0.2.2",
    "port": 9120, "http_port": 8110, "update_port": 8910, "note": "smoke",
}, token=TOKEN)
check("创建区服成功", r["ok"] is True and r["id"] == 3, r)

r = call("/api/servers/save", {
    "id": 0, "name": "冲突服", "status": "open", "host": "10.0.2.2",
    "port": 9100, "http_port": 8120, "update_port": 8920,
}, token=TOKEN)
check("端口冲突被拒", r["ok"] is False, r)

r = call("/api/servers/save", {
    "id": 0, "name": "同端口服", "status": "open", "host": "10.0.2.2",
    "port": 9130, "http_port": 9130, "update_port": 8930,
}, token=TOKEN)
check("三端口重复被拒", r["ok"] is False, r)

print("[6] 启动 / 停止区服")
r = call("/api/servers/start", {"id": 3}, token=TOKEN)
check("启动区服 #3 成功", r["ok"] is True, r)
check("区服 #3 游戏端口 9120 已监听", port_open(9120))
check("区服 #3 登录端口 8110 已监听", port_open(8110))
srv = call("/api/servers", token=TOKEN)
s3 = [s for s in srv["servers"] if s["id"] == 3][0]
check("列表显示运行中", s3["running"] is True, s3)
check("列表显示独立数据目录", s3["data_dir"] == "data/server_3", s3)

r = call("/api/servers/start", {"id": 3}, token=TOKEN)
check("重复启动被拒", r["ok"] is False, r)

# 往区服 #3 的独立存档里塞一个角色，验证玩家接口真的按区服路由
with open("data/server_3/characters.txt", "a", encoding="utf-8") as f:
    f.write("20001\t20001\t测试角色\t5\t300\t300\t0\t1\t\t\t\t0\n")
r = call("/api/players?server=3&q=", token=TOKEN)
check("区服 #3 读到独立存档里的角色", len(r["players"]) == 1, r)
r1 = call("/api/players?server=1&q=", token=TOKEN)
check("区服 #1 看不到区服 #3 的角色", len(r1["players"]) == 1, r1)
r = call("/api/players?server=3&q=" + urllib.parse.quote("测试"), token=TOKEN)
check("按昵称搜索命中", len(r["players"]) == 1, r)
r = call("/api/players/delete?server=3&account=20001", token=TOKEN)
check("删除区服 #3 的角色", r["ok"] is True, r)
r = call("/api/players?server=3&q=", token=TOKEN)
check("删除后区服 #3 为空", r["players"] == [], r)

r = call("/api/servers/delete?id=3", token=TOKEN)
check("运行中的区服禁止删除", r["ok"] is False, r)

r = call("/api/servers/save", {
    "id": 3, "name": "S3 测试服", "status": "open", "host": "10.0.2.2",
    "port": 9121, "http_port": 8110, "update_port": 8910,
}, token=TOKEN)
check("运行中改端口被拒", r["ok"] is False, r)

r = call("/api/servers/stop", {"id": 3}, token=TOKEN)
check("停止区服 #3 成功", r["ok"] is True, r)
check("停止后 9120 已释放", not port_open(9120))
r = call("/api/servers/stop", {"id": 3}, token=TOKEN)
check("重复停止被拒", r["ok"] is False, r)

print("[7] 玩家管理")
r = call("/api/players?server=1&q=", token=TOKEN)
check("区服 #1 有 1 个角色", len(r["players"]) == 1, r)
p = r["players"][0]
check("角色字段完整", p["account"] == "10001" and p["name"] == "LocalPlayer", p)
check("区服 #1 上报运行中", r["running"] is True, r)

r = call("/api/players?server=3&q=", token=TOKEN)
check("新区服 #3 无角色", r["ok"] is True and r["players"] == [], r)

r = call("/api/players?server=99", token=TOKEN)
check("不存在的区服报错", r["ok"] is False, r)

r = call("/api/players/save", {"server": 1, "account": "10001", "level": 7}, token=TOKEN)
check("改等级成功", r["ok"] is True, r)
r = call("/api/players/save", {"server": 1, "account": "10001", "banned": 1}, token=TOKEN)
check("封禁成功", r["ok"] is True, r)
r = call("/api/players?server=1&q=", token=TOKEN)
p = r["players"][0]
check("等级已改为 7", p["level"] == 7, p)
check("封禁标记已写入", p["banned"] is True, p)
check("昵称未被波及", p["name"] == "LocalPlayer", p)

r = call("/api/players/save", {"server": 1, "account": "no-such", "level": 3}, token=TOKEN)
check("不存在的角色报错", r["ok"] is False, r)

r = call("/api/players/save", {"server": 1, "account": "10001", "level": 1, "banned": 0}, token=TOKEN)
check("还原等级与封禁", r["ok"] is True, r)
row = [l for l in open("data/characters.txt", encoding="utf-8") if l.startswith("10001")][0]
cols = row.rstrip("\n").split("\t")
check("存档行仍是 12 列（banned 未丢列）", len(cols) == 12, len(cols))
check("存档行保留领地/部队/武将", cols[8] != "" and cols[9] != "" and cols[10] != "", cols)

print("[8] 删除区服")
r = call("/api/servers/delete?id=3", token=TOKEN)
check("停止后可删除", r["ok"] is True, r)
srv = call("/api/servers", token=TOKEN)
check("删除后只剩 2 个区服", len(srv["servers"]) == 2, srv)

print("[9] 退出登录")
call("/api/logout", token=TOKEN)
r = call("/api/servers", token=TOKEN)
check("退出后 token 失效", r["ok"] is False, r)

print()
if FAILED:
    print("FAILED %d: %s" % (len(FAILED), FAILED))
    sys.exit(1)
print("ALL PASS")
