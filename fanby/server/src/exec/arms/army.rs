//! 部队编成三条：`30` 上阵 / `31` 下阵 / `32` 拖拽换位。
//!
//! 三条都要同时处理「主城编队」与「要塞驻军」两套存储（`user.deploys` 的
//! `(slot, heroUid)`，`user.fort_deploys` 的 `(fortWid, slot, heroUid)`），
//! 判据是 `cityWid` 或 `armyId/10` 能否落在一座**自己的**要塞上。
//!
//! 参数错位是这个模块的历史重灾区，注释保留原样：
//!   - `30` `ARMY_ADD_HERO_TO_ARMY` `[cityWid, heroUid, armyId, pos]`
//!     （旧实现把第 2 参当部队编号、第 4 参当 heroUid，抓包里的 20/24/28
//!     其实是英雄 uid，>3 就被静默忽略，客户端却收到 result:1，刷新后弹回）
//!   - `31` `ARMY_REMOVE_HERO_FROM_ARMY` `[cityWid, armyId, pos]`
//!     （旧实现拿 pos 去匹配英雄 uid，玩家只要有 uid=1/2/3 的武将就撤错卡）
//!   - `32` `ARMY_SWITCH_HERO` `[cityWid, armyIdB, posB, armyIdA, posA]`
//!     （先落点 B 再起点 A；armyId = cityWid*10+队伍号，旧实现当队伍号校验必失败）
//!
//! S30 从 `exec/dispatch.rs` 整段搬出，行为零变化；需要补推属性时经
//! `CmdCtx::refresh_attr` 回写。

use std::net::SocketAddr;

use crate::exec::ctx::CmdCtx;
use crate::exec::json::json_int_at;
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::{save_fort_deploys, UserCtx};

/// 找出「这次操作落在哪座自己的要塞上」（0 = 不是要塞，按主城编队处理）。
fn fort_of(user: &UserCtx, cfg: &Config, wid: i32, army_id: i32) -> i32 {
    [wid, if army_id > 100_000 { army_id / 10 } else { 0 }]
        .into_iter()
        .find(|w| {
            *w > 0
                && crate::flow::fort::find(&cfg.data_dir, *w)
                    .map(|f| f.owner_uid == user.user_id)
                    .unwrap_or(false)
        })
        .unwrap_or(0)
}

/// `30`：上阵（要塞驻军优先）。
pub(crate) fn add_hero(
    user: &mut UserCtx,
    cfg: &Config,
    peer: &SocketAddr,
    text: &str,
    cx: &mut CmdCtx,
) -> String {
    let city_wid = json_int_at(text, 0).unwrap_or(0) as i32;
    let hero_uid = json_int_at(text, 1).unwrap_or(0) as i32;
    let army_id = json_int_at(text, 2).unwrap_or(0) as i32;
    let pos = json_int_at(text, 3).unwrap_or(0) as i32;
    let team = army_id % 10;
    let fort_wid = fort_of(user, cfg, city_wid, army_id);
    if fort_wid > 0 {
        let level = crate::flow::fort::find(&cfg.data_dir, fort_wid)
            .map(|f| f.level)
            .unwrap_or(1)
            .max(1);
        // 要塞驻军槽数 = 堡垒等级（reside_max），Lv1 只能 1 队。
        let valid = team >= 1
            && team <= level
            && (1..=3).contains(&pos)
            && hero_uid > 0
            && user.heroes.iter().any(|h| h.uid == hero_uid);
        if valid {
            let slot = team * 10 + pos;
            // 同一武将不能同时留在主城或别的要塞；目标槽也先清空。
            user.deploys.retain(|(_, h)| *h != hero_uid);
            user.fort_deploys
                .retain(|(w, s, h)| !(*w == fort_wid && *s == slot) && *h != hero_uid);
            user.fort_deploys.push((fort_wid, slot, hero_uid));
            save_fort_deploys(&cfg.data_dir, &user.account, &user.fort_deploys);
            user.save(&cfg.data_dir);
            cx.refresh_attr = true;
            log_line(&format!(
                "[{peer}] fort deploy hero uid={hero_uid} -> fort {fort_wid} team {team} pos={pos} (slot={slot})"
            ));
            "{\"result\":1}".to_string()
        } else {
            log_line(&format!(
                "[{peer}] fort deploy rejected hero={hero_uid} fort={fort_wid} team={team} pos={pos} level={level}"
            ));
            "{\"result\":0}".to_string()
        }
    } else {
        let eff = user.city_effect();
        let valid = team >= 1
            && team <= eff.army_max
            && (1..=3).contains(&pos)
            && (pos != 3 || team <= eff.army_pos_front)
            && hero_uid > 0
            && user.heroes.iter().any(|h| h.uid == hero_uid);
        if valid {
            let slot = team * 10 + pos;
            user.deploys.retain(|(s, h)| *s != slot && *h != hero_uid);
            user.deploys.push((slot, hero_uid));
            // NewbiePhases: SET_FIRST_HERO_TO_ARMY(3) /
            // SET_SECOND_HERO_TO_ARMY(7) / SET_SECOND_ARMY(13)
            user.guide = user.guide.max(if user.guide < 3 {
                3
            } else if user.guide == 6 {
                7
            } else if user.guide == 12 {
                13
            } else {
                user.guide
            });
            user.save(&cfg.data_dir);
            cx.refresh_attr = true;
            log_line(&format!(
                "[{peer}] deploy hero uid={hero_uid} -> army {team} pos={pos} (slot={slot})"
            ));
            "{\"result\":1}".to_string()
        } else {
            log_line(&format!(
                "[{peer}] deploy rejected hero={hero_uid} army_id={army_id} pos={pos} army_max={} pos_front={}",
                eff.army_max, eff.army_pos_front
            ));
            "{\"result\":0}".to_string()
        }
    }
}

