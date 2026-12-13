# -*- coding: utf-8 -*-
"""把 logic/mod.rs 拆成 mod.rs + shared.rs + conn.rs（会话/全局状态两块下沉）。

只做机械搬运：行号区间 -> 新文件，mod.rs 用 `pub(crate) use` 把名字喊回来，
保证 crate::logic::X 这条路径对全仓不变。拆分后靠编译器补齐 use 和可见性。
"""
import io
import os

P = r"E:\f2\fanby\server\src\logic"
mod = os.path.join(P, "mod.rs")
lines = io.open(mod, encoding="utf-8").read().split("\n")


def seg(a, b):
    """1-based inclusive [a, b]"""
    return "\n".join(lines[a - 1 : b])


# 边界以顶层 item 为准（行号取自拆分前实测）：
#   143..506  RuntimeStats / Shared / FieldArmy / impl / DEFAULT_CITY_*
#   507..1066 网关别名、Session 别名、march_tick、handle_conn、march_* 渲染、send/log
SHARED = seg(143, 506)
CONN = seg(507, 1066)

head = seg(1, 142)
tail = seg(1067, len(lines))

shared_hdr = """//! 全局运行态：在线表、广播节流、野战场部队，以及新增角色的默认都城坐标。
//!
//! 这一层只被 `logic` 与网关读：网关每来一个连接就 `Arc<Shared>` 一份，
//! AI 线程、定时 tick 也共享同一份。不含任何协议解析、不发包。
//!
//! 从 `logic/mod.rs` 整块搬出（S18），路径 `crate::logic::Shared` 等由
//! `mod.rs` 的 `pub(crate) use shared::*;` 保持可用。

use super::*;

"""

conn_hdr = """//! 连接会话：一条 TCP 连接的读循环、到期结算、发包与日志。
//!
//! `handle_conn` 是唯一入口，`march_tick` 是它每轮调用的到期结算；
//! `send`/`log_packet`/`send_attr_refresh` 只做「把包丢出去」，
//! 不决定内容——内容由 `exec::reply` 渲染。
//!
//! 从 `logic/mod.rs` 整块搬出（S18）。`bind_game`/`serve`/`dispatch`/`reply`
//! 的转发别名也留在这里，`mod.rs` 再 `pub(crate) use conn::*;` 喊回来。

use super::*;

"""

mod_hdr_extra = """mod conn;
mod shared;

// 两块下沉后仍保持 `crate::logic::X` 这条老路径：网关、AI、执行层全在用它。
pub(crate) use conn::*;
pub(crate) use shared::*;

"""

io.open(os.path.join(P, "shared.rs"), "w", encoding="utf-8", newline="\n").write(
    shared_hdr + SHARED + "\n"
)
io.open(os.path.join(P, "conn.rs"), "w", encoding="utf-8", newline="\n").write(
    conn_hdr + CONN + "\n"
)
io.open(mod, "w", encoding="utf-8", newline="\n").write(
    head + "\n" + mod_hdr_extra + "\n" + tail
)
print("shared.rs", SHARED.count("\n") + 1, "lines")
print("conn.rs", CONN.count("\n") + 1, "lines")
print("mod.rs", len(head.split("\n")) + len(mod_hdr_extra.split("\n")) + len(tail.split("\n")))
