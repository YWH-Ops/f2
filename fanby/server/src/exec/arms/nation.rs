//! 建立势力：`641` NATION_ESTABLISH。
//!
//! 客户端在「筑城 / 建立势力」面板里点确认后发出。前置条件是**主城九宫格全部
//! 占领**；占满时主城地块会恢复成完整的主城样式，并提示「创建势力成功」
//! （那条提示是 dispatch 收尾里 `cx.nation_new` 触发的 log_type=17 行）。
//!
//! 无论成败都把 `nation` 与资源写进 player_state，保证重登后 UI 一致。
//!
//! S41 从 `exec/dispatch.rs` 整段搬出，行为零变化；第二个返回值即
//! 「这次是新建立」（原 `cx.nation_new = true`）。

use std::net::SocketAddr;

use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::{write_player_state, UserCtx};

pub(crate) fn establish(cfg: &Config, user: &mut UserCtx, peer: &SocketAddr) -> (String, bool) {
    let grid = user.nine_grid_owned();
    let complete = grid >= 9;
    let mut created = false;
    if complete && !user.nation {
        user.nation = true;
        created = true;
        log_line(&format!(
            "[{peer}] NATION_ESTABLISH grid={grid}/9 -> established"
        ));
    } else {
        log_line(&format!(
            "[{peer}] NATION_ESTABLISH grid={grid}/9 nation={} rejected={}",
            user.nation, !complete
        ));
    }
    write_player_state(&cfg.data_dir, &user.account, &user.res, user.nation);
    user.save(&cfg.data_dir);
    (
        if complete {
            "{\"result\":1}".to_string()
        } else {
            "{\"result\":0}".to_string()
        },
        created,
    )
}
