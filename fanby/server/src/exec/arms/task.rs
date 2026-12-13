//! 任务奖励：`400` TASK_AWARD，请求 json=[task_id]。
//!
//! `TaskData.onAskCompleteTask` 拿回包后用本地 `DB_task.rewards` 弹奖励窗——
//! 回包 arg0 就是 task_id（`[task_id]`）。服务端只负责真实发放 + `got_award`
//! 标记（存档 col 16），资源/元宝变化靠 `refresh_attr` 推出去。
//!
//! 失败（未达标 / 重复领取）回 `[0]`：`DB_task[0]` 不存在，`onAskCompleteTask`
//! 开头直接 `return`，客户端无任何弹窗。**不能回空串**——空 json 会触发
//! 「网络不给力」的重发死循环。
//!
//! S42 从 `exec/dispatch.rs` 整段搬出，行为零变化；第二个返回值即
//! `cx.refresh_attr`（只有发放成功才置位）。

use std::net::SocketAddr;

use crate::exec::json::json_int_at;
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::UserCtx;

pub(crate) fn award(cfg: &Config, user: &mut UserCtx, peer: &SocketAddr, text: &str) -> (String, bool) {
    let tid = json_int_at(text, 0).unwrap_or(0) as i32;
    let granted = crate::game::task::grant(user, tid).is_ok();
    if granted {
        user.save(&cfg.data_dir);
        log_line(&format!(
            "[{peer}] task award task={tid} -> done, res={:?} diamond={}",
            user.res, user.diamond
        ));
        (format!("[{tid}]"), true)
    } else {
        log_line(&format!("[{peer}] task award task={tid} rejected"));
        ("[0]".to_string(), false)
    }
}
