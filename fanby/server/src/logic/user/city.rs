// 城建/资源地/征兵/结算（impl UserCtx）

use std::collections::HashMap;

use crate::game::battle;

use super::*;

// ---------------------------------------------------------------------------
// 主城设施 <-> 队伍解锁
//
// 客户端 ArmyLocManager._checkAddHeroNormal 的解锁判断完全读服务端下发的
// Tb_build_effect_city，不查本地表：
//   队伍号(=armyId%10) > army_max            -> 整队不可用
//   阵位3(front) 且 队伍号 > army_pos_front  -> 前排不可用
//   ArmyUtil.getArmyCost 总和 > army_cost_max/10 -> cost 超限
// 所以设施等级必须由服务端算好并随 90005 推下去，光改 UI 没用。
// DB_build_cost.js 里建筑 10 的 effect 103 从 3 级起为 1..6，这里把它
// 映射为可编队数；前排随已解锁队伍同步开放（本地模拟，官方 effect 表
// 没有 id->属性名映射）。
// ---------------------------------------------------------------------------
pub const ARMY_MAX_CITY: i32 = 5;

pub fn default_builds() -> Vec<(i32, i32)> {
    // 建筑等级是「设施面板显示什么」的唯一来源（PoliticsUtil.getBuildLevel
    // 读 Tb_build[cityId*100+buildId].level），队伍数由兵站 40 的等级决定：
    //   DB_build_cost 4001..4005 -> effect "401,1;".."401,5;"
    // 因此默认兵站 1 级 => army_max=1，主城也只显示 1 支队伍，二者自洽。
    // 想用满 5 队就在游戏里把兵站升到 5 级（cmd 14），或改 builds.txt。
    vec![
        (10, 6), (13, 6), (20, 3), (21, 3), (22, 3), (23, 3), (24, 3),
        (25, 2), (30, 1), (31, 1), (32, 1), (33, 1), (34, 1), (35, 1),
        (36, 1), (37, 1), (40, 1), (42, 1), (43, 1), (44, 1),
        (51, 1), (52, 1), (53, 1), (54, 1), (61, 1),
    ]
}

// DB_build.max_level：兵站/统帅厅 5 级封顶，指挥所 3 级，其余不设硬上限。
pub fn build_max_level(id: i32) -> i32 {
    match id {
        40 | 42 => 5,
        44 => 3,
        _ => 20,
    }
}

#[derive(Clone, Copy)]
pub struct CityEffect {
    pub army_max: i32,
    pub army_pos_front: i32,
    pub army_cost_max: i32,
    pub army_queue_add: i32,
    pub garrison_hero_cost: i32,
    pub redif_max: i32,
}

impl UserCtx {
    /// 开始一个带倒计时的设施任务。等级在 end_time 到期后才真正变化。
    pub fn start_build_job(&mut self, id: i32, from: i32, to: i32, state: i32) {
        let now = unix_now();
        self.build_job = Some(BuildJob {
            build_id: id,
            from_level: from,
            to_level: to,
            start: now,
            end: now + build_duration(from),
            state,
        });
    }

    /// 到期自动结算：改等级 + 按新的兵站等级撤军；返回是否发生变化。
    pub fn finish_build_if_due(&mut self, now: u64) -> bool {
        let Some(job) = self.build_job.clone() else {
            return false;
        };
        if job.end > now {
            return false;
        }
        self.apply_build_job(&job)
    }

    /// cmd 19 立即完成（花钻石）：跳过剩余倒计时直接结算。
    pub fn finish_build_now(&mut self) -> bool {
        let Some(job) = self.build_job.clone() else {
            return false;
        };
        self.apply_build_job(&job)
    }

    pub(crate) fn apply_build_job(&mut self, job: &BuildJob) -> bool {
        self.set_build_level(job.build_id, job.to_level);
        self.build_job = None;
        self.trim_deploys();
        true
    }

    /// cmd 16 取消：不改等级，队列清空。
    pub fn cancel_build_job(&mut self) -> bool {
        self.build_job.take().is_some()
    }

    /// 新手保护期是否还在进行（主城免战 + 放弃更快）。
    pub fn novice_active(&self, now: u32) -> bool {
        self.born > 0 && now < self.born.saturating_add(PROTECT_TIME_BORN)
    }

