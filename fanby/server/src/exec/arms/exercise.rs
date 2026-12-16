//! EXERCISE 命令族（训练 / 演武系统）：`821..=827`。
//!
//!   824 EXERCISE_NEXT [nextId]      下一轮训练（重置 16 格地图）
//!   825 EXERCISE_NEXT_ARMY [landId] 记录目标格（客户端随后 826 拉阵容）
//!   826 EXERCISE_GET_ARMY_INFO [armyId, mode] 敌军/回放英雄列表
//!   827 EXERCISE_FIGHT []           开战（复用 battle::simulate，
//!                                   战报走 Tb_battle_report_exersice）
//!   821/822/823 ADD/REMOVE/SWITCH_HERO 训练布阵三排
//!     （写 Tb_user_exercise 的 base/middle/front_heroid_u），
//!     必须回 90005 user_exercise 行才能刷新槽位。
//!
//! 状态变化全靠 90005 表行推送（`exercise_cmd` 返回 push_json）。S39 把「臂里
//! 自己 `send`」改成「返回待发包，由 dispatch 统一发」：行为逐字节等价（仍走
//! `logic::send`，保留 `<- TX` 日志），但推送条数与顺序变成可断言的东西。

use std::net::SocketAddr;

use crate::exec::wire::{self, JsonCmd, Packet};
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::UserCtx;

pub(crate) fn cmd(
    user: &mut UserCtx,
    cfg: &Config,
    cmd_id: u32,
    peer: &SocketAddr,
    text: &str,
) -> (String, Vec<Packet>) {
    let (reply, push_json) = match crate::flow::misc::exercise_cmd(user, cfg, cmd_id, text) {
        Some(x) => x,
        None => ("{\"result\":0}".to_string(), None),
    };
    log_line(&format!(
        "[{peer}] exercise cmd={cmd_id} reply={reply} push={}",
        push_json.is_some()
    ));
    let mut out = Vec::new();
    if let Some(rows) = push_json {
        let gp = JsonCmd {
            cmd_id: 90005,
            json: rows.clone().into_bytes(),
            pb: Vec::new(),
        };
        log_line(&format!(
            "[{peer}] -> push GCJsonCmd cmd=90005 (exercise rows)"
        ));
        out.push(Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)));
        // 打赢会生成训练战报行，紧跟推一份让记录面板立即可见。
        if let Some(rows) = crate::flow::misc::exercise_report_json(user) {
            log_line(&format!(
                "[{peer}] -> push GCJsonCmd cmd=90005 (exercise reports)"
            ));
            let rep = JsonCmd {
                cmd_id: 90005,
                json: rows,
                pb: Vec::new(),
            };
            out.push(Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&rep)));
        }
    }
    (reply, out)
}
