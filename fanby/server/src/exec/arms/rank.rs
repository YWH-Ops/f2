//! 排行榜：RANK_LIST(700)，`json=[offset,count,type]` → `[type,selfRank,...]`。
//!
//! 从 `exec/dispatch.rs` 的 `700` 臂整段搬出（S26）。只读全服人物表与
//! 自己的势力值，不碰跨分支标志。

use crate::data::store;
use crate::game::guild::{rank_reply, UserView};
use crate::load::config::Config;
use crate::logic::{UserCtx, CHARS_FILE};

pub(crate) fn rank_list(cfg: &Config, user: &UserCtx, text: &str) -> String {
    let chars = store::read_chars(&format!("{}/{CHARS_FILE}", cfg.data_dir));
    let uv = UserView {
        account: user.account.clone(),
        user_id: user.user_id,
        name: user.name.clone(),
        region: user.region as u32,
        power: user.forces_power() as u32,
    };
    rank_reply(&cfg.data_dir, text, &uv, &chars)
}