    /// 主城保护区到期时间：新手期内 = born+48h，过期后为 0（无保护）。
    pub fn city_protect_end(&self, now: u32) -> u32 {
        if self.novice_active(now) {
            self.born.saturating_add(PROTECT_TIME_BORN)
        } else {
            0
        }
    }

    /// cmd 56：开始放弃（进入 cityState.removing + 倒计时），返回是否生效。
    /// 已经处于放弃中时重复点击不重置计时。
    pub fn start_drop(&mut self, wid: i32, now: u32) -> bool {
        if !self.lands.iter().any(|(w, _, _)| *w == wid) {
            return false;
        }
        let secs = drop_duration(self.novice_active(now));
        let l = self.lands.iter_mut().find(|(w, _, _)| *w == wid).unwrap();
        if l.2 != 0 {
            return true;
        }
        l.2 = now.saturating_add(secs);
        true
    }

    /// cmd 308：取消放弃（把地块恢复成 normal）。
    pub fn cancel_drop(&mut self, wid: i32) -> bool {
        let Some(l) = self.lands.iter_mut().find(|(w, _, _)| *w == wid) else {
            return false;
        };
        if l.2 == 0 {
            return false;
        }
        l.2 = 0;
        true
    }

    /// 倒计时到期的地块真正移除。返回 (wid, 旧的 battleId=原顺序 1..n)，
    /// 调用方按它推 2008 + 90005 的 REMOVE 行 + 重建战报列表。
    pub fn finish_drops_if_due(&mut self, now: u64) -> Vec<(i32, i32)> {
        if self.lands.iter().all(|(_, _, d)| *d == 0) {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut i = 0;
        while i < self.lands.len() {
            let (wid, _, del) = self.lands[i];
            if del != 0 && (del as u64) <= now {
                out.push((wid, i as i32 + 1));
                self.lands.remove(i);
            } else {
                i += 1;
            }
        }
        if !out.is_empty() {
            self.reports_read = self.reports_read.min(self.lands.len());
        }
        out
    }

    // -----------------------------------------------------------------
    // 征兵（cmd 33 ARMY_RECRUIT / 35 CANCEL / 37 BATCH）
    //
    // 客户端规则（HeroUtil / HeroCfgUtil）：
    //   * 部队面板出现「征兵」按钮的条件 = 武将 hp < 上限
    //     (getArmyNeedConscript -> !ifFullHp)；
    //   * 点击后 Hero.state 置 1（CommonData.cardState.recruit），
    //     面板变成「征兵中 + 倒计时」(getArmyConscriptState)；
    //   * 消耗按兵种走 DB_hero_type 的 recruit_res_type，
    //     假服在 conscript_unit_cost 里用等价的两资源组合表达。
    // 服务端必须真的扣资源、置 state、到期补满，否则界面一直「不能征兵」。
    // -----------------------------------------------------------------

    /// 每个士兵的资源消耗，顺序 [木材, 石料, 铁, 粮]。
    /// 客户端算的是 DB_hero_type[兵种].recruit_{wood,stone,iron}_cost × 品质/阵营/COST
    /// 系数，全队共用一份（面板两行滑条拖满都显示同一组数）。
    /// 实测（弓兵 type=3，裂颅当大营，252 兵）：木 3024 / 石 1260 / 铁 3276
    /// → 每兵 12/5/13，与客户端面板完全一致。
    /// 注意 DB_hero.recruit_cost 不是这张表（100003 那行是 5/13/20，对不上），
    /// 所以这里按兵种写死，骑/枪两行尚未实测，先与弓兵同值兜底。
    pub(crate) fn conscript_unit_cost(h: &Hero) -> [i32; 4] {
        match h.hero_type {
            2 => [7, 10, 13, 0], // 枪兵（未实测，取 DB_hero 同类样本值）
            _ => [12, 5, 13, 0], // 弓兵(3，已实测) / 骑兵(1) / 其他
        }
    }

    /// 主城九宫格（3x3，含主城自身）是否全部由本玩家占领。
    /// 「建立势力」的前置条件就是它：客户端把主城周围的 8 块地都拿到手之后，
    /// 主城地块会从「在野」恢复成完整的主城样式并提示创建势力成功。
    pub fn nine_grid_owned(&self) -> usize {
        let mut owned = 1; // 主城自身
        for dx in -1..=1 {
            for dy in -1..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let wid = (self.city_x + dx) * 10000 + (self.city_y + dy);
                if self
                    .lands
                    .iter()
                    .any(|(w, _, drop_end)| *w == wid && *drop_end == 0)
                {
                    owned += 1;
                }
            }
        }
        owned
    }

