//! AI 托管开关：`1001`（游戏设置面板），json=[1]/[0] 或 JSON 布尔 [true]/[false]。
//!
//! 托管后 `tick` 会像驱动 `ai_` 号一样驱动该账号（打地 / 抽卡 / 扫荡 / 建造），
//! 玩家本人仍可正常操作——两条控制流共存，不是二选一。
//!
//! 回包：`[1]` 已托管 / `[0]` 已取消 / `[-1]` 写入失败（区服目录不可写等）。
//!
//! S42 从 `exec/dispatch.rs` 整段搬出，行为零变化。

use std::net::SocketAddr;

use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::UserCtx;

pub(crate) fn toggle(cfg: &Config, user: &mut UserCtx, peer: &SocketAddr, text: &str) -> String {
    // 设置面板发的是 JSON 布尔 [true]/[false]，同时兼容 [1]/[0]。
    let first = text
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .next()
        .unwrap_or("")
        .trim();
    let on = first == "true"
        || first == "1"
        || first.parse::<i64>().map(|v| v != 0).unwrap_or(false);
    let ok = crate::flow::misc::ai_host(cfg, &user.account, on);
    log_line(&format!(
        "[{peer}] ai host {} -> {} (handle_ready={ok})",
        user.account, on
    ));
    if ok {
        format!("[{}]", if on { 1 } else { 0 })
    } else {
        "[-1]".to_string()
    }
}
