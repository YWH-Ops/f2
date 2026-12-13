// 队伍实力评估：任务报名/分组的唯一口径。
//
// 主力队 = 当前有效兵力 + 攻击/智力/主战评分达标；
// 攻城队 = 当前有效兵力 + 部队攻城值达标。
// 攻城值来自 DB_hero.destroy_base/destroy_grow，不能用兵力代替。
use crate::load::tables::GameData;
use crate::logic::{self, UserCtx};

#[derive(Clone, Debug, Default)]
pub struct TeamStats {
    pub team: i32,
    pub heroes: usize,
    pub troops: i32,
    pub attack: i32,
    pub intel: i32,
    pub destroy: i32,
    pub main_power: i32,
}

impl TeamStats {
    pub fn is_main(&self, min_troops: u32, min_attack: u32, min_intel: u32, min_power: u32) -> bool {
        self.heroes > 0 && self.troops >= min_troops as i32 && self.attack >= min_attack as i32
            && self.intel >= min_intel as i32 && self.main_power >= min_power as i32
    }
    pub fn is_siege(&self, min_siege_troops: u32, min_siege: u32) -> bool {
        self.heroes > 0 && self.troops >= min_siege_troops as i32 && self.destroy >= min_siege as i32
    }
}

/// 单队快照。team = deploy slot / 10（与 army_id % 10 一致）。
pub fn team_stats(user: &UserCtx, team: i32) -> Option<TeamStats> {
    let bing = user.build_level(30);
    let gd = GameData::get();
    let mut s = TeamStats { team, ..Default::default() };
    let mut slots: Vec<(i32, i32)> = user
        .deploys
        .iter()
        .filter(|(slot, _)| slot / 10 == team)
        .copied()
        .collect();
    slots.sort_by_key(|(slot, _)| *slot);
    for (_, uid) in slots.iter().take(3) {
        let Some(h) = user.heroes.iter().find(|h| h.uid == *uid) else {
            continue;
        };
        // 重伤/征兵中不能算出战队伍：客户端也是这个状态不可出征。
        if h.hurt_end > 0 || h.state == 1 {
            continue;
        }
        let max = logic::hero_max_hp(h, bing);
        let hp = logic::hero_eff_hp(h, max);
        if hp <= 0 {
            continue;
        }
        let (attack, intel, destroy) = gd
            .battle_hero(h.hero_id)
            .map(|b| {
                let lv = (h.level - 1).max(0);
                (
                    (b.attack_base + b.attack_grow * lv) / 100 + h.attack_add,
                    (b.intel_base + b.intel_grow * lv) / 100 + h.intel_add,
                    (b.destroy_base + b.destroy_grow * lv) / 100 + h.destroy_add,
                )
            })
            .unwrap_or((40, 40, 0));
        s.heroes += 1;
        s.troops += hp;
        s.attack += attack;
        s.intel += intel;
        s.destroy += destroy.max(0);
    }
    if s.heroes == 0 {
        return None;
    }
    s.main_power = s.attack * 2 + s.intel + s.troops / 100;
    Some(s)
}

pub fn all_teams(user: &UserCtx) -> Vec<TeamStats> {
    let mut teams: Vec<i32> = user.deploys.iter().map(|(slot, _)| slot / 10).collect();
    teams.sort_unstable();
    teams.dedup();
    teams.into_iter().filter_map(|t| team_stats(user, t)).collect()
}

#[derive(Clone, Default)]
pub struct Qualification {
    pub main: Vec<i32>,
    pub siege: Vec<i32>,
}

pub fn qualify(
    user: &UserCtx,
    min_troops: u32,
    min_attack: u32,
    min_intel: u32,
    min_power: u32,
    min_siege_troops: u32,
    min_siege: u32,
    dual_role: bool,
) -> Qualification {
    let mut q = Qualification::default();
    for t in all_teams(user) {
        if t.is_main(min_troops, min_attack, min_intel, min_power) {
            q.main.push(t.team);
        }
        // 默认不允许同一队同时占主力/攻城名额。
        if t.is_siege(min_siege_troops, min_siege) && (dual_role || !q.main.contains(&t.team)) {
            q.siege.push(t.team);
        }
    }
    q
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::Hero;

    fn hero(uid: i32, hero_id: i32, hp: i32) -> Hero {
        Hero {
            uid,
            hero_id,
            level: 50,
            advance: 0,
            hero_type: 1,
            skill: String::new(),
            attack_add: 0,
            defence_add: 0,
            destroy_add: 0,
            intel_add: 0,
            speed_add: 0,
            point_left: 0,
            awake_state: 0,
            lock_state: 0,
            state: 0,
            hp_cur: hp,
            recruit_end: 0,
            wounded: 0,
            recruit_add: 0,
            hurt_end: 0,
            energy: 0,
            energy_time: 0,
            exp: 0,
        }
    }

    #[test]
    fn main_and_siege_are_separate() {
        let mut u = UserCtx::new();
        u.user_id = 1;
        let mut a = hero(1, 100001, 5000);
        a.attack_add = 320;
        a.intel_add = 200;
        a.destroy_add = 0;
        let mut b = hero(2, 100002, 5000);
        b.destroy_add = 300;
        u.heroes = vec![a, b];
        u.deploys = vec![(10, 1), (20, 2)];
        let q = qualify(&u, 3000, 300, 300, 300, 3000, 100, false);

        assert!(q.main.contains(&1));
        assert!(q.siege.contains(&2));
        assert!(!q.main.contains(&2));
    }

    #[test]
    fn wounded_or_recruiting_teams_are_excluded() {
        let mut u = UserCtx::new();
        let mut a = hero(1, 100001, 5000);
        a.hurt_end = 100;
        u.heroes = vec![a];
        u.deploys = vec![(10, 1)];
        assert!(team_stats(&u, 1).is_none());
    }
}