    pub fn nine_grid_complete(&self) -> bool {
        self.nine_grid_owned() >= 9
    }

    /// 本次征兵的秒数（与客户端 ArmyConscriptUtil.getRecruitTime 同式）。
    pub(crate) fn conscript_secs(h: &Hero, num: i32) -> u32 {
        let per = crate::load::tables::GameData::get()
            .recruit(h.hero_id)
            .map(|v| v[4])
            .filter(|v| *v > 0)
            .unwrap_or(9);
        let t = (per as f64) * (num as f64) * (100 - RECRUIT_TIME_PCT) as f64 / 100.0;
        (t.ceil() as u32).max(1)
    }

    /// 征兵中可以点击「征兵」的武将（已上阵且不满兵）。
    /// 返回 (heroUid, 还差多少兵, 单位消耗)。
    ///
    /// 单位消耗取「该部队大营武将(baseHeroUid)」的兵种价：客户端面板
    /// ArmyConscriptManager.getBasicConscriptResList 只调一次
    /// HeroUtil.getHeroConscriptResForUid(baseHeroUid)，两个滑条共用同一份单价。
    /// 实测：裂颅(100005) 与 迷雾女士(100004) 拖满 252 都显示木3024/石1260/铁3276。
    pub(crate) fn conscript_targets(&self) -> Vec<(i32, i32, [i32; 4])> {
        let bing = self.build_level(30);
        let base_uid = self
            .deploys
            .iter()
            .filter(|(slot, _)| slot % 10 == 1)
            .min_by_key(|(slot, _)| *slot)
            .map(|(_, uid)| *uid)
            .or_else(|| self.deploys.iter().min_by_key(|(slot, _)| *slot).map(|(_, uid)| *uid));
        let unit = base_uid
            .and_then(|u| self.heroes.iter().find(|h| h.uid == u))
            .map(UserCtx::conscript_unit_cost)
            .unwrap_or([6, 6, 6, 0]);
        let mut out = Vec::new();
        for h in &self.heroes {
            if h.state != 0 {
                continue;
            }
            if !self.deploys.iter().any(|(_, hu)| *hu == h.uid) {
                continue;
            }
            let max = hero_max_hp(h, bing);
            let cur = hero_eff_hp(h, max);
            let need = max - cur;
            if need <= 0 {
                continue;
            }
            out.push((h.uid, need, unit));
        }
        out
    }

    /// 征兵占用中的队列数（每支正在征兵的部队占 1 格）。
    pub(crate) fn conscript_queue_used(&self) -> i32 {
        if self.heroes.iter().any(|h| h.state == 1) {
            1
        } else {
            0
        }
    }

    /// 空闲征兵队列数。客户端 UserCityUtil.getLeaveConscriptQueueInCity 直接读
    /// Tb_user_city.army_queue_cur，而 ArmyConscriptManager.dealWithSliderClickChange
    /// 在它等于 0 时会把滑条强制归零并弹 errorTable[219]「征兵队列已满，
    /// 只能使用预备兵进行征兵」——这就是当初滑条怎么拖都不动的原因。
    pub fn conscript_queue_free(&self) -> i32 {
        (1 + self.city_effect().army_queue_add - self.conscript_queue_used()).max(0)
    }

