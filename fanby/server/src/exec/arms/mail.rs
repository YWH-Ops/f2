//! 邮件：`202` 收件箱 / `204` 已读+详情 / `208` 领取附件 / `211` 全部已读。
//!
//! 四条都是纯 `game::mail` 文件操作，不碰 `UserCtx` 的持久化字段、不推包，
//! 是所有臂里依赖最少的（只需要 `cfg.data_dir` 与 `user.account`）。
//!
//! S34 从 `exec/dispatch.rs` 整段搬出，行为零变化。

use std::net::SocketAddr;

use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::UserCtx;

/// 解析邮件 id：客户端下发 `[mailId]`，取第一个元素。
///
/// S34 顺手修：旧实现只 `trim_start_matches('[')`、没有去掉收尾的 `]`，
/// 于是 `[1]` 这种单元素（无逗号）解析出来是 `"1]"` → `parse` 失败 →
/// `id = 0`，`204`/`208` 永远作用在 0 号邮件上（日志可见 `mail read id=0`）。
/// 现在两端都 trim，`[1]` → 1。
fn mail_id(text: &str) -> i64 {
    text.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .next()
        .unwrap_or("0")
        .trim()
        .parse::<i64>()
        .unwrap_or(0)
}

pub(crate) fn inbox(cfg: &Config, user: &UserCtx) -> String {
    crate::game::mail::inbox_json(&cfg.data_dir, &user.account)
}

pub(crate) fn read(cfg: &Config, user: &UserCtx, peer: &SocketAddr, text: &str) -> String {
    let id = mail_id(text);
    crate::game::mail::mark_read(&cfg.data_dir, &user.account, id);
    log_line(&format!("[{peer}] mail read id={id}"));
    crate::game::mail::detail_json(&cfg.data_dir, &user.account, id)
}

pub(crate) fn claim(cfg: &Config, user: &UserCtx, peer: &SocketAddr, text: &str) -> String {
    let id = mail_id(text);
    let reply = crate::game::mail::claim(&cfg.data_dir, &user.account, id);
    log_line(&format!("[{peer}] mail claim id={id} -> {reply}"));
    reply
}

pub(crate) fn all_read(cfg: &Config, user: &UserCtx, peer: &SocketAddr) -> String {
    crate::game::mail::set_all_read(&cfg.data_dir, &user.account);
    log_line(&format!("[{peer}] mail set all read"));
    "[1]".to_string()
}
