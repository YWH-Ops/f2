//! 结构化作戦任务扩展（自定义协议；客户端未内置前供脚本 / 测试 / 后续原生表单使用）：
//!   `625` 详情 `[op_id]` → `[任务 JSON + progress]`
//!   `626` 报名 / 退出 `[op_id, 1|0]`
//!   `627` 本公会任务列表 `[]`
//!   `628` 取消 `[op_id]`（创建者或会长 / 副会长 / 指挥官）
//!   `629` 绑定 `[op_id, "team"|"fort", id, role(1 主力 / 2 攻城 | 主要塞 / 备用要塞)]`
//!
//! 返回码是这套扩展协议的一部分，别改：`[0]` 成功、`[-1]` 任务不存在或跨公会、
//! `[-2]` 非参与者、`[-3]` 目标不达标（要塞等级 / 队伍不符编队门槛）、
//! `[-4]` 落盘失败（已满 / 槽位冲突）。
//!
//! S29 从 `exec/dispatch.rs` 整段搬出，行为零变化。

use crate::exec::json::{json_int_at, json_string_at};
use crate::flow::guild_operation as op;
use crate::load::config::Config;
use crate::logic::{unix_now, UserCtx};

/// `625`：任务详情（顺带把状态推进到当前时刻应处的值）。
pub(crate) fn detail(user: &mut UserCtx, text: &str) -> String {
    let id = json_int_at(text, 0).unwrap_or(0) as i32;
    match op::find(&user.data_dir, id) {
        Some(o) if o.guild_id == user.guild_id => {
            let now = unix_now();
            let next = op::derive_state(&user.data_dir, &o, now);
            if next != o.state {
                op::set_state(&user.data_dir, o.id, next, "", now);
            }
            format!("[{}]", op::json(&user.data_dir, &o, true))
        }
        _ => "[-1]".to_string(),
    }
}

/// `626`：报名 / 退出。`join=false` 只是置 optout，不退出公会。
pub(crate) fn join_or_leave(user: &mut UserCtx, text: &str) -> String {
    let id = json_int_at(text, 0).unwrap_or(0) as i32;
    let join = json_int_at(text, 1).unwrap_or(1) != 0;
    match op::find(&user.data_dir, id) {
        Some(o) if o.guild_id == user.guild_id => {
            let part = op::is_participant(&user.data_dir, &o, user.user_id);
            if join && !part {
                "[-2]".to_string()
            } else {
                op::set_optout(&user.data_dir, o.id, user.user_id, !join);
                op::event(
                    &user.data_dir,
                    o.id,
                    user.user_id,
                    if join { "join" } else { "leave" },
                    "",
                    unix_now(),
                );
                "[0]".to_string()
            }
        }
        _ => "[-1]".to_string(),
    }
}

/// `627`：本公会任务列表（先逐条推进状态，再取精简 JSON）。
pub(crate) fn list(user: &mut UserCtx) -> String {
    let now = unix_now();
    let mut rows = Vec::new();
    for o in op::for_guild(&user.data_dir, user.guild_id) {
        let next = op::derive_state(&user.data_dir, &o, now);
        if next != o.state {
            op::set_state(&user.data_dir, o.id, next, "", now);
        }
        rows.push(op::json(&user.data_dir, &o, false));
    }
    format!("[{}]", rows.join(","))
}

/// `628`：取消任务。创建者本人或会长(1)/副会长(2)/指挥官(5) 可操作。
pub(crate) fn cancel(user: &mut UserCtx, cfg: &Config, text: &str) -> String {
    let id = json_int_at(text, 0).unwrap_or(0) as i32;
    let official = crate::game::guild::member_of(&cfg.data_dir, user.guild_id, user.user_id)
        .map(|m| m.position)
        .unwrap_or(0);
    match op::find(&user.data_dir, id) {
        Some(o)
            if o.guild_id == user.guild_id
                && (o.creator_uid == user.user_id || matches!(official, 1 | 2 | 5)) =>
        {
            op::set_state(
                &user.data_dir,
                o.id,
                op::STATE_CANCELLED,
                "cancelled by commander",
                unix_now(),
            );
            op::event(
                &user.data_dir,
                o.id,
                user.user_id,
                "cancel",
                "commander",
                unix_now(),
            );
            "[0]".to_string()
        }
        _ => "[-1]".to_string(),
    }
}

/// `629`：绑定队伍（`kind="team"`）或要塞（`kind="fort"`）。
pub(crate) fn bind(user: &mut UserCtx, text: &str) -> String {
    let id = json_int_at(text, 0).unwrap_or(0) as i32;
    let kind = json_string_at(text, 1).unwrap_or_default();
    let value = json_int_at(text, 2).unwrap_or(0) as i32;
    let role = json_int_at(text, 3).unwrap_or(1) as u8;
    let o = match op::find(&user.data_dir, id) {
        Some(o) if o.guild_id == user.guild_id => o,
        _ => return "[-1]".to_string(),
    };
    if !op::is_participant(&user.data_dir, &o, user.user_id) {
        return "[-2]".to_string();
    }
    if kind == "fort" {
        let owns = user.lands.iter().any(|(w, _, _)| *w == value);
        let level = crate::flow::fort::level_of(&user.data_dir, value).unwrap_or(0);
        if !owns || level < o.fort_min_level as i32 {
            return "[-3]".to_string();
        }
        return match op::bind_fort(&user.data_dir, o.id, value, role, user.user_id) {
            Ok(()) => "[0]".to_string(),
            Err(_) => "[-4]".to_string(),
        };
    }
    let q = crate::flow::army_eval::qualify(
        user,
        o.min_troops,
        o.min_main_attack,
        o.min_main_intel,
        o.min_main_power,
        o.min_siege_troops,
        o.min_siege,
        o.dual_role,
    );
    let ok = if role == 1 {
        q.main.contains(&value)
    } else {
        q.siege.contains(&value)
    };
    if !ok {
        return "[-3]".to_string();
    }
    if op::bind_team(&user.data_dir, o.id, user.user_id, value, role) {
        "[0]".to_string()
    } else {
        "[-4]".to_string()
    }
}