    /// cmd 33/37：开始征兵。
    /// `reqs` 是面板里滑条选出来的 (heroUid, 兵数) 列表；空表示「按需补满」
    /// （旧单兵种入口 33 不带数量）。
    pub fn start_conscript(&mut self, now: u32, reqs: &[(i32, i32)]) -> (bool, String) {
        let targets = self.conscript_targets();
        if targets.is_empty() {
            // 全都满兵：让客户端把面板切回正常态即可（不算失败）。
            return (true, "no hero needs conscription".to_string());
        }
        // 面板显式给了数量就按数量算，否则按「差多少补多少」。
        let plan: Vec<(i32, i32, [i32; 4])> = if reqs.is_empty() {
            targets
                .iter()
                .map(|(uid, need, unit)| {
                    (
                        *uid,
                        *need,
                        [
                            unit[0] * need,
                            unit[1] * need,
                            unit[2] * need,
                            unit[3] * need,
                        ],
                    )
                })
                .collect()
        } else {
            reqs.iter()
                .filter_map(|(uid, num)| {
                    let (_, need, unit) = targets.iter().find(|(u, _, _)| u == uid)?;
                    let num = (*num).clamp(0, *need);
                    if num <= 0 {
                        return None;
                    }
                    Some((
                        *uid,
                        num,
                        [
                            unit[0] * num,
                            unit[1] * num,
                            unit[2] * num,
                            unit[3] * num,
                        ],
                    ))
                })
                .collect()
        };
        if plan.is_empty() {
            return (true, "conscript request empty (num=0)".to_string());
        }
        let mut total = [0i32; 4];
        for (_, _, c) in &plan {
            for i in 0..4 {
                total[i] += c[i];
            }
        }
        // 资源不足时整批拒绝，客户端会弹「资源不足」，比静默不动更好定位。
        if (0..4).any(|i| self.res[i] < total[i]) {
            return (
                false,
                format!(
                    "not enough res need={:?} have={:?}",
                    total, self.res
                ),
            );
        }
        for i in 0..4 {
            self.res[i] -= total[i];
        }
        // 到点时间与客户端「预计用时」同公式：取本批里最慢的那个武将。
        let secs = plan
            .iter()
            .filter_map(|(uid, num, _)| {
                self.heroes
                    .iter()
                    .find(|h| h.uid == *uid)
                    .map(|h| UserCtx::conscript_secs(h, *num))
            })
            .max()
            .unwrap_or(1);
        let end = now.saturating_add(secs);
        let bing = self.build_level(30);
        let mut need_total = 0;
        for (uid, num, _) in &plan {
            need_total += *num;
            if let Some(h) = self.heroes.iter_mut().find(|h| h.uid == *uid) {
                h.state = 1;
                h.recruit_end = end;
                h.recruit_add = *num;
                let max = hero_max_hp(h, bing);
                if h.hp_cur <= 0 {
                    // 没打过仗的武将按「基础兵力」起步（1 级 = 100），
                    // 不再用 上限*2/5（1 级上限 100 时是 40）。
                    h.hp_cur = hero_base_hp(h);
                }
                h.hp_cur = hero_eff_hp(h, max);
                h.wounded = (max - h.hp_cur).max(0);
            }
        }
        (
            true,
            format!(
                "conscript {} heroes +{} soldiers cost={:?} end={end} res={:?}",
                plan.len(),
                need_total,
                total,
                self.res
            ),
        )
    }

    /// cmd 35：取消征兵（已扣的资源不返还，兵力保持现状）。
    pub fn cancel_conscript(&mut self) -> bool {
        let mut any = false;
        for h in self.heroes.iter_mut() {
            if h.state == 1 {
                h.state = 0;
                h.recruit_end = 0;
                h.recruit_add = 0;
                any = true;
            }
        }
        any
    }

    /// 征兵到期结算：按 recruit_add 补兵、清伤兵、state 归 0。
    /// 返回是否有武将完成。
    pub fn finish_conscript_if_due(&mut self, now: u32) -> bool {
        let bing = self.build_level(30);
        let mut any = false;
        for h in self.heroes.iter_mut() {
            if h.state == 1 && h.recruit_end > 0 && h.recruit_end <= now {
                let max = hero_max_hp(h, bing);
                let floor = hero_base_hp(h).min(max);
                let cur = hero_eff_hp(h, max);
                let add = if h.recruit_add > 0 { h.recruit_add } else { max - cur };
                h.hp_cur = (cur + add).clamp(floor, max);
                h.wounded = (max - h.hp_cur).max(0);
                h.state = 0;
                h.recruit_end = 0;
                h.recruit_add = 0;
                any = true;
            }
        }
        any
    }

