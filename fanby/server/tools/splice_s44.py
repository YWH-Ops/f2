"""S44：把 dispatch 里 reply 之后的 366 行回包骨架整体搬到 exec/deliver.rs。

做法：原文按行抽取（428..793），统一去掉 8 个缩进，套进 deliver() 函数体；
dispatch 侧替换成一次调用。任何依赖都通过参数传入，不改一行逻辑。
"""

import io
import re

P = r"E:\f2\fanby\server\src\exec\dispatch.rs"
OUT = r"E:\f2\fanby\server\src\exec\deliver.rs"

lines = io.open(P, encoding="utf-8").read().split("\n")

start = next(i for i, l in enumerate(lines) if l.strip() == "let reply = substitute(&reply, user, cfg);")
# 骨架的结束 = `wire::LC_RET_CHAR_LOGIN | wire::GC_JSON_CMD =>` 这条**后续臂**
# 之前那一行（"            }"，12 空格，收 CG_JSON_CMD 分支）。
nxt = next(
    i for i, l in enumerate(lines) if l.startswith("        wire::LC_RET_CHAR_LOGIN")
)
# nxt-1 = 收 match pkt.id 的 "        }"，nxt-2 = 收 CG_JSON_CMD 分支的 "            }"，
# 骨架最后一条语句 = nxt-3（`if cx.event_changed { … }` 的收尾）。
assert lines[nxt - 1] == "        }", repr(lines[nxt - 1])
assert lines[nxt - 2] == "            }", repr(lines[nxt - 2])
# 骨架内部还有一个 12 缩进的裸块（`{ … }`），它的收尾就是 nxt-2，必须一起搬走，
# 否则 dispatch 侧少一个 `}`（E: unexpected closing delimiter @ 442）。
end = nxt - 2
assert "event_changed" in "\n".join(lines[start:end + 1]), "未覆盖 event_changed 块"
assert "unhandled packet id" not in "\n".join(lines[start:end + 1]), "误吞后续臂"

body = lines[start:end + 1]
print(f"抽取 {start+1}..{end+1} 共 {len(body)} 行")

dedented = []
for l in body:
    if l.startswith("        "):
        dedented.append(l[8:])
    else:
        dedented.append(l.lstrip())

header = '''//! 原子执行层的「回包骨架」：一条命令算完之后，怎么把它发出去、还要顺带推什么。
//!
//! `dispatch()` 只负责「算出 reply + 在 `CmdCtx` 里记下要推什么」，真正的
//! 发送顺序全部在这里，且顺序不能动——客户端的界面刷新、行军三阶段、放弃
//! 倒计时、心跳重推都依赖这个次序：
//!
//!   1. `substitute` 填占位符 → `reply_pb` 生成 pb 段 → 发 `GCJsonCmd`；
//!   2. `chat_echo`（聊天回显 + 公会/联盟频道逐账号入队）；
//!   3. `nation_new`：重推大地图 + 主城行 + `log_type=17`；
//!   4. `conquer`：登记 `MarchState` + `sync_field_armies` + `send_attr_refresh`；
//!      否则走 `pushes_for` 循环（2008 按玩家此刻视野重算），再补视野内城池行、
//!      放弃到期的 REMOVE 行、放弃开始的单行、心跳的全表重推；
//!   5. `build_finished` → 设施表行；`refresh_attr` → `send_attr_refresh`；
//!      `event_changed` → 地面事件表行。
//!
//! S44 从 `exec/dispatch.rs` 整段搬出，**一行逻辑没改**，只是参数化了。

use std::net::{SocketAddr, TcpStream};

use crate::exec::ctx::CmdCtx;
use crate::exec::reply::*;
use crate::exec::wire::{self, JsonCmd, Packet};
use crate::gateway::http::log_line;
use crate::load::config::Config;
use crate::logic::*;

/// `dropped_due` = 本次命令前到期、已真正移除的地块 `(wid, 旧 battleId)`；
/// `build_finished` = 本次命令前设施倒计时到期并已结算等级。
pub(crate) fn deliver(
    s: &mut TcpStream,
    peer: &SocketAddr,
    cfg: &Config,
    shared: &Shared,
    user: &mut UserCtx,
    cmd: &JsonCmd,
    text: &str,
    reply: String,
    build_finished: bool,
    dropped_due: &[(i32, u32)],
    cx: &mut CmdCtx,
) -> std::io::Result<()> {
'''

footer = '''    Ok(())
}
'''

io.open(OUT, "w", encoding="utf-8", newline="").write(header + "\n".join(dedented) + "\n" + footer)

call = [
    "            crate::exec::deliver::deliver(",
    "                s, peer, cfg, shared, user, &cmd, &text, reply, build_finished, &dropped_due,",
    "                &mut cx,",
    "            )?;",
]
lines[start:end + 1] = call

io.open(P, "w", encoding="utf-8", newline="").write("\n".join(lines))
print(f"dispatch 侧替换为 {len(call)} 行；deliver.rs 写入 {len(header.splitlines()) + len(dedented) + 2} 行")
