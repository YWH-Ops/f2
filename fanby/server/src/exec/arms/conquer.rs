//! CONQUER_FIELD_CMD(6)：`json=[targetWid, armyId]`，三阶段结算。
//!
//! 阶段1（reply 之后）先推 AttrArmy 行军中（armyState=1 chuzhenging +
//! begin/end），客户端 ArmySign 画出行军路线与到达倒计时；阶段2 行军时长
//! 过后推 2008 占领视图 + 战报 + AttrArmy 返程（armyState=4 returning，
//! from=地块 to=主城），客户端画回程路线 + 返回倒计时；阶段3 返程倒计时
//! 结束推不带 occ 的 AttrArmy（state=0），军队标消失、部队回城待命。
//!
//! 从 `exec/dispatch.rs` 的 `6 =>` 臂整段搬出（S27），行为零变化。
//! 跨命令共享的三个结果（`conquer` / `conquer_denied` / `nation_new` /
//! `refresh_attr` / `event_changed`）通过 `&mut CmdCtx` 回写。

use std::net::SocketAddr;

use crate::exec::ctx::CmdCtx;
use crate::exec::json::json_int_at;
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::{
    apply_event_reward, army_heroes, deduct_energy, in_newbie, land_owner, now_u32, unix_now,
    write_player_state, UserCtx, ENERGY_COST_MOVE, ENERGY_COST_NEWBIE,
};

