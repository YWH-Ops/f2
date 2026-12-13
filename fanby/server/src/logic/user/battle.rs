// 战报读写/PVP/战斗卡/战报体

use crate::log::log_line;

use super::*;

// ---------------------------------------------------------------------------
// 战报快照持久化（data/battles.txt）：append-only 历史，battleId 永不重排。
//   account \t battleId \t wid \t time \t atkCards \t defCards
// 独立文件的原因和 newbie.txt / player_state.txt 一样：后台「保存玩家」
// 会把 characters.txt 按固定列重写，任何新增列都会被丢掉。
// ---------------------------------------------------------------------------
pub(crate) fn battles_path(data_dir: &str) -> String {
    format!("{data_dir}/battles.txt")
}

pub(crate) fn read_battles(data_dir: &str, account: &str) -> Vec<BattleRecord> {
let mut v: Vec<BattleRecord> = store::read_chars(&battles_path(data_dir))
.lines()
.filter_map(|l| BattleRecord::from_line(l.trim(), account))
.collect();
// 旧档迁移：早期战报把守军写成「3 张相同卡 + 兵力均分」，连 Lv1 地也是
// 3 张 200 兵的变异者（正确的 Lv1 是 1 张 120 兵）。守军卡与每卡兵力都
// 由 land_def() 按地等级派生，旧快照与之不符时直接重建，否则战报守军
// 会和地图 tooltip / 地块详情完全对不上——这就是「地块兵力完全是乱的」。
// 判据：3 张卡 hero_id 全同。GARRISON_TEAMS 里没有任何一支队伍有 3 张
// 同卡（Lv9 teamid 19009 最多 2 张同卡），所以只会命中旧快照。
for rec in v.iter_mut() {
if rec.def.len() == 3 && rec.def.iter().all(|c| c.hero_id == rec.def[0].hero_id) {
rec.def = defender_cards(rec.wid, 0);
}
}
v.sort_by_key(|b| b.battle_id);
v
}

/// 地块归属：扫 characters.txt 的 lands 列，返回 (account, uid)。
/// 用于 cmd 6 判断目标是否属于他人（PvP）以及 AI 选目标。
pub(crate) fn land_owner(data_dir: &str, wid: i32) -> Option<(String, u32)> {
    for line in store::read_chars(&format!("{data_dir}/{CHARS_FILE}")).lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 9 {
            continue;
        }
        for part in f[8].split(';') {
            if part
                .split(':')
                .next()
                .and_then(|s| s.trim().parse::<i32>().ok())
                == Some(wid)
            {
                return Some((f[0].to_string(), f[1].parse().unwrap_or(0)));
            }
        }
    }
    None
}

pub(crate) fn next_battle_id(u: &UserCtx) -> i32 {
    u.battles.iter().map(|b| b.battle_id).max().unwrap_or(0) + 1
}

pub(crate) fn apply_battle_losses(user: &mut UserCtx, uids: &[i32], cards: &[BattleCard], now: u64) {
    let bing = user.build_level(30);
    for (i, uid) in uids.iter().enumerate() {
        if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == *uid) {
            let max = hero_max_hp(h, bing);
            if let Some(c) = cards.get(i) {
                h.hp_cur = c.hp_after.clamp(hero_base_hp(h).min(max), max);
                h.wounded = (max - h.hp_cur).max(0);
                h.hurt_end = now as u32 + HURT_SECS;
            }
        }
    }
}