/// `31`：下阵。三种容错：按 (队伍, 阵位) / 按整队 / 按英雄 uid。
pub(crate) fn remove_hero(
    user: &mut UserCtx,
    cfg: &Config,
    peer: &SocketAddr,
    text: &str,
    cx: &mut CmdCtx,
) -> String {
    let city_wid = json_int_at(text, 0).unwrap_or(0) as i32;
    let a = json_int_at(text, 1).unwrap_or(0) as i32;
    let b = json_int_at(text, 2).unwrap_or(0) as i32;
    let fort_wid = fort_of(user, cfg, city_wid, a);
    if fort_wid > 0 {
        let before = user.fort_deploys.len();
        if a > 100000 {
            let team = a % 10;
            if team >= 1 && (1..=3).contains(&b) {
                let slot = team * 10 + b;
                user.fort_deploys
                    .retain(|(w, s, _)| !(*w == fort_wid && *s == slot));
            } else if team >= 1 {
                user.fort_deploys
                    .retain(|(w, s, _)| !(*w == fort_wid && *s / 10 == team));
            }
        } else if a > 0 {
            user.fort_deploys
                .retain(|(w, _, h)| !(*w == fort_wid && *h == a));
        }
        let ok = user.fort_deploys.len() != before;
        if ok {
            save_fort_deploys(&cfg.data_dir, &user.account, &user.fort_deploys);
            user.save(&cfg.data_dir);
            cx.refresh_attr = true;
            log_line(&format!(
                "[{peer}] fort remove hero armyId={a} pos={b} fort={fort_wid} removed={}",
                before - user.fort_deploys.len()
            ));
        } else {
            log_line(&format!(
                "[{peer}] fort remove no-op armyId={a} pos={b} fort={fort_wid}"
            ));
        }
        if ok { "{\"result\":1}".to_string() } else { "{\"result\":0}".to_string() }
    } else {
        let before = user.deploys.len();
        if a > 100000 {
            let team = a % 10;
            if team >= 1 && (1..=3).contains(&b) {
                let slot = team * 10 + b;
                user.deploys.retain(|(s, _)| *s != slot);
            } else if team >= 1 {
                // 没给阵位时按整队下阵
                user.deploys.retain(|(s, _)| *s / 10 != team);
            }
        } else if a > 0 {
            // 兼容 [cityWid, heroUid, 0]：按英雄 uid 撤下其所有阵位
            user.deploys.retain(|(_, h)| *h != a);
        }
        let ok = user.deploys.len() != before;
        if ok {
            user.save(&cfg.data_dir);
            cx.refresh_attr = true;
            log_line(&format!(
                "[{peer}] remove hero armyId={a} pos={b} removed={}",
                before - user.deploys.len()
            ));
        } else {
            log_line(&format!("[{peer}] remove hero no-op armyId={a} pos={b}"));
        }
        if ok { "{\"result\":1}".to_string() } else { "{\"result\":0}".to_string() }
    }
}

