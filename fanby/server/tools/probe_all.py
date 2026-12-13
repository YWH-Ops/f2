"""S45②：分层重构的回归闸门（只发**只读**命令，不改存档）。

用法：
    python tools\\probe_all.py [port]      # 默认 9100
退出码 0 = 全绿，1 = 有红。逐条打印「cmd → 回包字节数 / 推送 pid 列表」。

覆盖分层后的主要入口：原子执行层（臂）→ 回包骨架（deliver）→ 心跳全表重推。
刻意不发写命令（改名/建号/征兵/抽卡/攻城），避免污染 data/ 里的探针账号。
"""
import socket
import sys
import time

sys.path.insert(
    0,
    r"C:\Users\yangwh\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace",
)
import probe_arms as P  # noqa: E402

# (cmd_id, 参数, 说明, 期望最小回包字节)
CASES = [
    (501, "[]", "个人资料读取 profile::get", 2),
    (261, "[]", "大地图 world_map", 2),
    (262, "[]", "区域图 region_map", 100),
    (263, "[]", "同盟图 ally_map", 2),
    (700, "[0,10,1]", "排行 rank::list", 2),
    (62, "[0]", "城防面板 city_panel", 2),
    (10, "[]", "战报列表 report::list（pb 通道）", 2),
    (22, "[]", "守军数 land_pick::militia", 2),
    (552, "[]", "空转白名单 noop::RESULT_ONLY", 2),
    (85, "[]", "空转白名单 noop::RESULT_ONLY", 2),
    (100, "[]", "空转白名单 noop::UNION_EMPTY", 2),
    (871, "[]", "天下大势 progress::info", 2),
    (90003, "{}", "心跳：event/task/exercise/city/fort 全表重推", 10),
    (199, "[]", "兜底臂 fallback（未知指令必须回非空）", 2),
]


def main():
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 9100
    s = socket.create_connection(("127.0.0.1", port), timeout=6)
    s.settimeout(0.2)
    c = P.Conn(s)
    info = b'[0,"10001",[]]'
    P.send(s, 450, bytes([len(info)]) + info)
    time.sleep(1.5)
    P.send(s, 501)
    time.sleep(2.0)
    c.drain(2.5)  # 登录取走 90005 全量属性 + 2008 世界视图

    fails = []
    for cmd_id, arg, label, min_len in CASES:
        P.send_json(s, cmd_id, arg)
        time.sleep(0.25)
        got = c.drain(2.5)
        body = got.get(cmd_id, b"")
        pushes = sorted(k for k in got if k != cmd_id)
        ok = len(body) >= min_len
        mark = "OK  " if ok else "FAIL"
        print(
            f"{mark} cmd {cmd_id:<6} {len(body):>6}B  push={pushes}  {label}"
        )
        if not ok:
            fails.append((cmd_id, label, len(body)))
    s.close()

    print()
    if fails:
        print(f"RED: {len(fails)} 条 → {fails}")
        return 1
    print(f"GREEN: {len(CASES)} 条全绿")
    return 0


if __name__ == "__main__":
    sys.exit(main())
