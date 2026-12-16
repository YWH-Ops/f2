// NPC 城池与天下大势（服务端权威）。
//
// 数据来源：data/npc_city.txt，由 _peek/gen_npc_cities.py 从客户端
// DB_world_city 生成（city_type 8=NPC城 9=NPC据点），城等级 = param % 100。
//
// 归属/耐久/守军状态存 <data_dir>/npc_city_state.txt：
//   wid \t owner_guild \t hp_cur \t dmg(gid:amount;...) \t chief_uid \t captured_at
//
// 战斗：客户端对 NPC 城发起的是普通 cmd 6（[wid,armyId]，要求已入会），
// 服务端在行军到期后调用 attack_city()：**一次出征逐波连打**。守军 = 主力
// 守军（CITY_MAIN_TEAMS 队，即面板「守军强度」，每波 1 队）+ 城防守军
// （城墙常驻，每波先打、满编重生、一直在）；灭掉一队主力后下一波又遇到
// 城防+主力，主力全灭后才扣耐久，破城按伤害最高公会归属。
//
// 天下大势：每州一条 1..13 的阶段链，条件简化为「本州已占 NPC 城数量 >=
// 阶段目标」，到点或达成后推进；871/872 回该州状态。
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::game::battle;
use crate::load::tables::GameData;
use crate::logic::{self, BattleCard, BattleRecord, UserCtx};

#[derive(Clone, Debug)]
pub struct City {
    pub wid: i32,
    pub city_type: i32,
    pub param: i32,
    pub level: i32,
    pub region: i32,
    pub facade: String,
    pub dur_max: i32,
    pub is_capital: bool,
    pub is_pass: bool,
}

static CITIES: OnceLock<HashMap<i32, City>> = OnceLock::new();

pub fn cities() -> &'static HashMap<i32, City> {
    CITIES.get_or_init(|| {
        let mut m = HashMap::new();
        let text = include_str!("../../data/npc_city.txt");
        for line in text.lines() {
            let l = line.split('#').next().unwrap_or("").trim();
            if l.is_empty() {
                continue;
            }
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 9 {
                continue;
            }
            let num = |i: usize| f[i].trim().parse::<i32>().unwrap_or(0);
            m.insert(
                num(0),
                City {
                    wid: num(0),
                    city_type: num(1),
                    param: num(2),
                    level: num(3),
                    region: num(4),
                    facade: f[5].to_string(),
                    dur_max: num(6),
                    is_capital: num(7) == 1,
                    is_pass: num(8) == 1,
                },
            );
        }
        m
    })
}

pub fn city(wid: i32) -> Option<&'static City> {
    cities().get(&wid)
}
pub fn is_city(wid: i32) -> bool {
    // npc_city.txt 同时包含 city_type=9 的普通资源地（约 3.7k 行）和
    // city_type=8 的 NPC 城池主体。前者必须允许 cmd 6 出征占领；
    // 只有后者以及明确的城池附属格走城池/特殊地形分支。
    cities().get(&wid).map(|c| c.city_type != 9).unwrap_or(false)
}

/// 城池附属格（DB_world_city 里 city_type 6=码头 7=NPC城墙）：NPC 城池
/// 主体四周的城墙/码头，原版不可作为普通地块占领/建塞，只随城池本身
/// 一起被攻打。列表由 _peek/gen_city_area_tiles.py 生成。
static CITY_AREA: OnceLock<HashSet<i32>> = OnceLock::new();

pub fn is_city_area(wid: i32) -> bool {
    CITY_AREA
        .get_or_init(|| {
            let mut m = HashSet::new();
            for line in include_str!("../../data/city_area_tiles.txt").lines() {
                let l = line.split('#').next().unwrap_or("").trim();
                if l.is_empty() {
                    continue;
                }
                let f: Vec<&str> = l.split('\t').collect();
                if let Ok(w) = f[0].trim().parse::<i32>() {
                    m.insert(w);
                }
            }
            m
        })
        .contains(&wid)
}

#[derive(Clone, Debug, Default)]
pub struct CityState {
    pub wid: i32,
    pub owner: i32,
    pub hp: i32,
    pub dmg: Vec<(i32, i64)>,
    pub chief: u32,
    pub captured_at: u64,
    /// **主力守军**剩余千分比（1000 = 满编）。每全歼 1 队主力扣一格，
    /// 清零前耐久不动；随时间自动修复（20 分钟回满）。城防不在此列。
    pub guard_pm: i32,
    /// 上次结算修复的时间戳。读取时按 (now - repair_at) 懒计算耐久/守军回复。
    pub repair_at: u64,
}

/// 耐久从 0 回满所需秒数（40 分钟）。
pub const DUR_REPAIR_SECS: u64 = 40 * 60;
/// 守军从 0 回满所需秒数（20 分钟）。
pub const GUARD_REPAIR_SECS: u64 = 20 * 60;

fn state_path(dir: &str) -> String {
    format!("{dir}/npc_city_state.txt")
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 懒修复：按经过的时间把耐久和守军往上补。所有城池通用（含已被公会占领的），
/// 因为 `load_states` 是攻城/地图下发的唯一入口，任何一次读取都会顺带结算。
/// 耐久按 `dur_max / 40min` 线性恢复，守军按 20min 回满；都封顶。
fn repair_states(states: &mut HashMap<i32, CityState>, now: u64) {
    for s in states.values_mut() {
        if s.repair_at == 0 {
            s.repair_at = now;
            continue;
        }
        let dt = now.saturating_sub(s.repair_at);
        if dt == 0 {
            continue;
        }
        if let Some(c) = city(s.wid) {
            if s.hp < c.dur_max {
                let step = (c.dur_max as u64).saturating_mul(dt) / DUR_REPAIR_SECS;
                let add = (step as i32).max(0).max(1);
                s.hp = (s.hp.saturating_add(add)).min(c.dur_max);
            }
            if s.guard_pm < 1000 {
                let step = (1000u64.saturating_mul(dt) / GUARD_REPAIR_SECS) as i32;
                s.guard_pm = s.guard_pm.saturating_add(step.max(1)).min(1000);
            }
        }
        s.repair_at = now;
    }
}

fn load_states(dir: &str) -> HashMap<i32, CityState> {
    let mut m = HashMap::new();
    let Ok(text) = std::fs::read_to_string(state_path(dir)) else {
        return m;
    };
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 6 {
            continue;
        }
        let dmg = f[3]
            .split(';')
            .filter_map(|p| {
                let (g, v) = p.split_once(':')?;
                Some((g.parse().ok()?, v.parse().ok()?))
            })
            .collect();
        let wid = f[0].parse().unwrap_or(0);
        let captured_at = f[5].parse().unwrap_or(0);
        m.insert(
            wid,
            CityState {
                wid,
                owner: f[1].parse().unwrap_or(0),
                hp: f[2].parse().unwrap_or(0),
                dmg,
                chief: f[4].parse().unwrap_or(0),
                captured_at,
                // 老存档只有 6 列：守军视为满编，修复基线取攻陷时间（没攻陷过则取当前）。
                guard_pm: f.get(6).and_then(|v| v.parse().ok()).unwrap_or(1000),
                repair_at: f.get(7).and_then(|v| v.parse().ok()).unwrap_or(captured_at),
            },
        );
    }
    repair_states(&mut m, now_secs());
    m
}

