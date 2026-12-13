"""验证城池下发：登录后请求两个视野，检查大地图城池行 + facade 是否下发。

关键点（2026-11-18 客户端原版反汇编确认）：
- 2008 = NOTIFY_WORLD_VIEW_CHANGE_CMD -> TerrainData.receivePostMapData
- 客户端画城模型只遍历服务端下发的 packet[3] 扁平三元组 [x,y,viewStr/facade]，
  本地 DB_world_city 只在 addBuilding 时查 city_type/facade 细节，没有
  「按本地表自动画全部城」的兜底。所以服务端不发 facade，客户端就画不出城。
- 服务端城池下发必须只按【视野矩形】过滤，不能按玩家 region 过滤：
  大地图是连续世界坐标，镜头能拖到任意格；AI 主城那片 (600~760) 的城
  属于 region 1/3，按 region=10 过滤会全漏掉 -> 用户看到空地。

两片视野：
  1) 玩家主城 (148,917) 附近：region10 的未占领城 134,902（facade "33"）
  2) AI 主城那片 (626,626)：region1 州府，city_type=8，长串 facade

用法：python3 tools/verify_city_visible.py [port]
"""
import importlib.util
import json
import sys

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 9100
spec = importlib.util.spec_from_file_location("fixtest", r"E:/f2/fanby/server/tools/fix_1114_test.py")
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)
m.PORT = PORT

c = m.C()
info = json.dumps([0, "10001", ["zh-test"], 1, "0.2.30.7740", "", "android", "cn", "zh"]).encode()
c.send(450, bytes([len(info)]) + info)
c.drain(0.6)
c.send(501, b"")
c.drain(0.8)


def check(rect, want_x, want_y, label):
    c.world_views.clear()
    c.json_cmd(5, rect, wait=1.2)
    if not c.world_views:
        print(f"FAIL [{label}]: 没收到 2008 世界视图")
        return False
    v = c.world_views[-1]
    arr = json.loads(v)
    territory = arr[2] if len(arr) > 2 else []
    buildings = arr[3] if len(arr) > 3 else []
    # territory 每行 11 列，building 每格 3 列（扁平）
    trow = [
        territory[i:i + 11]
        for i in range(0, len(territory), 11)
        if territory[i] == want_x and territory[i + 1] == want_y
    ]
    brow = [
        buildings[i:i + 3]
        for i in range(0, len(buildings), 3)
        if buildings[i] == want_x and buildings[i + 1] == want_y
    ]
    ok = bool(trow) and bool(brow) and bool(brow[0][2])
    print(f"{'PASS' if ok else 'FAIL'} [{label}] ({want_x},{want_y}) "
          f"territory={len(trow)} building={len(brow)} "
          f"facade={brow[0][2][:20] if brow else ''!r} 字节={len(v)}")
    return ok


r1 = check("[131,165,902,932]", 134, 902, "玩家主城region10")
r2 = check("[609,643,608,642]", 626, 626, "AI片区region1")
print("RESULT:", "ALL PASS" if (r1 and r2) else "HAS FAILURE")
sys.exit(0 if (r1 and r2) else 1)
