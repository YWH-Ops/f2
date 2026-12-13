# -*- coding: utf-8 -*-
"""S18b：把 logic/mod.rs 里的「招募/英雄产出」与「协议文案回复」两块再下沉。

  recruit.rs  RECRUIT_QUALITY_WEIGHTS .. apply_event_reward
  replies.rs  mail_detail_reply / skip_guide / replies_for / chat_echo / now_u32

拆分后 mod.rs 只剩：模块声明 + 常量 + 体力规则 + 时间/新手判定 + 测试。
"""
import io
import os

P = r"E:\f2\fanby\server\src\logic"
mod = os.path.join(P, "mod.rs")
lines = io.open(mod, encoding="utf-8").read().split("\n")


def seg(a, b):
    return "\n".join(lines[a - 1 : b])


RECRUIT = seg(151, 316)
REPLIES = seg(318, 424)

recruit_hdr = """//! 招募与英雄产出：抽卡权重、卡池、新英雄落地、事件奖励结算。
//!
//! 规则数据全部来自 `data/`（`gamedata` 抽卡池 + `field_event_exp.txt` 经验），
//! 这里只做「按权重抽 → 造卡 → 塞进背包 → 返回推给客户端的表行」。
//! 从 `logic/mod.rs` 下沉（S18b），路径由 `pub(crate) use recruit::*;` 保持。

use super::*;

"""

replies_hdr = """//! 纯文案回复与小工具：邮件详情、新手引导开关、默认回复、聊天回显、秒级时间戳。
//!
//! 这些函数不碰 socket，只把「请求参数 + 配置」拼成客户端要的 JSON 字符串。
//! 从 `logic/mod.rs` 下沉（S18b），路径由 `pub(crate) use replies::*;` 保持。

use super::*;

"""

decl = """mod conn;
mod recruit;
mod replies;
mod shared;

// 三块下沉后仍保持 `crate::logic::X` 这条老路径：网关、AI、执行层全在用它。
pub(crate) use conn::*;
pub(crate) use recruit::*;
pub(crate) use replies::*;
pub(crate) use shared::*;
"""

io.open(os.path.join(P, "recruit.rs"), "w", encoding="utf-8", newline="\n").write(
    recruit_hdr + RECRUIT + "\n"
)
io.open(os.path.join(P, "replies.rs"), "w", encoding="utf-8", newline="\n").write(
    replies_hdr + REPLIES + "\n"
)

# mod.rs: 1..150 (常量 + 体力规则) + 声明 + 425..末尾（测试）
head = seg(1, 150)
tail = seg(425, len(lines))
io.open(mod, "w", encoding="utf-8", newline="\n").write(head + "\n" + decl + "\n" + tail)
print("recruit.rs", RECRUIT.count("\n") + 1)
print("replies.rs", REPLIES.count("\n") + 1)
print("mod.rs", len((head + "\n" + decl + "\n" + tail).split("\n")))