pub(crate) fn conquer_field(
    user: &mut UserCtx,
    cfg: &Config,
    peer: &SocketAddr,
    text: &str,
    cx: &mut CmdCtx,
) -> String {
    let wid = json_int_at(text, 0).unwrap_or(0) as i32;
    let army_id = json_int_at(text, 1).unwrap_or(0) as i32;
    let slot = army_id % 10;
    // 地面事件（经验箱/卡包/流寇/黑市经验箱）走扫荡：无需战斗，
    // 直接发奖并移除事件，不进 march。与真人共用同一套数值
    // （奖励来自 data/field_event_exp.txt）。
    let mut event_swept = None;
    let attacking_city = crate::game::world::is_city(wid);
    if attacking_city && user.guild_id <= 0 {
        cx.conquer_denied = true;
        log_line(&format!("[{peer}] conquer denied: city wid={wid} requires a guild"));
    }
    if attacking_city && crate::game::world::state(&cfg.data_dir, wid).owner == user.guild_id {
        cx.conquer_denied = true;
        log_line(&format!(
            "[{peer}] conquer denied: city wid={wid} already owned by guild {}",
            user.guild_id
        ));
    }
    if wid > 0 && !cx.conquer_denied {
        if let Some(ev) =
            crate::flow::conquer::field_event(&cfg.data_dir, &user.account, wid, unix_now())
        {
            let heroes = army_heroes(user, army_id);
            let per_card = if in_newbie(user, now_u32()) {
                ENERGY_COST_NEWBIE
            } else {
                ENERGY_COST_MOVE
            };
            let cost = deduct_energy(user, &heroes, per_card);
            let desc = apply_event_reward(user, &heroes, &ev);
            crate::flow::conquer::drop_event(&cfg.data_dir, &user.account, wid);
            user.save(&cfg.data_dir);
            cx.refresh_attr = true;
            cx.event_changed = true;
            log_line(&format!(
                "[{peer}] sweep field event wid={wid} ({},{}) kind={} param={} cards={} energy_cost={cost} reward={desc}",
                wid / 10000,
                wid % 10000,
                ev.kind,
                ev.param,
                heroes.len(),
            ));
            event_swept = Some(ev);
        }
    }
    // 原版按「当前部队处于非待命状态」拦单支队伍，不按目标地块互斥：
    // ArmyOpRequest.requestBattle 每支队伍各发一条 [targetWid, armyId]，
    // AttrArmy 每队一行独立 armyState。因此多支不同队伍可同时出征，也可
    // 同时打同一块地；这里只拒绝同一槽位尚未归位的重复出征。
    if let Some(m) = user.marches.iter().find(|m| m.slot == slot) {
        log_line(&format!(
            "[{peer}] conquer rejected: slot {} still in flight until {}",
            m.slot, m.due
        ));
    }
    // 目标地已属他人：只有公会敌对（任一方向）才允许开战，
    // 否则拒绝（与客户端「目标土地不属于敌对方」提示一致）。
    let foreign = land_owner(&cfg.data_dir, wid).filter(|(acc, _)| acc != &user.account);
    let hostile_ok = match &foreign {
        Some((acc, _)) => crate::flow::conquer::hostile_with(&cfg.data_dir, user.guild_id, acc),
        None => true,
    };
    if !hostile_ok {
        cx.conquer_denied = true;
        log_line(&format!(
            "[{peer}] conquer denied: wid={wid} owned by {:?}, guilds not hostile",
            foreign.as_ref().map(|(a, _)| a.clone())
        ));
    }
    // 特殊地形（水面/山体）与城池格（城池本体/城墙码头附属格）不可占领：
    // 直接拒绝，不登记行军。城池本体走 cmd 6 城池攻打分支，城墙码头原版
    // 根本不是可占地块。
    if event_swept.is_none() && wid > 0 && crate::flow::conquer::unoccupiable(wid) {
        cx.conquer_denied = true;
        log_line(&format!(
            "[{peer}] conquer denied: wid={wid} ({},{}) is special terrain (water/mountain)",
            wid / 10000,
            wid % 10000
        ));
    }
    cx.conquer = if !cx.conquer_denied
        && event_swept.is_none()
        && wid > 0
        && hostile_ok
        && !user.marches.iter().any(|m| m.slot == slot)
    {
        // 占领不再附带免战。客户端 MapSelect_Round 的扫荡分支
        // （Convert_OpType[4] = rake）只看
        // TerrainData.getProtectEndTimeData(x,y) > serverTime 就弹
        // errorTable_218「免战期间不能扫荡土地」，**没有归属判断**；
        // 已占地块若带 protect，玩家就永远没法扫荡自己的地（2008 第 6 字段 /
        // Tb_world_city.protect_end_time 都会渲染成盾牌+倒计时）。免战只应
        // 来自坚守、新手保护等真实来源。目标是他人的地：本次出征只打 PvP，
        // 不在这里落地（march_tick 到期后按胜负转移归属）。
        if foreign.is_none() {
            if let Some(l) = user.lands.iter_mut().find(|(w, _, _)| *w == wid) {
                l.1 = 0;
            } else {
                user.lands.push((wid, 0, 0));
            }
            // NewbiePhases: OCCUPIED_FIRST/SECOND/THIRD/FORTH_TILE = 4/8/11/14;
            // the 5th guided march (second army) completes the tutorial (15).
            user.guide = user.guide.max(match user.lands.len() {
                1 => 4,
                2 => 8,
                3 => 11,
                4 => 14,
                n if n >= 5 => 15,
                _ => 0,
            });
            // 主城九宫格占满 -> 建立势力。这一步必须放在地块落地之后：
            // nine_grid_owned 直接数 lands。
            if !user.nation && user.nine_grid_complete() {
                user.nation = true;
                cx.nation_new = true;
                write_player_state(&cfg.data_dir, &user.account, &user.res, user.nation);
                log_line(&format!(
                    "[{peer}] NINE GRID complete -> NATION established (grid {}/9)",
                    user.nine_grid_owned()
                ));
            }
        }
        // 出征消耗卡牌体力：新手区每张出战卡 -10，过了新手区 -20。
        // 按这只部队里实际出战的卡算（没上阵的队伍不扣）。
        // 客户端 OpArmyMoveConfirm.getArmyMoveEnergyCost() 显示的正是同一个数
        // （20，新手保护期 floor(20/2)=10）。
        let heroes = army_heroes(user, army_id);
        let per_card = if in_newbie(user, now_u32()) {
            ENERGY_COST_NEWBIE
        } else {
            ENERGY_COST_MOVE
        };
        let cost = deduct_energy(user, &heroes, per_card);
        user.save(&cfg.data_dir);
        log_line(&format!(
            "[{peer}] conquer field wid={wid} ({},{}) armyId={army_id} slot={} cards={} energy_cost={cost} ({})",
            wid / 10000,
            wid % 10000,
            army_id % 10,
            heroes.len(),
            if per_card == ENERGY_COST_NEWBIE { "newbie" } else { "normal" },
        ));
        Some((wid, army_id))
    } else {
        None
    };
    if cx.conquer_denied {
        "{\"result\":0}".to_string()
    } else {
        "{\"result\":1}".to_string()
    }
}
