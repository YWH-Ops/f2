//! 征兵：`33` ARMY_RECRUIT / `37` ARMY_RECRUIT_BATCH 开始征兵，`35`
//! ARMY_RECRUIT_CANCEL 取消征兵。
//!
//! 面板（ArmyConscriptManager.dealWithAddSoldierEvent）下发的
//! json = [recruitType, [[heroUid, num], ...]]，num 是滑条选的兵数；
//! 旧入口可能带空数组，此时按「差多少补多少」结算。
//! 服务端按兵种扣资源 -> state=1(征兵中) -> recruit_add 记下本次兵数，
//! 到期再加进 hp_cur。只回 {"result":1} 而不动兵力/资源的话，
//! 部队面板会一直是「不能征兵」。
//!
//! S33 从 `exec/dispatch.rs` 整段搬出，行为零变化；第二个返回值即原来的
//! `cx.refresh_attr = true`。

use std::net::SocketAddr;

use crate::exec::json::json_conscript_reqs;
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::{now_u32, write_player_state, UserCtx};

pub(crate) fn start(
    user: &mut UserCtx,
    cfg: &Config,
    peer: &SocketAddr,
    text: &str,
) -> (String, bool) {
    // The client never reports phase 10 (RECRUIT_SOLDIER) through
    // cmd 504 — it only sends 1/5/9 — so without this nudge an
    // interrupted guide resumes at the 1071 segment as phase 9.
    if user.guide >= 9 && user.guide < 11 {
        user.guide = 10;
        user.save(&cfg.data_dir);
        log_line(&format!("[{peer}] conscript -> guide={}", user.guide));
    }
    let reqs = json_conscript_reqs(text);
    let (ok, why) = user.start_conscript(now_u32(), &reqs);
    if ok {
        user.conscripted = true;
    }
    write_player_state(&cfg.data_dir, &user.account, &user.res, user.nation);
    user.save(&cfg.data_dir);
    log_line(&format!("[{peer}] ARMY_RECRUIT ok={ok} {why}"));
    (
        if ok {
            "{\"result\":1}".to_string()
        } else {
            "{\"result\":0}".to_string()
        },
        true,
    )
}

/// 取消征兵（资源不返还，兵力保持）。
pub(crate) fn cancel(user: &mut UserCtx, cfg: &Config, peer: &SocketAddr) -> (String, bool) {
    let ok = user.cancel_conscript();
    if ok {
        user.save(&cfg.data_dir);
    }
    log_line(&format!("[{peer}] ARMY_RECRUIT_CANCEL ok={ok}"));
    (
        if ok {
            "{\"result\":1}".to_string()
        } else {
            "{\"result\":0}".to_string()
        },
        ok,
    )
}
