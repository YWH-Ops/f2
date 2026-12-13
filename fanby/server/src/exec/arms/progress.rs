//! 天下大势：`871` PROGRESS_GET_INFO / `872` PROGRESS_GET_REWARD。
//!
//! - `871`：该州一条天下大势状态，客户端按 id 缓存；
//! - `872`：`[行id, 百分比]`，奖励**直接给资源**（四种各 +200），不做领取红点。
//!   「不做红点」是刻意的：原版领取红点依赖服务端下发已领状态，假服没有这条
//!   状态机，做半截反而会让红点永远消不掉。
//!
//! S38 从 `exec/dispatch.rs` 整段搬出，行为零变化。

use std::net::SocketAddr;

use crate::exec::json::json_int_at;
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::{unix_now, UserCtx};

pub(crate) fn info(cfg: &Config, user: &UserCtx) -> String {
    crate::game::world::progress_json(&cfg.data_dir, user.region, unix_now())
}

pub(crate) fn reward(
    cfg: &Config,
    user: &mut UserCtx,
    peer: &SocketAddr,
    text: &str,
) -> (String, bool) {
    let id = json_int_at(text, 0).unwrap_or(0);
    user.res[0] += 200;
    user.res[1] += 200;
    user.res[2] += 200;
    user.res[3] += 200;
    user.save(&cfg.data_dir);
    log_line(&format!(
        "[{peer}] progress reward id={id} res={:?}",
        user.res
    ));
    (format!("[{id},100]"), true)
}
