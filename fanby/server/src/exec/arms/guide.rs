//! 新手引导进度：`504` 客户端上报的 guide checkpoint。
//!
//! Client checkpoints: 1 = saw city, 5 = read first report,
//! 9 = read second report (PHASE_READ_*_REPORT). Store as-is
//! so login `enterInterruptGuide(phase)` resumes at the right
//! segment; PHASE_FINISH(15) is reached via the 5th conquer.
//!
//! 只前进不后退（`phase > user.guide` 才写），回包固定
//! `{"result":0}`——客户端不解析它，非空即可避免重发。
//!
//! S35 从 `exec/dispatch.rs` 整段搬出，行为零变化。

use std::net::SocketAddr;

use crate::exec::json::json_int_at;
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::UserCtx;

pub(crate) fn record(user: &mut UserCtx, cfg: &Config, peer: &SocketAddr, text: &str) -> String {
    let phase = json_int_at(text, 0).unwrap_or(0) as i32;
    if phase > user.guide {
        user.guide = phase;
        user.save(&cfg.data_dir);
    }
    log_line(&format!(
        "[{peer}] guide record raw={phase} -> stored {}",
        user.guide
    ));
    "{\"result\":0}".to_string()
}
