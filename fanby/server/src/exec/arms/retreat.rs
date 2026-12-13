//! 出征中途撤回：ARMY_MOVE_CANCEL(62) / ARMY_CALL_BACK(63) /
//! ARMY_BACK_IMMEDIATELY(64)，json=[armyId]。
//!
//! 原版按 armyId 指定队伍，只撤这一支：该队扣体力（每张出战卡 -10）
//! 并从在途列表移除，其它队伍继续行军。没在途就只回成功让确认框
//! 关掉，不做扣除。移除后 refresh_attr 推一次 AttrArmy（该槽 state=0
//! 归位、其它槽保留各自 armyState）和 AttrHero（新体力）。
//!
//! 从 `exec/dispatch.rs` 的 `62 | 63 | 64` 臂整段搬出（S26），
//! 返回值第二个分量就是原来的 `refresh_attr = true`。

use std::net::SocketAddr;

use crate::exec::json::json_int_at;
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::{
    army_heroes, deduct_energy, sync_field_armies, Shared, UserCtx, ENERGY_COST_RETREAT,
};

/// 返回 `(回包 JSON, 是否需要补推 90005 属性)`。
pub(crate) fn retreat(
    user: &mut UserCtx,
    shared: &Shared,
    cfg: &Config,
    peer: &SocketAddr,
    text: &str,
) -> (String, bool) {
    let army_id = json_int_at(text, 0).unwrap_or(0) as i32;
    let slot = army_id % 10;
    let mut refresh = false;
    if let Some(pos) = user.marches.iter().position(|m| m.slot == slot) {
        let m = user.marches[pos];
        let heroes = army_heroes(user, m.army_id);
        let cost = deduct_energy(user, &heroes, ENERGY_COST_RETREAT);
        user.marches.remove(pos);
        user.save(&cfg.data_dir);
        refresh = true;
        sync_field_armies(shared, &user.account, user);
        log_line(&format!(
            "[{peer}] retreat armyId={} slot={} cards={} energy_cost={cost} in_flight={}",
            m.army_id,
            m.slot,
            heroes.len(),
            user.marches.len()
        ));
    } else {
        log_line(&format!(
            "[{peer}] retreat armyId={army_id} slot={slot} ignored (that army not in flight)"
        ));
    }
    ("{\"result\":1}".to_string(), refresh)
}