/// PvP：攻方对守方的一块领地开战。双方都扣兵/重伤，各落一条战报，
/// 攻方胜则转移领地。返回攻方是否获胜。
///
/// 守方没有上阵部队时视为无驻守，直接易主（不生成空卡战报，避免客户端
/// 详情面板对空数组取 index 抛错）。
pub(crate) fn pvp_attack(
    cfg: &Config,
    attacker: &mut UserCtx,
    defender: &mut UserCtx,
    wid: i32,
    now: u64,
) -> bool {
    // 特殊地形（水面/山体）不可占领，也不能作为 PvP 目标。
    // 城池本体/城墙码头附属格同理：本体走城池攻打分支，附属格不可占。
    if crate::game::land::is_special(wid)
        || crate::game::world::is_city(wid)
        || crate::game::world::is_city_area(wid)
    {
        return false;
    }
    let (mut atk, atk_uids, _) = attacker_cards(attacker, 1);
    let (mut def, def_uids, _) = attacker_cards(defender, 1);
    if atk.is_empty() {
        return false;
    }
    let atk_name = escape_json(&attacker.name);
    let def_name = escape_json(&defender.name);
    if def.is_empty() {
        if let Some(p) = defender.lands.iter().position(|(w, _, _)| *w == wid) {
            defender.lands.remove(p);
        } else {
            return false;
        }
        if !attacker.lands.iter().any(|(w, _, _)| *w == wid) {
            attacker.lands.push((wid, 0, 0));
        }
        attacker.save(&cfg.data_dir);
        defender.save(&cfg.data_dir);
        crate::game::mail::send_system(
            &cfg.data_dir,
            &defender.account,
            "领地失守",
            &format!("{atk_name} 攻占了你的领地 ({},{})，当地没有驻守部队。", wid / 10000, wid % 10000),
            "系统消息",
        );
        log_line(&format!(
            "[pvp] {} occupied undefended wid={wid} from {}",
            attacker.account, defender.account
        ));
        return true;
    }
    let n_atk = atk.len();
    let af = crate::game::world::fighters_from(attacker, &atk);
    let df = crate::game::world::fighters_from(defender, &def);
    let seed = now ^ ((wid as u64) << 7) ^ (attacker.user_id as u64) ^ ((defender.user_id as u64) << 32);
    let out = crate::game::combat::simulate(&af, &df, seed);
    for (i, c) in atk.iter_mut().enumerate() {
        c.hp_after = out.hp_after[i];
        c.wounded = out.wounded[i];
        c.wounded_total = out.wounded_total[i];
    }
    for (j, c) in def.iter_mut().enumerate() {
        let k = n_atk + j;
        c.hp_after = out.hp_after[k];
        c.wounded = out.wounded[k];
        c.wounded_total = out.wounded_total[k];
    }
    apply_battle_losses(attacker, &atk_uids, &atk, now);
    apply_battle_losses(defender, &def_uids, &def, now);

    let atk_rec = {
        let mut r = BattleRecord {
            battle_id: next_battle_id(attacker),
            wid,
            time: now as u32,
            atk: atk.clone(),
            def: def.clone(),
            won: out.won,
            report_body: None,
        };
        r.battle_id = next_battle_id(attacker);
        r
    };
    let def_rec = {
        let mut r = BattleRecord {
            battle_id: next_battle_id(defender),
            wid,
            time: now as u32,
            atk: def.clone(),
            def: atk.clone(),
            won: !out.won,
            report_body: None,
        };
        r.battle_id = next_battle_id(defender);
        r
    };
    append_battle(&cfg.data_dir, &attacker.account, &atk_rec);
    append_battle(&cfg.data_dir, &defender.account, &def_rec);
    let (atk_hp, def_hp) = (atk_rec.atk_hp(), atk_rec.def_hp());
    attacker.battles.push(atk_rec);
    defender.battles.push(def_rec);

    if out.won {
        if let Some(p) = defender.lands.iter().position(|(w, _, _)| *w == wid) {
            defender.lands.remove(p);
        }
        if !attacker.lands.iter().any(|(w, _, _)| *w == wid) {
            attacker.lands.push((wid, 0, 0));
        }
        crate::game::mail::send_system(
            &cfg.data_dir,
            &defender.account,
            "领地失守",
            &format!("{atk_name} 攻占了你的领地 ({},{})。", wid / 10000, wid % 10000),
            "系统消息",
        );
    } else {
        crate::game::mail::send_system(
            &cfg.data_dir,
            &defender.account,
            "成功防守",
            &format!("{def_name} 击退了 {atk_name} 对 ({},{}) 的进攻。", wid / 10000, wid % 10000),
            "系统消息",
        );
    }
    attacker.save(&cfg.data_dir);
    defender.save(&cfg.data_dir);
    log_line(&format!(
        "[pvp] {} vs {} wid={wid} rounds={} won={} atk_hp={} def_hp={}",
        attacker.account,
        defender.account,
        out.rounds,
        out.won,
        atk_hp,
        def_hp
    ));
    out.won
}

pub(crate) fn append_battle(data_dir: &str, account: &str, rec: &BattleRecord) {
    let path = battles_path(data_dir);
    let line = rec.to_line(account);
    let _ = store::update_chars(&path, move |cur| {
        let mut s = cur.to_string();
        if !s.is_empty() && !s.ends_with('\n') {
            s.push('\n');
        }
        s.push_str(&line);
        s.push('\n');
        s
    });
}

/// 客户端 wire 技能串 "200001,1;200002,2;" → (skillId, level)。
pub(crate) fn parse_hero_skills(raw: &str) -> Vec<(i32, i32)> {
    raw.split(';')
        .filter_map(|part| {
            let mut f = part.split(',');
            let id = f.next()?.trim().parse::<i32>().ok()?;
            let lv = f.next().and_then(|x| x.trim().parse::<i32>().ok()).unwrap_or(1);
            if id > 0 { Some((id, lv)) } else { None }
        })
        .collect()
}

