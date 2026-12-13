# -*- coding: utf-8 -*-
"""S19：把 game/ai.rs（3,843 行）拆成 game/ai/ 下的 6 个模块。

切分按「职责」而不是按行数：
  plan.rs    配置与计划（TierMix/Plan/plan|state|host 路径/parse_regions/impl Plan）
  state.rs   AI 状态与线程（AiState/load/save/AiHandle/handles/set_host/start/run）
  tick.rs    周期任务（公会捐献、要塞清扫、任务领取、reconcile、spawn 生成）
  act.rs     单次行动（act + 技能/加点/编队/补兵/占地/行军同步）
  guild.rs   公会 AI（guild_tick + 建会/入会/授职/敌友/命令）
  admin.rs   后台 API（plan_json/list_json/update_state_fields/kick/update_state）

搬运规则与 S18 相同：`use super::*;` + `pub(crate) use xxx::*;` 把名字喊回来，
`crate::game::ai::X` 这条路径对全仓不变。
"""
import io
import os
import shutil

SRC = r"E:\f2\fanby\server\src\game"
ai = os.path.join(SRC, "ai.rs")
dst_dir = os.path.join(SRC, "ai")
lines = io.open(ai, encoding="utf-8").read().split("\n")


def seg(a, b):
    return "\n".join(lines[a - 1 : b])


os.makedirs(dst_dir, exist_ok=True)

BLOCKS = [
    (
        "plan.rs",
        34,
        388,
        """//! AI 计划与配置：难度配比（TierMix）、区服计划（Plan）与三份落盘文件。
//!
//! `data/ai_plan.txt` 是运营在后台改的那份；`ai_state.txt` 是每个 AI 的进度；
//! `ai_host.txt` 是「谁在托管」的名单。三个路径都从这里出，别处不要再拼字符串。
""",
    ),
    (
        "state.rs",
        389,
        821,
        """//! AI 运行态：每个 AI 的进度快照、线程句柄、托管开关与主循环入口。
//!
//! `start()` 起一条线程跑 `run()`，`run()` 每轮做 reconcile → act → guild_tick，
//! 具体动作在 `act.rs` / `guild.rs`。
""",
    ),
    (
        "tick.rs",
        822,
        1506,
        """//! AI 的周期性维护：公会捐献、废弃要塞清扫、任务领取节奏、补员与出生点。
//!
//! 这些都带「上次做的时间」节流（`LAST_*` OnceLock），所以集中一处，别拆散。
""",
    ),
    (
        "act.rs",
        1507,
        2794,
        """//! AI 的一次行动：觉醒判定、学技能、加点、编队、补兵、占无主地、行军同步。
//!
//! 所有函数都只改 `UserCtx` 与 `data/` 下的记录，不发包；发包由调用方统一做。
""",
    ),
    (
        "guild.rs",
        2796,
        3593,
        """//! AI 的公会行为：自建公会、申请人会、授职、定敌友、按令攻打与捐献。
//!
//! 这些规则要和玩家侧 `game/guild.rs` 的权限/编号语义保持一致，
//! 改这里前先看 `perm::roles`，别让 AI 干出玩家干不了的事。
""",
    ),
    (
        "admin.rs",
        3596,
        3763,
        """//! 后台 API 支撑：计划读写、AI 列表、状态字段热改、踢人。
//!
//! 只做「JSON 字符串 ↔ 内部结构」的转换，真正的 HTTP 在 `gateway/admin_http.rs`。
""",
    ),
]

mod_head = seg(1, 33)
tail = seg(3764, len(lines))

pieces = []
for name, a, b, hdr in BLOCKS:
    body = seg(a, b)
    io.open(os.path.join(dst_dir, name), "w", encoding="utf-8", newline="\n").write(
        hdr + "\nuse super::*;\n\n" + body + "\n"
    )
    pieces.append(name)

decls = "".join("mod %s;\n" % n[:-3] for n in pieces)
reexp = "".join("pub(crate) use %s::*;\n" % n[:-3] for n in pieces)

new_mod = (
    mod_head
    + "\n"
    + decls
    + "\n// 六个子模块的公开名字统一在 `ai` 这一层重新导出，"
    + "`crate::game::ai::X` 对全仓不变。\n"
    + reexp
    + "\n"
    + tail
)
io.open(os.path.join(dst_dir, "mod.rs"), "w", encoding="utf-8", newline="\n").write(new_mod)
os.remove(ai)
for o in os.listdir(dst_dir):
    p = os.path.join(dst_dir, o)
    print(o, len(io.open(p, encoding="utf-8").read().split("\n")))
