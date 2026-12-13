// 英雄升级所需经验表（原版 DB_hero_level）。
//
// 客户端 HeroDetailInfoPanel.resetPanelDetail 的经验条：
//   need = DB_hero_level[quality*100 + level + 1].exp
//   width = bar * heroInfo.exp / need
// 所以 AttrHero.exp 是「当前等级内已累积经验」，而 DB_hero_level[qlid].exp
// 是「从 qlid-1 级升到 qlid 级所需经验」（单级增量，不是累计）。
// data/hero_level.txt 第 2 列就是这个增量值，由客户端 DB_hero_level 导出。
//
// 6 个品质段（qlid = quality*100 + level）共用同一套数值，因此这里只按
// level 索引，不再区分 quality。

use std::sync::OnceLock;

static HERO_LEVEL: &str = include_str!("../../data/hero_level.txt");

static TABLE: OnceLock<Vec<i32>> = OnceLock::new();

fn table() -> &'static [i32] {
    TABLE.get_or_init(|| {
        let mut v = vec![0i32; 128];
        for line in HERO_LEVEL.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 2 {
                continue;
            }
            let lv: usize = match f[0].parse() {
                Ok(x) => x,
                Err(_) => continue,
            };
            let ex: i32 = f[1].parse().unwrap_or(0);
            if lv < v.len() {
                v[lv] = ex;
            }
        }
        v
    })
}

/// 等级上限（DB_hero_level 最后一行）。
pub const LEVEL_MAX: i32 = 50;

/// 从 level 升到 level+1 所需经验。满级返回 0。
pub fn exp_next(level: i32) -> i32 {
    if level < 1 || level >= LEVEL_MAX {
        return 0;
    }
    let t = table();
    let i = (level + 1) as usize;
    if i >= t.len() {
        return 0;
    }
    t[i].max(0)
}

/// 给英雄加经验，按原版单级增量连续升级，返回升了几级。
/// exp 始终表示「当前等级内已累积」，溢出部分结转到下一级。
/// 原版 DB_hero_level 每 10 级（10/20/30/40/50）发属性点：男 +10 / 女 +15
/// （point_male/point_female，全表 300 行只有这 30 行非零），跨过就发。
pub fn gain(hero: &mut crate::logic::Hero, amount: i32) -> i32 {
    if amount <= 0 {
        return 0;
    }
    let mut up = 0;
    let mut points = 0;
    hero.exp += amount;
    loop {
        if hero.level >= LEVEL_MAX {
            hero.exp = 0;
            break;
        }
        let need = exp_next(hero.level);
        if need <= 0 {
            break;
        }
        if hero.exp < need {
            break;
        }
        hero.exp -= need;
        hero.level += 1;
        up += 1;
        if hero.level % 10 == 0 {
            let female = crate::load::tables::GameData::get()
                .hero(hero.hero_id)
                .map(|b| b.sex == 1)
                .unwrap_or(false);
            points += if female { 15 } else { 10 };
        }
    }
    if points > 0 {
        hero.point_left += points;
    }
    up
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::UserCtx;

    fn hero() -> crate::logic::Hero {
        let mut u = UserCtx::new();
        crate::logic::recruit_one(&mut u);
        u.heroes[0].clone()
    }

    #[test]
    fn single_level_increment_matches_table() {
        // 1 级升 2 级 = 6（DB_hero_level 第 2 列，单级增量）。
        assert_eq!(exp_next(1), 6);
        // 2 级升 3 级 = 10。
        assert_eq!(exp_next(2), 10);
        // 满级后不再需要经验。
        assert_eq!(exp_next(LEVEL_MAX), 0);
    }

    #[test]
    fn gain_levels_up_and_carries_overflow() {
        let mut h = hero();
        h.level = 1;
        h.exp = 0;
        assert_eq!(gain(&mut h, 6), 1);
        assert_eq!((h.level, h.exp), (2, 0));
        // 2→3 要 10，3→4 要 100：给 100 只够升到 3 级并结余 90。
        assert_eq!(gain(&mut h, 100), 1);
        assert_eq!((h.level, h.exp), (3, 90));
        // 再给 10 正好补满 3→4。
        assert_eq!(gain(&mut h, 10), 1);
        assert_eq!((h.level, h.exp), (4, 0));
    }

    #[test]
    fn gain_at_level_max_stops() {
        let mut h = hero();
        h.level = LEVEL_MAX;
        h.exp = 0;
        assert_eq!(gain(&mut h, 1_000_000), 0);
        assert_eq!(h.level, LEVEL_MAX);
        assert_eq!(h.exp, 0);
    }
}