fn save_states(dir: &str, states: &HashMap<i32, CityState>) {
    let mut out =
        String::from("# wid\towner_guild\thp_cur\tdmg\tchief_uid\tcaptured_at\tguard_pm\trepair_at\n");
    let mut keys: Vec<&i32> = states.keys().collect();
    keys.sort();
    for w in keys {
        let s = &states[w];
        let dmg = s
            .dmg
            .iter()
            .map(|(g, v)| format!("{g}:{v}"))
            .collect::<Vec<_>>()
            .join(";");
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            s.wid, s.owner, s.hp, dmg, s.chief, s.captured_at, s.guard_pm, s.repair_at
        ));
    }
    let _ = std::fs::write(state_path(dir), out);
}

pub fn state(dir: &str, wid: i32) -> CityState {
    let c = city(wid);
    load_states(dir).remove(&wid).unwrap_or_else(|| CityState {
        wid,
        owner: 0,
        hp: c.map(|c| c.dur_max).unwrap_or(500),
        dmg: Vec::new(),
        chief: 0,
        captured_at: 0,
        guard_pm: 1000,
        repair_at: now_secs(),
    })
}

pub fn owned_by_guild(dir: &str, gid: i32) -> Vec<(City, CityState)> {
    let states = load_states(dir);
    let mut out = Vec::new();
    for s in states.values().filter(|s| s.owner == gid) {
        if let Some(c) = city(s.wid) {
            out.push((c.clone(), s.clone()));
        }
    }
    out.sort_by_key(|(c, _)| c.wid);
    out
}

pub fn owned_count_in_region(dir: &str, region: i32) -> usize {
    let states = load_states(dir);
    states
        .values()
        .filter(|s| s.owner > 0)
        .filter(|s| city(s.wid).map(|c| c.region == region).unwrap_or(false))
        .count()
}

/// 城池守军口径（与客户端一致）：
///
///   * **主力守军**：`CITY_MAIN_TEAMS[城等级-1]` 队（Lv10 首府 60、Lv9 城 45…），
///     面板「守军强度」显示的就是这个**队数**（`DB_army_count[param].count`，
///     MiniMap 用 count/count），不是兵力。逐波迎战，每波 1 队，灭一队少一队。
///   * **城防守军**：城墙常驻守军，每波**先打**、一直在（像可重生的怪），直到
///     耐久拆完才消失；它不计入「守军强度」的队数。
///   * 每波编成 = 城防（前） + 主力（后）；**主力全灭前耐久不动**，全灭后才拆耐久。
///
/// 每队英雄卡数取 `GARRISON_CARDS_PER_TEAM`，每卡兵力 `GARRISON_HP_PER_CARD`。
fn city_team_cards(c: &City, team: [(i32, i32, i32, i32); 3], hp: i32) -> Vec<BattleCard> {
    let idx = ((c.level - 1) as usize).min(crate::game::land::GARRISON_CARDS_PER_TEAM.len() - 1);
    let n_cards = crate::game::land::GARRISON_CARDS_PER_TEAM[idx] as usize;
    let mut out = Vec::with_capacity(n_cards);
    for k in 0..n_cards {
        let card = team[k.min(team.len() - 1)];
        if card.0 <= 0 {
            continue;
        }
        out.push(BattleCard {
            hero_id: card.0,
            level: (c.level * 5).max(1),
            advance: card.2,
            awake: 0,
            hero_type: card.3,
            hp_before: hp,
            hp_after: 0,
            wounded: 0,
            wounded_total: hp,
        });
    }
    out
}

/// 本波出阵：城防守军 1 队（前） + 主力守军 1 队（后，`guard_pm > 0` 时）。
/// `guard_pm` = 主力守军剩余千分比（1000 = 满编）。
fn city_wave(c: &City, guard_pm: i32) -> (Vec<BattleCard>, Vec<BattleCard>) {
    let idx = ((c.level - 1) as usize).min(crate::game::land::GARRISON_HP_PER_CARD.len() - 1);
    let per = crate::game::land::GARRISON_HP_PER_CARD[idx];
    let pool = crate::game::land::GARRISON_TEAMS[idx];
    let wid = c.wid.unsigned_abs() as usize;
    let mut wall = city_team_cards(c, pool[wid % pool.len()], per);
    if wall.is_empty() {
        // 队伍池全空时保底 1 张，避免「无守军」。
        wall.push(BattleCard {
            hero_id: 100178,
            level: (c.level * 5).max(1),
            advance: 0,
            awake: 0,
            hero_type: 3,
            hp_before: per,
            hp_after: 0,
            wounded: 0,
            wounded_total: per,
        });
    }
    let main = if guard_pm > 0 {
        city_team_cards(c, pool[(wid + 1) % pool.len()], per)
    } else {
        Vec::new()
    };
    (wall, main)
}

#[cfg(test)]
#[allow(dead_code)]
fn city_defenders(c: &City, guard_pm: i32) -> Vec<BattleCard> {
    let (w, m) = city_wave(c, guard_pm);
    let mut out = w;
    out.extend(m);
    out
}

/// 主力守军队数上限（面板「守军强度」的 N）。
pub fn city_main_teams(c: &City) -> i32 {
    crate::game::land::CITY_MAIN_TEAMS[((c.level - 1).clamp(0, 9)) as usize]
}

/// 主力队数折算：本波全歼 1 队主力则扣 `ceil(1000/teams)` 千分比，
/// 不足一格时直接归零。用 ceil 是必要的——60 队若按 1000/60=16 扣，
/// 60 波只扣到 40，永远清不完。
fn advance_guard(guard_pm: i32, teams: i32, main_dead: bool) -> i32 {
    if !main_dead {
        return guard_pm;
    }
    let step = ((1000 + teams.max(1) - 1) / teams.max(1)).max(1);
    if guard_pm <= step {
        0
    } else {
        guard_pm - step
    }
}