// 攻方出征队伍按阵位排卡（最多 3 张）。返回 (cards, uids, floors)：
// uids/floors 只覆盖真实武将（前段），补位卡没有对应武将。
// 详情面板固定读 3 个阵位（m_arrHeroName[1..3]），缺卡补 0 兵空卡，
// 否则客户端读 undefined 直接 TypeError，战报面板打不开。
pub(crate) fn attacker_cards(user: &UserCtx, team: i32) -> (Vec<BattleCard>, Vec<i32>, Vec<i32>) {
    let bing = user.build_level(30);
    let mut slots: Vec<(i32, i32)> = user
        .deploys
        .iter()
        .filter(|(s, _)| s / 10 == team)
        .copied()
        .collect();
    slots.sort_by_key(|(s, _)| *s);
    slots.truncate(3);
    let mut cards = Vec::new();
    let mut uids = Vec::new();
    let mut floors = Vec::new();
    for (_, uid) in &slots {
        if let Some(h) = user.heroes.iter().find(|h| h.uid == *uid) {
            let max = hero_max_hp(h, bing);
            let hp = hero_eff_hp(h, max);
            cards.push(BattleCard {
                hero_id: h.hero_id,
                level: h.level,
                advance: h.advance,
                awake: h.awake_state,
                hero_type: h.hero_type,
                hp_before: hp,
                hp_after: 0,
                wounded: 0,
                // 累计战斗伤兵（6p wounded_soldier「总伤兵」）：从 0 起累加
                // 各场损失。用户红线「总伤兵要与战果成比例」——不能用
                // 容量缺口 max-hp（兵营加成后 1 级将是 200，未打一仗先挂
                // 200 伤兵，又是「兵力是纸糊的吗」）。征兵补员池是
                // Hero.wounded（max-hp_cur，另一套语义），不进战报。
                wounded_total: 0,
            });
            uids.push(*uid);
            floors.push(hero_base_hp(h).min(max));
        }
    }
    while cards.len() < 3 {
        cards.push(BattleCard {
            hero_id: 100003,
            level: 0,
            advance: 0,
            awake: 0,
            hero_type: 1,
            hp_before: 0,
            hp_after: 0,
            wounded: 0,
            wounded_total: 0,
        });
        floors.push(0);
    }
    (cards, uids, floors)
}

// 某一波守军军队的战斗快照卡（wave 从 0 起）。多军地块（Lv6-9 按客户端
// DB_army_count 部署 2 支，即面板「守军强度 Lv.X x2」）逐波各打一支；
// 每卡兵力 = GARRISON_HP_PER_CARD[地等级]。
// 旧实现把同一张卡复制 3 份、总兵力均分成 66/68 这种碎数，且与原版
// DB_army_team 的队伍池完全不符——玩家反馈「卡牌兵力不对劲」正是此因。
pub(crate) fn defender_cards(wid: i32, wave: usize) -> Vec<BattleCard> {
    let def = crate::game::land::land_def(wid);
    let per = crate::game::land::GARRISON_HP_PER_CARD[((def.level - 1) as usize).min(8)];
    let army = def
        .garrison_armies
        .get(wave)
        .or_else(|| def.garrison_armies.last())
        .copied()
        .unwrap_or([(0, 0, 0, 0); 3]);
    army
        .iter()
        .filter(|c| c.0 > 0)
        .map(|c| BattleCard {
            hero_id: c.0,
            level: c.1,
            advance: c.2,
            awake: 0,
            hero_type: c.3,
            hp_before: per,
            hp_after: 0,
            wounded: per,
            wounded_total: per,
        })
        .collect()
}

// 旧档迁移：没有 battles.txt 时按已占土地合成历史快照（只保战报列表不丢，
// 不动当前兵力/伤兵），battleId = 占地下标 + 1，与旧版表行对齐。
// 攻方取实际出征最多的那支队伍；战后 = 战前、伤兵 0（历史细节不可考）。
pub(crate) fn synth_battle_record(user: &UserCtx, battle_id: i32, wid: i32, time: u32) -> BattleRecord {
    let mut best: (Vec<BattleCard>, Vec<i32>, Vec<i32>) = (Vec::new(), Vec::new(), Vec::new());
    for t in 1..=5 {
        let c = attacker_cards(user, t);
        if c.1.len() > best.1.len() {
            best = c;
        }
    }
    let mut atk = best.0;
    for c in atk.iter_mut() {
        c.hp_after = c.hp_before;
        c.wounded = 0;
        c.wounded_total = 0;
    }
    // 守军保持 defender_cards 的击溃预置：战后 0、伤兵=全部（迁移记录取
    // 第 1 波军队；多军地块的历史细节不可考）。
    // 旧迁移写成「战后=战前、伤兵 0」，用户看到「胜利掠夺成功」的战报
    // 里守军毫发无损，正是「战后兵力不对」的来源。
    let def = defender_cards(wid, 0);
    BattleRecord { battle_id, wid, time, atk, def, won: true, report_body: None }
}