/// `32`：拖拽换位 / 移动。目标空位 = 移动，目标有将 = 互换，同一段逻辑。
pub(crate) fn switch_hero(
    user: &mut UserCtx,
    cfg: &Config,
    peer: &SocketAddr,
    text: &str,
    cx: &mut CmdCtx,
) -> String {
    let v: Vec<i32> = (1..=4)
        .map(|i| json_int_at(text, i).unwrap_or(0) as i32)
        .collect();
    // 兼容两种 armyId 写法：真实客户端的完整 armyId，以及早期自测脚本
    // 直接给队伍号 1..5。
    let team_of = |x: i32| -> i32 {
        if x > 100_000 { x - (x / 10) * 10 } else { x }
    };
    let (tb, pb, ta, pa) = (team_of(v[0]), v[1], team_of(v[2]), v[3]);
    let city_wid = json_int_at(text, 0).unwrap_or(0) as i32;
    let fort_wid = [
        city_wid,
        if v[0] > 100_000 { v[0] / 10 } else { 0 },
        if v[2] > 100_000 { v[2] / 10 } else { 0 },
    ]
    .into_iter()
    .find(|w| {
        *w > 0
            && crate::flow::fort::find(&cfg.data_dir, *w)
                .map(|f| f.owner_uid == user.user_id)
                .unwrap_or(false)
    })
    .unwrap_or(0);
    if fort_wid > 0 {
        let (sa, sb) = (ta * 10 + pa, tb * 10 + pb);
        let ha = user
            .fort_deploys
            .iter()
            .find(|(w, s, _)| *w == fort_wid && *s == sa)
            .map(|(_, _, h)| *h);
        let hb = user
            .fort_deploys
            .iter()
            .find(|(w, s, _)| *w == fort_wid && *s == sb)
            .map(|(_, _, h)| *h);
        user.fort_deploys
            .retain(|(w, s, _)| !(*w == fort_wid && (*s == sa || *s == sb)));
        if let Some(h) = ha {
            user.fort_deploys.push((fort_wid, sb, h));
        }
        if let Some(h) = hb {
            user.fort_deploys.push((fort_wid, sa, h));
        }
        save_fort_deploys(&cfg.data_dir, &user.account, &user.fort_deploys);
        user.save(&cfg.data_dir);
        cx.refresh_attr = true;
        log_line(&format!(
            "[{peer}] fort switch heroes fort={fort_wid} slot {sa}<->{sb} heroes {:?}<->{:?}",
            ha, hb
        ));
        "{\"result\":1}".to_string()
    } else {
        let eff = user.city_effect();
        let team_ok = |t: i32| (1..=eff.army_max).contains(&t);
        let pos_ok = |t: i32, p: i32| (1..=3).contains(&p) && (p != 3 || t <= eff.army_pos_front);
        let valid = team_ok(ta) && team_ok(tb) && pos_ok(ta, pa) && pos_ok(tb, pb)
            && ta * 10 + pa != tb * 10 + pb;
        if valid {
            let (sa, sb) = (ta * 10 + pa, tb * 10 + pb);
            let ha = user.deploys.iter().find(|(s, _)| *s == sa).map(|(_, h)| *h);
            let hb = user.deploys.iter().find(|(s, _)| *s == sb).map(|(_, h)| *h);
            user.deploys.retain(|(s, _)| *s != sa && *s != sb);
            // 目标空位 = 移动，目标有将 = 互换；两种情况同一段逻辑。
            if let Some(h) = ha {
                user.deploys.push((sb, h));
            }
            if let Some(h) = hb {
                user.deploys.push((sa, h));
            }
            user.deploys.sort_by_key(|(s, _)| *s);
            user.save(&cfg.data_dir);
            cx.refresh_attr = true;
            log_line(&format!(
                "[{peer}] switch heroes army {ta} pos {pa} <-> army {tb} pos {pb} (slot {sa}<->{sb}) heroes {:?}<->{:?}",
                ha, hb
            ));
            "{\"result\":1}".to_string()
        } else {
            log_line(&format!(
                "[{peer}] switch rejected raw={:?} teams=({ta},{tb}) pos=({pa},{pb}) army_max={} pos_front={}",
                v, eff.army_max, eff.army_pos_front
            ));
            "{\"result\":0}".to_string()
        }
    }
}