/// 城池详情面板（cmd 21 GET_FIELD_INFO）要用的守军/耐久。
///
/// 必须按 **npc_city 表**算，不能落到资源地公式：旧实现一律走
/// `land::land_def(wid)`，于是 (626,626) 那座 Lv10 首府（wid 6260626）被算成
/// 「铁矿地 Lv4」，面板「守军强度」显示 5000/5000 —— 那个 5000 是 Lv4 野地的
/// 满编守军，跟这座城毫无关系。城面板显示的就是这对「当前/上限」数字。
///
/// 「守军强度」= **主力守军队数**（不是兵力）：上限 `CITY_MAIN_TEAMS`，
/// 当前按 `guard_pm` 折算。
pub fn city_panel(dir: &str, wid: i32) -> Option<(i32, i32, i32, i32)> {
    if !is_city(wid) {
        return None;
    }
    let c = city(wid)?;
    let st = state(dir, wid);
    let max = city_main_teams(c);
    let cur = ((st.guard_pm.max(0) as f64 / 1000.0) * max as f64).round() as i32;
    Some((cur.clamp(0, max), max, st.hp, c.dur_max))
}

pub(crate) fn fighters_from(user: &UserCtx, cards: &[BattleCard]) -> Vec<battle::Fighter> {    let gd = GameData::get();
    let mut out = Vec::new();
    for (i, c) in cards.iter().enumerate() {
        let h = user.heroes.iter().find(|h| h.hero_id == c.hero_id);
        let (attack, defense, intel, speed) = h
            .and_then(|h| gd.battle_hero(h.hero_id).map(|b| (h, b)))
            .map(|(h, b)| {
                let lv = (h.level - 1).max(0);
                (
                    (b.attack_base + b.attack_grow * lv) / 100 + h.attack_add,
                    (b.defence_base + b.defence_grow * lv) / 100 + h.defence_add,
                    (b.intel_base + b.intel_grow * lv) / 100 + h.intel_add,
                    (b.speed_base + b.speed_grow * lv) / 100 + h.speed_add,
                )
            })
            .unwrap_or((40, 40, 40, 40));
        out.push(battle::Fighter {
            slot: i as i32 + 1,
            hero_id: c.hero_id,
            level: c.level,
            hero_type: c.hero_type,
            hp: c.hp_before,
            wounded_total: c.wounded_total,
            attack,
            defense,
            intellect: intel,
            speed,
            skills: Vec::new(),
        });
    }
    out
}

fn fighters_for_def(cards: &[BattleCard]) -> Vec<battle::Fighter> {
    let gd = GameData::get();
    let mut out = Vec::new();
    for (j, c) in cards.iter().enumerate() {
        let (attack, defense, intel, speed) = gd
            .battle_hero(c.hero_id)
            .map(|b| {
                let lv = (c.level - 1).max(0);
                (
                    (b.attack_base + b.attack_grow * lv) / 100,
                    (b.defence_base + b.defence_grow * lv) / 100,
                    (b.intel_base + b.intel_grow * lv) / 100,
                    (b.speed_base + b.speed_grow * lv) / 100,
                )
            })
            .unwrap_or((60, 60, 60, 60));
        out.push(battle::Fighter {
            slot: j as i32 + 4,
            hero_id: c.hero_id,
            level: c.level,
            hero_type: c.hero_type,
            hp: c.hp_before,
            wounded_total: c.wounded_total,
            attack,
            defense,
            intellect: intel,
            speed,
            skills: Vec::new(),
        });
    }
    out
}

/// 对城池发起一次进攻：**一次出征逐波连打**，返回每波一条战报与是否攻破。
/// 调用方负责把 BattleRecord 逐条落盘（append_battle）并推 2008/90005。
///
/// 波次循环（率土那套）：
///   每波 = 城防守军（先）+ 主力守军 1 队（后）。城防像可重生的怪，每波满编
///   重生（退出去进来还在）；主力灭一队少一队。城防没灭就碰不到主力；本波
///   城防 + 主力都灭 → 下一波，任一场没灭 → 出征结束（留残局下次再来）。
///   主力全灭（guard_pm 归零）后每波只剩城防，此时才开始按攻方存活兵力拆
///   耐久，耐久归零才占领。
pub fn attack_city(
    dir: &str,
    user: &mut UserCtx,
    wid: i32,
    now: u64,
) -> Option<(Vec<BattleRecord>, bool, i32)> {
    attack_city_with_team(dir, user, wid, 1, now)
}

