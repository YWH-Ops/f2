//! 招募与英雄产出：抽卡权重、卡池、新英雄落地、事件奖励结算。
//!
//! 规则数据全部来自 `data/`（`gamedata` 抽卡池 + `field_event_exp.txt` 经验），
//! 这里只做「按权重抽 → 造卡 → 塞进背包 → 返回推给客户端的表行」。
//! 从 `logic/mod.rs` 下沉（S18b），路径由 `pub(crate) use recruit::*;` 保持。

use super::*;

pub(crate) const RECRUIT_QUALITY_WEIGHTS: [(i32, u32); 4] = [(2, 8500), (3, 1300), (4, 200), (5, 30)];

/// 卡池：quality>=2 的 (heroId, heroType) 按品质分桶，进程内只建一次。
static RECRUIT_POOL: OnceLock<HashMap<i32, Vec<(i32, i32)>>> = OnceLock::new();

pub(crate) fn recruit_pool() -> &'static HashMap<i32, Vec<(i32, i32)>> {
    RECRUIT_POOL.get_or_init(|| {
        let mut m: HashMap<i32, Vec<(i32, i32)>> = HashMap::new();
        for (id, b) in GameData::get().heroes.iter() {
            if b.quality >= 2 {
                m.entry(b.quality).or_default().push((*id, b.hero_type));
            }
        }
        for v in m.values_mut() {
            v.sort_unstable();
        }
        m
    })
}

/// xorshift64：抽卡只要「不可预测 + 同一次十连不重复」，不需要密码学安全。
pub(crate) fn recruit_rand(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

// 原版 DB_field_event_exp：地面事件经验箱档位 -> 奖励经验。
// 由客户端 DB_field_event_exp 导出，真人与 AI 共用同一套数值。
static FIELD_EVENT_EXP: &str = include_str!("../../data/field_event_exp.txt");

pub fn field_event_exp(tier: i32) -> i32 {
    for line in FIELD_EVENT_EXP.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 2 {
            continue;
        }
        if f[0].parse::<i32>().ok() == Some(tier) {
            return f[1].parse().unwrap_or(0);
        }
    }
    0
}

// 一次新增英雄（抽卡 / 卡包共用）。1 级 0 进阶，初始技能按 DB_hero.skill_init。
pub(crate) fn push_new_hero(user: &mut UserCtx, hero_id: i32, hero_type: i32) -> Hero {
    let uid = user.heroes.iter().map(|h| h.uid).max().unwrap_or(0) + 1;
    let skill = GameData::get()
        .hero(hero_id)
        .map(|b| format!("{},1;", b.skill_init))
        .unwrap_or_default();
    let h = Hero {
        uid,
        hero_id,
        level: 1,
        advance: 0,
        hero_type,
        skill,
        attack_add: 0,
        defence_add: 0,
        destroy_add: 0,
        intel_add: 0,
        speed_add: 0,
        point_left: 0,
        awake_state: 0,
        lock_state: 0,
        state: 0,
        hp_cur: 0,
        recruit_end: 0,
        wounded: 0,
        recruit_add: 0,
        hurt_end: 0,
        energy: ENERGY_MAX,
        energy_time: now_u32(),
        exp: 0,
    };
    user.heroes.push(h.clone());
    h
}

// 一次抽卡（真人 cmd 301 与 AI 共用）。卡池与 1 级 0 进阶规则完全一致，
// AI 不得有专属卡池或专属概率。
/// 卡包上限：与客户端 userCardMax 对齐。客户端 `judgeCallCardCondition` 用
/// `HeroUtil.getHeroNum() + n > SysUserConfigUtil.getCardBagNums()` 拦截（错误 221），
/// `getCardBagNums` 读 sys_user_config 表 userCardMax（type=1），无数据回退
/// `CARD_MAX_CAPACITY_SEASON[season-1] = [60000, 69999]`。服务端未推该表，
/// 故取回退下限 60000，真人/AI 共用同一上限。
pub const CARD_BAG_MAX: usize = 60000;

pub fn recruit_one(user: &mut UserCtx) -> Hero {
    let uid = user.heroes.iter().map(|h| h.uid).max().unwrap_or(0) + 1;
    // 种子 = 账号 + 卡数 + 当前秒；十连时每抽 uid 递增，不会出重复。
    let mut s = (user.user_id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (uid as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (unix_now() << 21);
    if s == 0 {
        s = 0x2545_F491_4F6C_DD1D;
    }
    let total: u32 = RECRUIT_QUALITY_WEIGHTS.iter().map(|(_, w)| *w).sum();
    let mut r = recruit_rand(&mut s) % total as u64;
    let mut quality = RECRUIT_QUALITY_WEIGHTS[0].0;
    for &(q, w) in RECRUIT_QUALITY_WEIGHTS.iter() {
        if r < w as u64 {
            quality = q;
            break;
        }
        r -= w as u64;
    }
    let pool = recruit_pool();
    let list = pool
        .get(&quality)
        .or_else(|| pool.get(&3))
        .expect("recruit pool 不能为空（DB_hero 有 479 张 quality>=2 的卡）");
    let (hero_id, hero_type) = list[(recruit_rand(&mut s) as usize) % list.len()];
    push_new_hero(user, hero_id, hero_type)
}

/// 发放地面事件奖励。返回可读描述（写日志）。
/// army = 参战英雄 uid（cmd 6 的部队）；为空时经验发给全部英雄。
pub fn apply_event_reward(
    user: &mut UserCtx,
    army: &[i32],
    ev: &crate::game::event::FieldEvent,
) -> String {
    match ev.kind {
        crate::game::event::TYPE_EXP | crate::game::event::TYPE_BLACK_MARKET => {
            let exp = field_event_exp(ev.param);
            let targets: Vec<i32> = if army.is_empty() {
                user.heroes.iter().map(|h| h.uid).collect()
            } else {
                army.to_vec()
            };
            let mut ups = 0;
            for uid in targets.iter() {
                if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == *uid) {
                    ups += crate::game::heroexp::gain(h, exp);
                }
            }
            format!("exp+{exp} x{} (ups={ups})", targets.len())
        }
        crate::game::event::TYPE_CARD => {
            // 卡包 = 免费招募一张英雄卡（与 cmd 301 同一个卡池），受同一卡包上限约束。
            if user.heroes.len() >= CARD_BAG_MAX {
                user.diamond += 300;
                "card_bag_full->diamond+300".to_string()
            } else {
                let h = recruit_one(user);
                format!("card uid={} hero={}", h.uid, h.hero_id)
            }
        }
        crate::game::event::TYPE_THIEF => {
            // 流寇掉落：随机一类资源 +1000（原版为战斗事件，这里按扫荡结算）。
            let idx = (ev.wid as usize) % 4;
            user.res[idx] += 1000;
            format!("res+1000[{idx}]")
        }
        _ => "none".to_string(),
    }
}
