//! 排行榜：RANK_LIST(700)，`json=[offset,count,type]` → `[type,selfRank,...]`。
//!
//! 从 `exec/dispatch.rs` 的 `700` 臂整段搬出（S26）。只读全服人物表与
//! 自己的势力值，不碰跨分支标志。

use crate::load::config::Config;
use crate::logic::UserCtx;

pub(crate) fn rank_list(cfg: &Config, user: &UserCtx, text: &str) -> String {
    crate::flow::misc::rank(cfg, user, text)
}
