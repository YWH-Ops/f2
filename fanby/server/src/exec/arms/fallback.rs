//! 兜底臂：`_`。
//!
//! 到这里的 cmd 分两级：
//!   1. 武将 / 技能系统指令（70-77、80-83、611/612）集中在 `exec::cmds`，
//!      `hero_skill_cmd` 认识就由它处理（可能要求 `refresh_attr`）；
//!   2. 其余统统走 `replies_for(cmd_id, cfg)`——通用夹具表，保证客户端拿到一个
//!      **合法非空**的 json 并清掉 `m_bNeedResendCmd`（空回包会触发重发死循环）。
//!
//! S43 从 `exec/dispatch.rs` 整段搬出，行为零变化；第二个返回值即
//! `cx.refresh_attr`。

use crate::load::config::Config;
use crate::logic::{replies_for, UserCtx};

pub(crate) fn handle(cfg: &Config, user: &mut UserCtx, cmd_id: u32, text: &str) -> (String, bool) {
    if let Some((reply, refresh)) = crate::exec::cmds::hero_skill_cmd(user, cmd_id, text, cfg) {
        (reply, refresh)
    } else {
        (replies_for(cmd_id, cfg), false)
    }
}
