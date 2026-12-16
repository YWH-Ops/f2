"""分层依赖审计：检查十条分层之间有没有「逆向依赖 / 越层依赖」。

层（depth 越大越靠上，只允许依赖 depth 更小的层）：

    1 data       数据层      读写 .txt/.bin，原子落盘
    2 load       加载层      配置、注册表、静态表
    3 exec       原子执行层  包编解码、JSON 原语、单条命令臂、回包骨架
    4 flow       组合层      多步业务编排（公会作战、要塞、部队评估）
    5 game       玩法层      世界/战斗/任务/邮件/演训等系统
    6 perm       权限层      职位/权限判定
    7 session    会话层      连接状态
    8 auth       鉴权层      登录策略
    9 gateway    网关层      TCP/HTTP/管理端
   10 logic      编排层      接包 → 分发 → 结算（装配）

用法：
    python tools\\layer_audit.py                  # 报告（红=有逆向依赖）
    python tools\\layer_audit.py --save-baseline  # 把当前计数写成棘轮基线
    python tools\\layer_audit.py --gate           # 棘轮闸门：任一组比基线更多则失败

为什么有棘轮：这份代码里有两处**结构性互依**，线性分层无法彻底消除 ——
  ① `game`(玩法层) 与 `logic`(编排/状态) 互相引用：`UserCtx::marsches` 里有
     `MarchState`，而 `MarchState` 又要读 `game::world`；把 UserCtx 搬成独立
     模型层后 `model -> game` 立刻变成新的逆向引用，只是把环挪了个位置。
  ② `gateway` 与 `logic` 本来就互相调用（logic 调用 gateway 起监听，
     gateway 收到连接回调 logic::handle_conn）。
所以闸门不是「必须为 0」，而是「**不许变多**」：宁可诚实记录 314 处，
也不为了指标好看去写假的重导出。

另有一条**不参与棘轮**的硬规则（S48）：`src/exec/arms/`（命令臂 = 最外层
协议适配）出现 `crate::game` 即判红。命令臂必须经 `flow` 访问玩法层，不能
直接读世界 / 公会 / 邮件规则；这条规则不吃基线，删臂里的引用才算修好。
退出码：0 = 通过；1 = 有逆向依赖 / 硬规则命中。
"""
import json
import os
import re
import sys
import collections

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "src")
BASELINE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "layer_audit_baseline.json")

LAYERS = {
    "data": (1, "数据层"),
    "load": (2, "加载层"),
    "exec": (3, "原子执行层"),
    "flow": (4, "组合层"),
    "game": (5, "玩法层"),
    "perm": (6, "权限层"),
    "session": (7, "会话层"),
    "auth": (8, "鉴权层"),
    "gateway": (9, "网关层"),
    "logic": (10, "编排层"),
}

REF = re.compile(r"crate::([a-z_]+)")


def module_of(path):
    rel = os.path.relpath(path, ROOT).replace("\\", "/")
    top = rel.split("/")[0]
    return top[:-3] if top.endswith(".rs") else top


def main():
    verbose = "--verbose" in sys.argv
    pairs = collections.Counter()
    detail = collections.defaultdict(list)
    arms_hits = []
    files = 0
    refs = 0

    for dirpath, _, names in os.walk(ROOT):
        for fn in names:
            if not fn.endswith(".rs") or ".bak_" in fn:
                continue
            path = os.path.join(dirpath, fn)
            src_mod = module_of(path)
            if src_mod not in LAYERS:
                continue
            files += 1
            body = open(path, encoding="utf-8").read()
            rel = os.path.relpath(path, ROOT).replace("\\", "/")
            if rel.startswith("exec/arms/"):
                for hit in re.finditer(r"crate::game", body):
                    arms_hits.append(f"{rel}:{body[: hit.start()].count(chr(10)) + 1}")
            for m in REF.finditer(body):
                dst = m.group(1)
                if dst == src_mod or dst not in LAYERS:
                    continue
                refs += 1
                s, d = LAYERS[src_mod][0], LAYERS[dst][0]
                if d > s:  # 依赖了比自己更靠上的层 = 逆向
                    pairs[(src_mod, dst)] += 1
                    line_no = body[: m.start()].count("\n") + 1
                    detail[(src_mod, dst)].append(
                        f"{os.path.relpath(path, ROOT)}:{line_no}"
                    )

    print(f"扫描 {files} 个 .rs，跨层引用 {refs} 处")

    # 硬规则：命令臂（最外层协议适配）不得直视玩法层，必须经 flow。
    # 这条不吃棘轮基线——写进基线也不许。
    if arms_hits:
        print(f"RED(硬规则): exec/arms 直接引用 crate::game {len(arms_hits)} 处")
        for loc in arms_hits:
            print(f"  {loc}")
        return 1

    total = sum(pairs.values())

    if "--save-baseline" in sys.argv:
        data = {"total": total, "pairs": {f"{s}->{d}": n for (s, d), n in pairs.items()}}
        with open(BASELINE, "w", encoding="utf-8") as fh:
            json.dump(data, fh, ensure_ascii=False, indent=2, sort_keys=True)
        print(f"基线已写入 {BASELINE}（total={total}, {len(pairs)} 组）")
        return 0

    if not pairs:
        print("GREEN: 没有逆向依赖")
        return 0

    print(f"{len(pairs)} 组逆向依赖，共 {total} 处")
    for (s, d), n in pairs.most_common():
        print(f"  {s}({LAYERS[s][1]}) -> {d}({LAYERS[d][1]})  {n:3d} 处")
        if verbose:
            for loc in detail[(s, d)][:12]:
                print(f"      {loc}")

    if "--gate" not in sys.argv:
        return 1

    # 棘轮闸门：只拦「新增」，不要求清零。
    base = {}
    if os.path.exists(BASELINE):
        base = json.load(open(BASELINE, encoding="utf-8")).get("pairs", {})
    worse = []
    for (s, d), n in pairs.items():
        key = f"{s}->{d}"
        if n > base.get(key, 0):
            worse.append((key, base.get(key, 0), n))
    if not base:
        print("没有基线文件，先跑 --save-baseline")
        return 1
    if worse:
        print(f"RED(棘轮): {len(worse)} 组超过基线")
        for k, b, n in worse:
            print(f"  {k}: {b} -> {n}")
        return 1
    print(f"GREEN(棘轮): 总量 {total} ≤ 基线 {json.load(open(BASELINE, encoding='utf-8'))['total']}，无新增组")
    return 0


if __name__ == "__main__":
    sys.exit(main())