    /// 战斗结算：按原版表驱动 8 回合模拟器逐卡结算，返回战报快照。
    /// 多军地块（Lv6-9 两支守军军队）逐波各调一次：wave 选第几支守军军队；
    /// 攻方上一波的战后兵力经写回自然带入下一波（attacker_cards 读实时
    /// hp_cur），伤兵滚雪球、与「连打两支军队」的体感一致。
    ///
    /// 输入全部来自客户端内嵌表：攻方 DB_hero 五维 base/grow + 玩家加点 +
    /// 已学技能；守方 DB_team → DB_team_hero 的成品攻防/兵力/技能（按地块
    /// 对应 teamid 取）；技能触发率来自 DB_skill、效果强度来自
    /// DB_skill_detail、兵种克制来自 DB_hero_type_restrict。客户端不存在
    /// 战斗计算器，普攻主体/胜负阈值属服务端权威，按原版字段合理近似。
    /// 生成的 report 原子串随快照固化：回合、普攻、技能名、技能伤害、
    /// 治疗、逐卡战损、胜负在战斗当刻写死，不会随后续升级漂移。
    pub fn settle_battle(&mut self, now: u32, team: i32, wid: i32, wave: usize) -> BattleRecord {
        let (mut atk, uids, _floors) = attacker_cards(self, team);
        let mut def = defender_cards(wid, wave);
        let gd = GameData::get();

        // 累计伤兵（6p 总伤兵）从上一场同英雄的快照继承，避免每次打完都清零。
        let mut prev_wounded: HashMap<i32, i32> = HashMap::new();
        for rec in self.battles.iter().rev() {
            for c in &rec.atk {
                prev_wounded.entry(c.hero_id).or_insert(c.wounded_total);
            }
        }
        let bing = self.build_level(30);
        let mut fighters: Vec<battle::Fighter> = Vec::with_capacity(6);
        for (i, c) in atk.iter().enumerate() {
            let h = uids
                .get(i)
                .and_then(|uid| self.heroes.iter().find(|hero| hero.uid == *uid));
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
            let skills = h.map(|h| parse_hero_skills(&h.skill)).unwrap_or_default();
            fighters.push(battle::Fighter {
                slot: i as i32 + 1,
                hero_id: c.hero_id,
                level: c.level,
                hero_type: c.hero_type,
                hp: c.hp_before,
                wounded_total: prev_wounded.get(&c.hero_id).copied().unwrap_or(0),
                attack,
                defense,
                intellect: intel,
                speed,
                skills,
            });
        }

        let land = crate::game::land::land_def(wid);
        let team_id = land.garrison_team_ids.get(wave).copied().unwrap_or(0);
        let indexes: Vec<i32> = gd
            .team(team_id)
            .map(|t| t.indexes.iter().copied().filter(|ix| *ix > 0).collect())
            .unwrap_or_default();
        for (j, c) in def.iter().enumerate() {
            let th = indexes.get(j).and_then(|ix| gd.team_hero(*ix));
            let (attack, defense, intel, speed) = th
                .map(|t| (t.attack / 100, t.defense / 100, t.intelligence / 100, t.speed / 100))
                .unwrap_or((40, 40, 40, 40));
            let skills = th
                .map(|t| t.skills.iter().copied().filter(|(id, _)| *id > 0).collect())
                .unwrap_or_default();
            fighters.push(battle::Fighter {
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
                skills,
            });
        }
        let n_atk = fighters.len() - def.len();
        let seed = (now as u64)
            ^ ((wid as u64) << 17)
            ^ ((team as u64) << 40)
            ^ ((wave as u64) << 3);
        let out = crate::game::combat::simulate(&fighters[..n_atk], &fighters[n_atk..], seed);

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
        // 写回武将状态：兵力、伤兵、重伤标记（只要参战就重伤）。
        // 客户端卡牌保底 level*100 兵（hero_base_hp），战报里则是真实战损。
        for (i, uid) in uids.iter().enumerate() {
            if let Some(h) = self.heroes.iter_mut().find(|h| h.uid == *uid) {
                let max = hero_max_hp(h, bing);
                h.hp_cur = atk[i].hp_after.clamp(hero_base_hp(h).min(max), max);
                h.wounded = (max - h.hp_cur).max(0);
                h.hurt_end = now.saturating_add(HURT_SECS);
            }
        }
        BattleRecord {
            battle_id: 0,
            wid,
            time: now,
            atk,
            def,
            won: out.won,
            report_body: Some(out.body),
        }
    }

    /// 重伤到期：清 hurtEndTime（客户端只判 != 0，不判时间）。
    pub fn clear_hurt_if_due(&mut self, now: u32) -> bool {
        let mut any = false;
        for h in self.heroes.iter_mut() {
            if h.hurt_end > 0 && h.hurt_end <= now {
                h.hurt_end = 0;
                any = true;
            }
        }
        any
    }

    pub fn build_level(&self, id: i32) -> i32 {
        self.builds
            .iter()
            .find(|(b, _)| *b == id)
            .map(|(_, l)| *l)
            .unwrap_or(0)
    }