/// 指定出战队伍的攻城。公会任务的主力/攻城分档必须按队结算，不能混用第 1 队。
pub fn attack_city_with_team(
    dir: &str,
    user: &mut UserCtx,
    wid: i32,
    team: i32,
    now: u64,
) -> Option<(Vec<BattleRecord>, bool, i32)> {
    let c = city(wid)?.clone();
    let gid = user.guild_id;
    if gid <= 0 {
        return None;
    }
    // 已经是自家公会的城：不再重复结算（避免指令成员反复"占领"同一座城）。
    let st0 = state(dir, wid);
    if st0.owner == gid {
        return None;
    }
    let (mut atk, _uids, _floors) = logic::attacker_cards(user, team);
    if atk.is_empty() {
        return None;
    }
    let siege_value = crate::flow::army_eval::team_stats(user, team)
        .map(|s| s.destroy.max(0) as i64)
        .unwrap_or(0);
    let teams = city_main_teams(&c);
    let mut guard_pm = st0.guard_pm.clamp(0, 1000);
    let mut hp_cur = st0.hp;
    let mut dmg_by_gid: i64 = 0;
    let mut captured = false;
    let mut recs: Vec<BattleRecord> = Vec::new();
    let seed = now ^ ((wid as u64) << 9);
    let n_atk = atk.len();
    let apply = |cards: &mut [BattleCard], out: &battle::Outcome, base: usize| {
        for (j, card) in cards.iter_mut().enumerate() {
            let k = base + j;
            card.hp_after = out.hp_after.get(k).copied().unwrap_or(0);
            card.wounded = out.wounded.get(k).copied().unwrap_or(0);
            card.wounded_total = out.wounded_total.get(k).copied().unwrap_or(0);
        }
    };
    // 兜底上限：60 队主力 + 全灭后拆耐久，正常远小于 400 波。
    for _wave in 0..400 {
        let (mut wall, mut main) = city_wave(&c, guard_pm);
        let mut def = wall.clone();
        def.extend(main.clone());
        // 战斗引擎按客户端 3v3 阵位设计（BattleAnimationData.m_arrHeroName 8 槽，
        // 本服 3 槽），单场最多 6 个单位。城防 + 主力合计最多 6 张守军卡，
        // 必须分场：先城防（3 张），城防全灭后攻方**带伤**进入主力场（3 张）。
        // 场 1：城防守军（每波满编重生）。
        let wall_out = crate::game::combat::simulate(&fighters_from(user, &atk), &fighters_for_def(&wall), seed);
        apply(&mut atk, &wall_out, 0);
        apply(&mut wall, &wall_out, n_atk);
        let wall_dead = wall.iter().map(|c| c.hp_after.max(0) as i64).sum::<i64>() <= 0;
        let mut body = wall_out.body;
        let mut won = wall_out.won;
        let mut main_dead = false;
        if wall_dead && !main.is_empty() {
            // 场 2：主力守军 1 队，攻方带伤（hp_before 换成上一场战后兵力）。
            for c in atk.iter_mut() {
                c.hp_before = c.hp_after.max(0);
            }
            let main_out = crate::game::combat::simulate(
                &fighters_from(user, &atk),
                &fighters_for_def(&main),
                seed ^ 0x5DEE_CE66D,
            );
            apply(&mut atk, &main_out, 0);
            apply(&mut main, &main_out, n_atk);
            if !body.is_empty() {
                body.push('#');
            }
            body.push_str(&main_out.body);
            won = main_out.won;
            main_dead = main.iter().map(|c| c.hp_after.max(0) as i64).sum::<i64>() <= 0;
        } else {
            // 城防没清掉就碰不到主力：主力卡按未参战处理，别在战报里显示成 0 兵。
            for c in main.iter_mut() {
                c.hp_after = c.hp_before;
            }
        }
        recs.push(BattleRecord {
            battle_id: 0,
            wid,
            time: now as u32,
            atk: atk.clone(),
            def: def.clone(),
            won,
            report_body: Some(body),
        });
        // 全歼 1 队主力 → 队数 -1；主力全灭前耐久不动，全灭后才拆耐久。
        if main_dead {
            guard_pm = advance_guard(guard_pm, teams, true);
        }
        let atk_alive: i64 = atk.iter().map(|c| c.hp_after.max(0) as i64).sum();
        if guard_pm <= 0 && atk_alive > 0 {
            // 耐久伤害按本队英雄攻城值之和（DB_hero.destroy_base/destroy_grow + 加成）。
            // 没有攻城值时退回存活兵力 1/2，避免 0 伤害卡死。
            let dmg = if siege_value > 0 {
                siege_value.clamp(1, i64::MAX / 2) as i32
            } else {
                (atk_alive / 2).max(1) as i32
            };
            hp_cur = (hp_cur - dmg).max(0);
            dmg_by_gid += dmg as i64;
            if hp_cur <= 0 {
                captured = true;
                break;
            }
        }
        // 连打终止：攻方全灭 / 城防没灭 / 主力没灭（留残局，下次出征再来）。
        if atk_alive <= 0 || !wall_dead || (!main_dead && guard_pm > 0) {
            break;
        }
    }
    // 攻方战损写回武将（与地块战一致：重伤 60s，兵力保底 base）。
    let bing_lv = user.build_level(30);
    for (i, uid) in _uids.iter().enumerate() {
        if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == *uid) {
            let max = logic::hero_max_hp(h, bing_lv);
            h.hp_cur = atk[i].hp_after.clamp(logic::hero_base_hp(h).min(max), max);
            h.wounded = (max - h.hp_cur).max(0);
            h.hurt_end = now as u32 + 60;
        }
    }
    let mut states = load_states(dir);
    let st = states.entry(wid).or_insert_with(|| CityState {
        wid,
        owner: 0,
        hp: c.dur_max,
        dmg: Vec::new(),
        chief: 0,
        captured_at: 0,
        guard_pm: 1000,
        repair_at: now,
    });
    st.guard_pm = guard_pm;
    st.repair_at = now;
    st.hp = hp_cur;
    if dmg_by_gid > 0 {
        if let Some(e) = st.dmg.iter_mut().find(|(g, _)| *g == gid) {
            e.1 += dmg_by_gid;
        } else {
            st.dmg.push((gid, dmg_by_gid));
        }
    }
    if captured {
        let winner = st
            .dmg
            .iter()
            .max_by_key(|(_, v)| *v)
            .map(|(g, _)| *g)
            .unwrap_or(gid);
        st.owner = winner;
        st.chief = user.user_id as u32;
        st.captured_at = now;
        st.hp = c.dur_max;
        // 换主人后守军重建为满编（原版城被攻下后守军重排）。
        st.guard_pm = 1000;
        st.dmg.clear();
    }
    let hp_final = st.hp;
    save_states(dir, &states);
    Some((recs, captured, hp_final.max(0)))
}

/// 给 135 用的 pb：GuildNpcCityList{ repeated GuildNpcCityInfo }。
pub fn guild_city_list_pb(dir: &str, gid: i32) -> Vec<u8> {
    let mut out = Vec::new();
    for (c, _s) in owned_by_guild(dir, gid) {
        crate::exec::pb::message(&mut out, 1, |b| {
            crate::exec::pb::string(b, 1, &format!("Lv.{} 城池", c.level));
            crate::exec::pb::uint32(b, 2, city_type_code(&c));
            crate::exec::pb::uint32(b, 3, c.region.max(1) as u32);
            crate::exec::pb::uint32(b, 4, c.wid as u32);
        });
    }
    crate::exec::pb::snappy_compress(&out)
}

pub fn city_type_code(c: &City) -> u32 {
    if c.param == 10110 {
        0 // 国都
    } else if c.is_capital {
        1 // 州首府
    } else if c.is_pass {
        4 // 关隘
    } else {
        2 // 郡城/县城
    }
}

/// 城池归属人 uid：优先 chief（攻城者），否则公会会长。
/// 客户端 TerrainData.getRelationship 用 userId 判「野/自己/盟友/敌人」，
/// 服务端以前写死 0，导致已归属的城在大地图和详情里永远显示「野」。
fn owner_uid_with(s: &CityState, leader: &std::collections::HashMap<i32, u32>) -> u32 {
    if s.chief > 0 {
        return s.chief;
    }
    if s.owner > 0 {
        return leader.get(&s.owner).copied().unwrap_or(0);
    }
    0
}

fn leader_map(dir: &str) -> std::collections::HashMap<i32, u32> {
    crate::game::guild::all_guilds(dir)
        .into_iter()
        .map(|g| (g.id, g.leader_uid))
        .collect()
}

