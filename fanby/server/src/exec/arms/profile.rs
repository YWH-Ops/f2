//! 个人资料：`501` 设置个人介绍 / `502` 读取个人资料。
//!
//! 资料页显示 `AttrUser.introduction`；**编组编号也写在这同一个字段里**
//! （`501` 只改「自定义原文」部分，编号不被覆盖——`guild_number::set_base`）。
//! 所以 `501` 之后必须 `refresh_attr`，否则资料页要重新登录才变。
//!
//! `502 GET_USER_PROFILE [uid]`：客户端只关心能拿到结果，具体资料仍走
//! `AttrUser`，所以回 `[1]` 就够（不回整份资料不会报错）。
//!
//! S38 从 `exec/dispatch.rs` 整段搬出，行为零变化。

use std::net::SocketAddr;

use crate::exec::json::json_string_at;
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::UserCtx;

pub(crate) fn set_intro(
    cfg: &Config,
    user: &UserCtx,
    peer: &SocketAddr,
    text: &str,
) -> (String, bool) {
    let text_in = json_string_at(text, 0).unwrap_or_default();
    crate::game::guild_number::set_base(&cfg.data_dir, user.user_id, &text_in);
    log_line(&format!(
        "[{peer}] introduction set by {}: {}",
        user.user_id, text_in
    ));
    ("[1]".to_string(), true)
}

pub(crate) fn get(_cfg: &Config, _user: &UserCtx) -> String {
    "[1]".to_string()
}
