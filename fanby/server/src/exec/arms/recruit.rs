//! 抽卡：`301` CARD_RECRUIT json=[cfgId, packId, type, ...]。
//!
//! `type` 1/3 是十连；每次抽都往武将池里**加一张**（advance=0, level 1），
//! 客户端通过随后的 90005 属性推送看到它。回包保持已验证的
//! `[700101,[[0,heroId,0],...],0]` 形状（heroUid 固定 0 = 不做已拥有卡查询）。
//!
//! 卡包上限与客户端一致（`userCardMax` 回退 60000），超出部分不发，避免真人/AI
//! 绕过客户端限制刷英雄。
//!
//! `NewbiePhases` 的 GET_FIRST_HERO(2) / GET_SECOND_HERO(6) / GET_MONEY_HEROES(12)
//! 跟着当前 phase 推进——抽到卡就把 guide 往前带，否则新手流程卡在抽卡步。
//!
//! S42 从 `exec/dispatch.rs` 整段搬出，行为零变化；第二个返回值即
//! `cx.refresh_attr`。

use std::net::SocketAddr;

use crate::exec::json::json_int_at;
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::{recruit_one, UserCtx, CARD_BAG_MAX};

pub(crate) fn draw(
    cfg: &Config,
    user: &mut UserCtx,
    peer: &SocketAddr,
    text: &str,
) -> (String, bool) {
    let kind = json_int_at(text, 2).unwrap_or(0);
    let want = if kind == 1 || kind == 3 { 5 } else { 1 };
    let draws = want.min(CARD_BAG_MAX.saturating_sub(user.heroes.len()));
    let mut pairs = Vec::new();
    for _ in 0..draws {
        let h = recruit_one(user);
        pairs.push(format!("[0,{},0]", h.hero_id));
        log_line(&format!(
            "[{peer}] recruit -> hero uid={} id={}",
            h.uid, h.hero_id
        ));
    }
    user.guide = user.guide.max(if user.guide < 2 {
        2
    } else if user.guide < 6 {
        6
    } else if user.guide < 12 {
        12
    } else {
        user.guide
    });
    user.save(&cfg.data_dir);
    (format!("[700101,[{}],0]", pairs.join(",")), true)
}