/// 客户端州/世界小地图对 city_type 9（NPC 要塞）一律画成绿色「我方城市」，
/// 不看归属。所以非「我方公会」的要塞不能下发 Tb_world_city 行，否则别人
/// 的城（以及野要塞）会全被画成自己的。省略行是安全的：城池的名字/等级/
/// 耐久上限客户端有静态 DB_world_city 兜底，耐久值 LandUtil.getDurabilityInfo
/// 也会回退到静态表。
fn stronghold_visible(city_type: i32, owner: i32, viewer_gid: i32) -> bool {
    if city_type != 9 {
        return true;
    }
    viewer_gid > 0 && owner == viewer_gid
}

/// 2008 packet[0] 用的城池归属人登记串：`,uid,gid,0,0,...`。
/// 客户端 TerrainData.receivePostMapData 用 packet[2] 第 4 字段当 building 的
/// userId，再用 packet[0] 查 union_id；不登记就查不到公会，显示不出公会名。
pub fn city_users_json(dir: &str, region: i32, viewer_uid: u32) -> String {
    let leader = leader_map(dir);
    let mut out = String::new();
    let mut seen: Vec<u32> = vec![viewer_uid];
    for s in load_states(dir).values() {
        if s.owner <= 0 {
            continue;
        }
        let Some(c) = city(s.wid) else { continue };
        if c.region != region {
            continue;
        }
        let uid = owner_uid_with(s, &leader);
        if uid == 0 || seen.contains(&uid) {
            continue;
        }
        seen.push(uid);
        out.push_str(&format!(",{uid},{},0,0", s.owner));
    }
    out
}

/// 2008 / Tb_world_city 行：已归属的城池（type 8/9，union_id=公会）。
pub fn owned_rows_json(dir: &str, region: i32, viewer_gid: i32) -> String {
    let mut out = String::new();
    let leader = leader_map(dir);
    for s in load_states(dir).values() {
        let Some(c) = city(s.wid) else { continue };
        if c.region != region {
            continue;
        }
        // 只推"有变化"的城：已归属，或正在被打（耐久下降）。
        if s.owner == 0 && s.hp >= c.dur_max {
            continue;
        }
        if !stronghold_visible(c.city_type, s.owner, viewer_gid) {
            continue;
        }
        let uid = owner_uid_with(s, &leader);
        out.push_str(&city_row_json(c, s.owner, s.hp, s.repair_at, uid));
    }
    out
}

/// 心跳补推用：视野矩形内「有变化」的城（被打过、残编守军、已归属）。
/// 客户端只有收到新的 Tb_world_city 行才会刷新耐久条，光靠服务端懒修复
/// 是看不见的；按变化量筛选后一次几十行，30 秒一次的开销可以忽略。
#[allow(dead_code)] // 心跳增量推城行：性能优化，未启用
pub fn changed_rows_rect(dir: &str, r: (i32, i32, i32, i32), viewer_gid: i32) -> String {
    changed_rows_filtered(dir, Some(r), viewer_gid)
}

/// 全服「有变化」的城。状态行本身只有几十条，心跳直接全推，避免玩家镜头
/// 没扫到的城（比如别人打下来的首府）永远不刷新。
pub fn changed_rows_all(dir: &str, viewer_gid: i32) -> String {
    changed_rows_filtered(dir, None, viewer_gid)
}

fn changed_rows_filtered(
    dir: &str,
    r: Option<(i32, i32, i32, i32)>,
    viewer_gid: i32,
) -> String {
    let mut out = String::new();
    let states = load_states(dir);
    let leader = leader_map(dir);
    for (wid, s) in states.iter() {
        let Some(c) = city(*wid) else { continue };
        if let Some(r) = r {
            let (x, y) = (*wid / 10000, *wid % 10000);
            if x < r.0 || x > r.1 || y < r.2 || y > r.3 {
                continue;
            }
        }
        // 满血 + 满编 + 无主 = 没变化，不推。
        if s.owner == 0 && s.hp >= c.dur_max && s.guard_pm >= 1000 {
            continue;
        }
        if !stronghold_visible(c.city_type, s.owner, viewer_gid) {
            continue;
        }
        let uid = owner_uid_with(s, &leader);
        out.push_str(&city_row_json(c, s.owner, s.hp, s.repair_at, uid));
    }
    out
}

/// Tb_world_city 单行。`durability_time` 传上次结算时间：客户端会用它做
/// 本地耐久恢复动画（`getIntervalData(time, 172800, max)`），传 0 会被
/// 算成「早已回满」而把进度条顶到 100%。
fn city_row_json(c: &City, owner: i32, hp: i32, repair_at: u64, uid: u32) -> String {
    format!(
        ",[2,\"Tb_world_city\",{{\"wid\":{},\"city_type\":{},\"state\":0,\"building\":0,\"end_time\":0,\"build_time\":0,\"userid\":{},\"union_id\":{},\"name\":\"Lv.{} 城池\",\"belong_city\":0,\"param\":{},\"durability_cur\":{},\"durability_max\":{},\"protect_end_time\":0,\"guard_end_time\":0,\"region\":{},\"facade\":\"{}\",\"durability_time\":{}}}]",
        c.wid,
        c.city_type,
        uid,
        owner,
        c.level,
        c.param,
        hp.max(0),
        c.dur_max,
        c.region,
        c.facade,
        repair_at
    )
}

/// 2008 世界视图里的城池行（已归属的，按 city_type 8/9 画）。
pub fn view_rows(dir: &str, region: i32) -> String {
    let leader = leader_map(dir);
    let mut out = String::new();
    for s in load_states(dir).values().filter(|s| s.owner > 0) {
        let Some(c) = city(s.wid) else { continue };
        if c.region != region {
            continue;
        }
        let uid = owner_uid_with(s, &leader);
        out.push_str(&format!(
            ",{},{},{},{},\"\",0,0,0,0,0,0",
            c.wid / 10000,
            c.wid % 10000,
            c.city_type,
            uid
        ));
    }
    out
}