    pub fn set_build_level(&mut self, id: i32, lv: i32) {
        let lv = lv.clamp(0, 20);
        if let Some(e) = self.builds.iter_mut().find(|(b, _)| *b == id) {
            e.1 = lv;
        } else if id > 0 {
            self.builds.push((id, lv));
            self.builds.sort_by_key(|(b, _)| *b);
        }
    }

    pub fn city_effect(&self) -> CityEffect {
        // 客户端从不自己算 army_max：ArmyListInCityManager / ArmyLocManager /
        // ArmyDragManager 直接读 Tb_build_effect_city 的成品列，服务端必须按
        // 设施等级汇总好。换算规则来自 DB_build_cost（反汇编已确认）：
        //   兵站 40: 4001..4005 -> "401,1;".."401,5;"   => army_max
        //            4003 -> "402,1;"、4005 -> "402,2;"  => 征兵队列加成
        //   统帅厅 42: 4201..4205 -> "421,1;".."421,5;" => army_pos_front
        //   指挥所 44: 4401..4403 -> "442,5/10/15;"     => 额外 COST
        //   市政厅 10: 1001..1004 -> "441,50/55/60/65;" => 基础 COST
        // 旧实现错把市政厅 10 的等级当成队伍数（10:6 -> 5 队），于是出现
        // 「兵站 1 级、主城 5 支队伍」的自相矛盾。
        let barracks = self.build_level(40).clamp(0, build_max_level(40));
        let command = self.build_level(42).clamp(0, build_max_level(42));
        let hall = self.build_level(10).max(1);
        let hq = self.build_level(44).clamp(0, build_max_level(44));
        let army_max = barracks.clamp(1, ARMY_MAX_CITY);
        let army_pos_front = command.min(army_max);
        // UserCityUtil.getCityCostNums = (ARMY_COST_MAX_INIT + army_cost_max)/10，
        // ARMY_COST_MAX_INIT=0，所以这里以「十分之一 COST」为单位下发。
        let hall_cost = 50 + 5 * (hall - 1).max(0);
        let army_cost_max = (hall_cost + 5 * hq) * 10;
        let army_queue_add = if barracks >= 5 { 2 } else if barracks >= 3 { 1 } else { 0 };
        CityEffect {
            army_max,
            army_pos_front,
            army_cost_max,
            army_queue_add,
            // SJ(守军) 编队由 garrison_hero_cost!=0 开启，本服尚未实现该面板。
            garrison_hero_cost: 0,
            redif_max: 500,
        }
    }

    // 设施降级 / 统帅厅降级后，超出解锁范围的队伍与阵位自动撤军，
    // 卡片回到卡库（不删除武将），避免客户端残留幽灵队伍。
    pub fn trim_deploys(&mut self) -> usize {
        let eff = self.city_effect();
        let before = self.deploys.len();
        self.deploys.retain(|(slot, _)| {
            let team = slot / 10;
            let pos = slot % 10;
            (1..=eff.army_max).contains(&team)
                && (1..=3).contains(&pos)
                && (pos != 3 || team <= eff.army_pos_front)
        });
        before - self.deploys.len()
    }

    /// 同一武将（hero_id）只能上阵一张卡。抽卡会抽到重复武将，早期 AI
    /// auto_deploy 只按 uid 去重，把两张同武将的卡填进不同阵位，客户端就
    /// 画出两张一模一样的卡。这里按 hero_id 去重：保留等级/进阶最高的一张，
    /// 其余撤下回卡库（不删卡，仍可作进阶/觉醒素材）。返回撤下的卡数。
    pub fn dedup_deploys(&mut self) -> usize {
        // hero_id -> 保留卡的 (level, advance, uid)
        let mut best: HashMap<i32, (i32, i32, i32)> = HashMap::new();
        for (_, uid) in &self.deploys {
            if let Some(h) = self.heroes.iter().find(|h| h.uid == *uid) {
                let score = (h.level, h.advance, h.uid);
                best.entry(h.hero_id)
                    .and_modify(|e| {
                        if score > *e {
                            *e = score;
                        }
                    })
                    .or_insert(score);
            }
        }
        let before = self.deploys.len();
        self.deploys.retain(|(_, uid)| {
            self.heroes
                .iter()
                .find(|h| h.uid == *uid)
                .and_then(|h| best.get(&h.hero_id))
                .map(|(_, _, keep_uid)| *keep_uid == *uid)
                // 存档里查不到英雄定义的部署行不动，避免误删
                .unwrap_or(true)
        });
        before - self.deploys.len()
    }
}
