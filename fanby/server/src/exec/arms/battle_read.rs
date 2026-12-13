//! `91` SET_BATTLE_REPORT_ALL_READ：一键已读。
//!
//! 已读高水位（`user.reports_read`）直接推到当前最大 `battleId`；客户端按
//! 这条高水位把列表面板里所有行标成已读，所以不需要逐条下发。
//!
//! S31 从 `exec/dispatch.rs` 整段搬出，行为零变化。

use std::net::SocketAddr;

use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::UserCtx;

pub(crate) fn mark_all_read(user: &mut UserCtx, cfg: &Config, peer: &SocketAddr) -> String {
    user.reports_read = user.battles.last().map(|b| b.battle_id).unwrap_or(0) as usize;
    user.save(&cfg.data_dir);
    log_line(&format!(
        "[{peer}] mark all battle reports read ({})",
        user.reports_read
    ));
    "{\"result\":1}".to_string()
}