/// 2008 世界视图里的城池行（按请求矩形过滤），供客户端拖动镜头时使用。
pub fn view_rows_rect(
    dir: &str,
    _region: i32,
    r: (i32, i32, i32, i32),
    viewer_gid: i32,
) -> Vec<(String, u32, i32)> {
    let states = load_states(dir);
    let leader = leader_map(dir);
    let mut out = Vec::new();
    // 客户端大地图是连续世界坐标，镜头能拖到任意格；画城只看服务端下发的
    // building 三元组（TerrainData.receivePostMapData → addBuilding），本地
    // DB_world_city 无「按表自动画全部城」兜底。所以必须按【视野矩形】下发
    // 落域内所有城，不能按玩家 region 过滤——AI 主城那片 (600~760) 的城属于
    // region 1/3，按 region 过滤会全部漏掉，客户端就画出空地。
    // 第 4 字段是 userId：客户端用它当 building 归属人，再用 packet[0] 查
    // union_id。写死 0 会让已归属的城在大地图/详情里显示「野」。
    for (wid, c) in cities().iter() {
        let (x, y) = (*wid / 10000, *wid % 10000);
        if x < r.0 || x > r.1 || y < r.2 || y > r.3 {
            continue;
        }
        let s = states.get(wid);
        let uid = s.map(|s| owner_uid_with(s, &leader)).unwrap_or(0);
        let gid = s.map(|s| s.owner).unwrap_or(0);
        // 与 Tb_world_city 行同一口径：客户端对 city_type 9 一律画绿色
        // 「我方城市」，不看归属。野/别人的要塞若进了 2008 的领土行和建筑
        // 三元组，全图会变成己方要塞，所以这里必须先过滤掉（建筑侧
        // building_triples_rect 用同一条件，否则有模型没行）。
        if !stronghold_visible(c.city_type, gid, viewer_gid) {
            continue;
        }
        out.push((
            format!("{x},{y},{},{uid},\"\",0,0,0,0,0,0", c.city_type),
            uid,
            gid,
        ));
    }
    out
}

/// 2008 packet[3]（扁平建筑数组）所需的城池贴图三元组。
pub fn building_triples_rect(
    dir: &str,
    _region: i32,
    r: (i32, i32, i32, i32),
    viewer_gid: i32,
) -> Vec<(i32, i32, String)> {
    let states = load_states(dir);
    let mut out = Vec::new();
    // 同 view_rows_rect：只按视野矩形下发，不做 region 过滤。facade 来自
    // 客户端 DB_world_city 导出表，客户端 addBuilding 靠它画城池模型。
    // type 9 的可见性与领土行保持一致（野/别人的要塞不画），否则地图上会
    // 出现一片点不进去的绿色「我方城市」。
    for (wid, c) in cities().iter() {
        let (x, y) = (*wid / 10000, *wid % 10000);
        if x < r.0 || x > r.1 || y < r.2 || y > r.3 {
            continue;
        }
        let owner = states.get(wid).map(|s| s.owner).unwrap_or(0);
        if !stronghold_visible(c.city_type, owner, viewer_gid) {
            continue;
        }
        out.push((x, y, c.facade.clone()));
    }
    out
}

/// Tb_world_city 城池行（按矩形过滤）。
pub fn owned_rows_json_rect(
    dir: &str,
    _region: i32,
    r: (i32, i32, i32, i32),
    viewer_gid: i32,
) -> String {
    let mut out = String::new();
    let states = load_states(dir);
    let leader = leader_map(dir);
    // 全部 NPC 城都发 Tb_world_city 行；没有 state 记录的按「未占领 + 满血」处理。
    // 只按视野矩形下发，不做 region 过滤（大地图连续坐标，镜头可拖到任意格）。
    for (wid, c) in cities().iter() {
        let (x, y) = (*wid / 10000, *wid % 10000);
        if x < r.0 || x > r.1 || y < r.2 || y > r.3 {
            continue;
        }
        let (owner, hp, rep) = states
            .get(wid)
            .map(|s| (s.owner, s.hp, s.repair_at))
            .unwrap_or((0, c.dur_max, 0));
        // 野/别人的要塞不下发：客户端小地图把 type9 一律画成绿色「我方城市」。
        if !stronghold_visible(c.city_type, owner, viewer_gid) {
            continue;
        }
        let uid = states
            .get(wid)
            .map(|s| owner_uid_with(s, &leader))
            .unwrap_or(0);
        out.push_str(&city_row_json(c, owner, hp, rep, uid));
    }
    out
}

// ---------------------------------------------------------------------------
// 天下大势（每州一条 1..13 链）
// ---------------------------------------------------------------------------

/// 13 个阶段的目标值（本州已占 NPC 城数量）。原版 condition 复杂且依赖
/// 全服数据，这里取「逐阶段提高攻城数量」的可玩近似，AI 据此组织战役。
const PHASE_TARGETS: [usize; 13] = [0, 1, 2, 3, 5, 8, 12, 16, 20, 25, 30, 40, 50];

fn progress_path(dir: &str) -> String {
    format!("{dir}/progress_state.txt")
}

#[allow(dead_code)] // 表/协议保留字段：解析时填充，当前链路不读；删掉会丢原始数据
pub struct Progress {
    pub region: i32,
    pub phase: u32,
    pub value: usize,
    pub target: usize,
    pub started: u64,
    pub end_time: u64,
}

fn load_progress(dir: &str) -> HashMap<i32, (u32, u64, u64)> {
    let mut m = HashMap::new();
    let Ok(text) = std::fs::read_to_string(progress_path(dir)) else {
        return m;
    };
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 4 {
            continue;
        }
        if let (Ok(r), Ok(p), Ok(s), Ok(e)) = (
            f[0].parse::<i32>(),
            f[1].parse::<u32>(),
            f[2].parse::<u64>(),
            f[3].parse::<u64>(),
        ) {
            m.insert(r, (p, s, e));
        }
    }
    m
}

fn save_progress(dir: &str, m: &HashMap<i32, (u32, u64, u64)>) {
    let mut out = String::from("# region\tphase\tstarted_at\tend_time\n");
    let mut keys: Vec<&i32> = m.keys().collect();
    keys.sort();
    for r in keys {
        let (p, s, e) = m[r];
        out.push_str(&format!("{r}\t{p}\t{s}\t{e}\n"));
    }
    let _ = std::fs::write(progress_path(dir), out);
}

/// 读当前阶段（必要时推进）。`now` 到期也会推进，避免卡死。
pub fn progress(dir: &str, region: i32, now: u64) -> Progress {
    let mut all = load_progress(dir);
    let captured = owned_count_in_region(dir, region);
    let e = all.entry(region).or_insert((1, now, now + 300));
    loop {
        let idx = ((*e).0 as usize - 1).min(PHASE_TARGETS.len() - 1);
        let target = PHASE_TARGETS[idx];
        // phase 1 是发育期（目标 0），只按时间推进（5 分钟），避免开局就空转。
        let reached = target > 0 && captured >= target;
        let expired = now >= (*e).2;
        if (reached || expired) && idx + 1 < PHASE_TARGETS.len() {
            (*e).0 += 1;
            (*e).1 = now;
            (*e).2 = now + 86_400;
        } else {
            break;
        }
    }
    let (phase, started, end_time) = *e;
    save_progress(dir, &all);
    let idx = (phase as usize - 1).min(PHASE_TARGETS.len() - 1);
    Progress {
        region,
        phase,
        value: captured,
        target: PHASE_TARGETS[idx],
        started,
        end_time,
    }
}

/// 871：该州一条进度对象。
pub fn progress_json(dir: &str, region: i32, now: u64) -> String {
    let p = progress(dir, region, now);
    format!(
        "[{{\"id\":{},\"progress_id\":{},\"region\":{},\"state\":0,\"value\":{},\"record\":\"[{}]\",\"end_time\":{}}}]",
        region * 1000 + p.phase as i32,
        p.phase,
        region,
        p.value,
        p.value,
        p.end_time
    )
}

/// 阶段目标：给 AI 总指挥选城（首府优先，其次最近的未占城）。
pub fn phase_target_city(dir: &str, region: i32, now: u64) -> Option<City> {
    let p = progress(dir, region, now);
    let states = load_states(dir);
    let cap_first = p.phase >= 4;
    let mut cands: Vec<&City> = cities()
        .values()
        .filter(|c| c.region == region && states.get(&c.wid).map(|s| s.owner).unwrap_or(0) == 0)
        .collect();
    if cands.is_empty() {
        return None;
    }
    cands.sort_by_key(|c| {
        let cap = if c.is_capital { 0 } else { 1 };
        (if cap_first { cap } else { 0 }, c.level, c.wid)
    });
    cands.first().map(|c| (*c).clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn city_table_loads() {
        assert!(cities().len() > 3000);
        let c = cities().values().next().unwrap();
        assert!(c.level >= 1);
    }

    #[test]
    fn resource_rows_are_not_city_targets() {
        // 6870624 / 6460622 是主城 6660624 附近的普通资源地。
        assert_eq!(city(6870624).map(|c| c.city_type), Some(9));
        assert!(!is_city(6870624));
        assert!(!is_city(6460622));
        assert!(city_panel("target/resource_panel_test", 6460622).is_none());
    }

    #[test]
    fn progress_advances_with_cities() {
        let dir = crate::testutil::tmp("sd_prog");
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_str().unwrap();
        let p = progress(d, 5, 1000);
        assert_eq!(p.phase, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn synthetic(level: i32, city_type: i32, capital: bool) -> City {
        City {
            wid: 1234567,
            city_type,
            param: level,
            level,
            region: 10,
            facade: String::new(),
            dur_max: 0,
            is_capital: capital,
            is_pass: false,
        }
    }

    /// 野/别人的要塞不能进 2008：客户端州图对 city_type 9 一律画绿色
    /// 「我方城市」，不看 union_id。领土行和建筑三元组必须同口径过滤，
    /// 否则整张州图会铺满没占领的绿旗。
    #[test]
    fn unowned_strongholds_are_not_in_2008() {
        let dir = crate::testutil::tmp("sd_stronghold2008");
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_str().unwrap();
        let s9 = cities()
            .values()
            .find(|c| c.city_type == 9)
            .expect("npc_city 表里应有据点")
            .clone();
        let (x, y) = (s9.wid / 10000, s9.wid % 10000);
        let r = (x, x, y, y);
        // 没有 state = 野据点：领土行与建筑都不该出现。
        assert!(view_rows_rect(d, 10, r, 7).is_empty(), "野据点不该下发行");
        assert!(
            building_triples_rect(d, 10, r, 7).is_empty(),
            "野据点不该下发贴图"
        );
        // 别的公会占的据点同样不可见。
        let line = format!("{}\t8\t{}\t\t0\t1000\t1000\t1000\n", s9.wid, s9.dur_max);
        let _ = std::fs::write(format!("{}/npc_city_state.txt", d), &line);
        assert!(view_rows_rect(d, 10, r, 7).is_empty(), "别会据点不该下发");
        // 自己公会占的才下发，且行与贴图一一对应。
        let line = format!("{}\t7\t{}\t\t0\t1000\t1000\t1000\n", s9.wid, s9.dur_max);
        let _ = std::fs::write(format!("{}/npc_city_state.txt", d), &line);
        let rows = view_rows_rect(d, 10, r, 7);
        assert_eq!(rows.len(), 1, "己方据点应有 1 行");
        assert_eq!(building_triples_rect(d, 10, r, 7).len(), 1, "己方据点应有贴图");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 城面板必须走 npc_city 表：6260626 是 Lv10 首府（耐久 160000）。
    /// 「守军强度」= 主力守军**队数**（DB_army_count[param].count），
    /// Lv10 = 60 队，不是兵力。
    #[test]
    fn city_panel_uses_city_table() {
        let dir = crate::testutil::tmp("sd_citypanel");
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_str().unwrap();
        let (cur, max, hp, dmax) = city_panel(d, 6_260_626).expect("应当是城池");
        assert_eq!(max, 60, "Lv10 首府主力守军 = 60 队");
        assert_eq!(cur, 60);
        assert_eq!(dmax, 160_000, "Lv10 首府耐久上限");
        assert_eq!(hp, dmax);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 每波编成 = 城防守军 1 队（前）+ 主力守军 1 队（后）。两段各自按
    /// GARRISON_CARDS_PER_TEAM 出卡、每卡 GARRISON_HP_PER_CARD；
    /// 「守军强度」的队数走 CITY_MAIN_TEAMS，与这里的卡数/兵力无关。
    #[test]
    fn wave_is_wall_then_main() {
        let per = crate::game::land::GARRISON_HP_PER_CARD;
        let cards = crate::game::land::GARRISON_CARDS_PER_TEAM;
        for lv in [1, 2, 3, 5, 6, 8, 9, 10] {
            for city_type in [8, 9] {
                for capital in [false, true] {
                    let c = synthetic(lv, city_type, capital);
                    let idx = ((lv - 1) as usize).min(per.len() - 1);
                    let (wall, main) = city_wave(&c, 1000);
                    assert_eq!(wall.len(), cards[idx] as usize, "Lv{lv} 城防卡数");
                    assert_eq!(main.len(), cards[idx] as usize, "Lv{lv} 主力卡数");
                    assert_eq!(
                        wall.iter().map(|x| x.hp_before).sum::<i32>(),
                        per[idx] * cards[idx],
                        "Lv{lv} 城防兵力"
                    );
                    assert_eq!(
                        main.iter().map(|x| x.hp_before).sum::<i32>(),
                        per[idx] * cards[idx],
                        "Lv{lv} 主力兵力"
                    );
                }
            }
        }
    }

    /// 主力队数上限表（面板「守军强度」的 N，客户端 DB_army_count[param].count）。
    #[test]
    fn city_main_teams_match_client() {
        let expect = [2, 2, 4, 8, 12, 16, 18, 20, 45, 60];
        for (i, want) in expect.iter().enumerate() {
            assert_eq!(city_main_teams(&synthetic((i + 1) as i32, 8, false)), *want);
        }
        // 越级钳制，不 panic
        assert_eq!(city_main_teams(&synthetic(99, 8, false)), 60);
    }

    /// 耐久的「修复」：按经过时间把 hp_cur 补向 dur_max（40 分钟回满）。
    #[test]
    fn durability_repairs_over_time() {
        let dir = crate::testutil::tmp("sd_repair");
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_str().unwrap();
        let now = now_secs();
        // 1560939：Lv8 首府，dur_max = 50000
        let text = format!(
            "# wid\towner_guild\thp_cur\tdmg\tchief_uid\tcaptured_at\tguard_pm\trepair_at\n\
             1560939\t0\t1000\t\t0\t{}\t100\t{}\n",
            now,
            now - 1200
        );
        std::fs::write(format!("{d}/npc_city_state.txt"), text).unwrap();
        let states = load_states(d);
        let s = states.get(&1560939).expect("应读回城池状态");
        // 20 分钟 = 半程：耐久 1000 + 50000*1200/2400 = 26000
        // load_states 内部再取一次 now，跨秒时比例差 1 秒，允许 ±200 抖动。
        assert!(
            (25_800..=26_200).contains(&s.hp),
            "hp={} 应接近 26000",
            s.hp
        );
        // 守军 20 分钟回满
        assert_eq!(s.guard_pm, 1000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 心跳补推只挑「有变化」的城，且必须带上 durability_time，否则客户端
    /// 会把耐久条算成回满（getIntervalData 从 0 起算）。
    #[test]
    fn changed_rows_include_damaged_city_only() {
        let dir = crate::testutil::tmp("sd_changed");
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_str().unwrap();
        let now = now_secs();
        let text = format!(
            "# wid\towner_guild\thp_cur\tdmg\tchief_uid\tcaptured_at\tguard_pm\trepair_at\n\
             1560939\t0\t1000\t\t0\t{now}\t100\t{now}\n\
             141243\t8\t200\t\t0\t{now}\t1000\t{now}\n"
        );
        std::fs::write(format!("{d}/npc_city_state.txt"), text).unwrap();
        // 1560939 = (156,939) 在矩形内；6000000 在矩形外
        let rows = changed_rows_rect(d, (140, 170, 900, 950), 8);
        assert!(rows.contains("\"wid\":1560939"), "残编守军的城必须推: {rows}");
        assert!(rows.contains(&format!("\"durability_time\":{now}")));
        assert!(rows.contains("\"durability_cur\":1000"));
        let empty = changed_rows_rect(d, (6000000, 6000000, 0, 0), 8);
        assert!(empty.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 小地图把 city_type 9 一律画成绿色「我方城市」，所以别人的/野要塞不能
    /// 下发；同时归属人 uid 必须真实，否则客户端 getRelationship 判「野」。
    #[test]
    fn strongholds_only_visible_to_own_guild_and_keep_owner_uid() {
        let dir = crate::testutil::tmp("sd_stronghold");
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_str().unwrap();
        let now = now_secs();
        let text = format!(
            "# wid\towner_guild\thp_cur\tdmg\tchief_uid\tcaptured_at\tguard_pm\trepair_at\n\
             5340606\t8\t200\t\t0\t{now}\t1000\t{now}\n"
        );
        std::fs::write(format!("{d}/npc_city_state.txt"), text).unwrap();
        std::fs::write(
            format!("{d}/guilds.txt"),
            "# id\tname\tleader_uid\tleader_name\tlevel\texp\tnotice\tregion\tpower\tapply_state\tlanguage\tmembers\tnpc_city_count\n\
             8\t烈焰盟\t200001\t夜霄玄客\t1\t0\t\t10\t3700\t1\tzh\t\t48\n",
        )
        .unwrap();
        // 别公会（9）看不到 8 的要塞
        let for9 = owned_rows_json(d, 1, 9);
        assert!(!for9.contains("\"wid\":5340606"), "别人的要塞不能推: {for9}");
        // 本公会（8）能看到，且归属人是会长 uid（不是写死的 0）
        let for8 = owned_rows_json(d, 1, 8);
        assert!(for8.contains("\"wid\":5340606"), "本公会的要塞必须推: {for8}");
        assert!(for8.contains("\"userid\":200001"), "归属人必须是会长 uid: {for8}");
        // 2008 领地行同样带归属人，并登记进 packet[0]
        let view = view_rows(d, 1);
        assert!(view.contains(",534,606,9,200001,"), "2008 行要带归属人: {view}");
        let users = city_users_json(d, 1, 10001);
        assert!(users.contains(",200001,8,0,0"), "packet[0] 要登记归属人: {users}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 主力全灭（guard_pm 归零）后出阵只剩城防——城防像可重生的怪，
    /// 一直在，直到耐久拆完。
    #[test]
    fn main_vanishes_when_guards_cleared() {
        let c = synthetic(9, 8, false);
        let (_wall, main) = city_wave(&c, 1000);
        assert!(!main.is_empty(), "满编时主力 1 队在");
        let (wall0, main0) = city_wave(&c, 0);
        assert!(main0.is_empty(), "主力全灭后不再出主力");
        assert!(!wall0.is_empty(), "城防一直在");
        // 面板折算：45 队 × 千分比
        assert_eq!(city_main_teams(&c), 45);
    }

    /// 逐波全歼主力时，队数必须恰好递减到 0（否则永远不掉耐久）。
    #[test]
    fn guard_counts_down_to_zero() {
        let drain = |teams: i32| {
            let mut g = 1000;
            let mut n = 0;
            while g > 0 && n < 10_000 {
                g = advance_guard(g, teams, true);
                n += 1;
            }
            (g, n)
        };
        // ceil 步长（60 队 → 17‰/队）让总波数略少于队数：59 波清 60 队，
        // 误差 ≤1 队，比 floor（63 波）更接近「灭一队少一队」。
        let (g, n) = drain(60);
        assert_eq!(g, 0, "Lv10 首府 60 队应能清零");
        assert!((55..=60).contains(&n), "60 队约 60 波清完，实际 {n}");
        let (g, n) = drain(45);
        assert_eq!(g, 0, "Lv9 城 45 队应能清零");
        assert!((40..=45).contains(&n), "45 队约 45 波清完，实际 {n}");
        let (g, n) = drain(2);
        assert_eq!((g, n), (0, 2), "Lv1/2 据点 2 队 = 2 波");
        // 没全歼主力不掉队数
        assert_eq!(advance_guard(500, 60, false), 500);
        // 面板当前队数按千分比折算
        assert_eq!((1000.0f64 / 1000.0 * 60.0).round() as i32, 60);
        assert_eq!((40.0f64 / 1000.0 * 60.0).round() as i32, 2);
    }
}
