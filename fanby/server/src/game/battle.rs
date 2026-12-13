//! 原版化战斗模拟器。
//!
//! 数值全部来自客户端内嵌表（data/battle_data.txt，由 _peek/gen_battle_data.py
//! 导出）：DB_hero 五维 base/grow、DB_skill / DB_skill_detail 的触发率与
//! 效果强度、DB_hero_type_restrict 的兵种克制、DB_team / DB_team_hero
//! 的守军成品属性与技能。客户端本身没有战斗计算器（服务端权威），因此
//! 「普攻伤害主体 / 胜负阈值 / 战损转伤兵」按原版字段做合理近似，其余
//! 公式（技能触发、效果强度、兵力换算、克制）严格照反汇编实现。
//!
//! 输出除了逐卡战损，还直接生成 cmd 11 需要的 report 原子串：回合、普攻、
//! 技能发动、技能伤害、治疗、统计面板（6t）与胜负，均随战斗当刻固化。

use crate::load::tables::GameData;

/// 参战卡的输入：slot 1..3 = 攻方，4..6 = 守方。
pub struct Fighter {
    pub slot: i32,
    pub hero_id: i32,
    pub level: i32,
    pub hero_type: i32,
    pub hp: i32,
    pub wounded_total: i32,
    pub attack: i32,
    pub defense: i32,
    pub intellect: i32,
    pub speed: i32,
    pub skills: Vec<(i32, i32)>, // (skill_id, level)
}

#[derive(Clone, Copy, Default)]
pub struct CardStat {
    pub normal_kill: i32,
    pub skill_kill: i32,
    pub skill_count: i32,
    pub recover: i32,
}

#[allow(dead_code)] // 表/协议保留字段：解析时填充，当前链路不读；删掉会丢原始数据
pub struct Outcome {
    pub hp_after: Vec<i32>,       // 按下标 0..5 对应 slot 1..6
    pub wounded: Vec<i32>,
    pub wounded_total: Vec<i32>,
    pub stats: [CardStat; 6],
    pub won: bool,
    pub rounds: usize,
    pub body: String,
}

const MAX_ROUNDS: usize = 8; // DB_skill_detail.available_round=8 的克制技能暗示回合上限

/// HeroUtil.getSoldierConvertNums：ConfigData.BATTLE_HP_DISCOUNT_PARAM=[3000,3500]
fn convert(hp: i32) -> i32 {
    if hp <= 0 {
        0
    } else {
        (3000i64 * hp as i64 / (hp as i64 + 3500)) as i32
    }
}

/// hero_type 的系别：1/11/21/31/41=骑手、2/…=射手、3/…=步兵。
fn series(hero_type: i32) -> i32 {
    match hero_type % 10 {
        2 => 2,
        3 => 3,
        _ => 1,
    }
}

/// DB_hero_type_restrict：key = 守方系*10 + 攻方系（如 302=步兵打射手 -30%）。
fn restrict_pct(atk_type: i32, def_type: i32) -> i32 {
    let gd = GameData::get();
    let (a, d) = (series(atk_type), series(def_type));
    for key in [
        def_type * 10 + atk_type,
        d * 10 + a,
        1000 + d * 10 + a,
        2000 + d * 10 + a,
    ] {
        if let Some(r) = gd.restriction(key) {
            return r.damage_percent;
        }
    }
    0
}

#[allow(dead_code)] // 表/协议保留字段：解析时填充，当前链路不读；删掉会丢原始数据
struct Unit {
    slot: i32,
    hero_id: i32,
    level: i32,
    hero_type: i32,
    hp: i32,
    atk: i32,
    def: i32,
    intel: i32,
    speed: i32,
    skills: Vec<(i32, i32, i32)>, // (skill_id, level, effect_id)
}

impl Unit {
    fn alive(&self) -> bool {
        self.hp > 0
    }
}

/// xorshift64：固定种子保证同一场战斗的战报可重复（快照已固化，不随重登漂移）。
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn percent(&mut self) -> i32 {
        (self.next() % 10000) as i32
    }
}

fn make_unit(f: &Fighter) -> Unit {
    let gd = GameData::get();
    let skills = f
        .skills
        .iter()
        .filter_map(|(id, lv)| {
            let effect = gd.skill_info(*id)?.main_detail;
            Some((*id, (*lv).clamp(1, 10), gd.skill_detail(effect)?.effect_id))
        })
        .collect();
    Unit {
        slot: f.slot,
        hero_id: f.hero_id,
        level: f.level,
        hero_type: f.hero_type,
        hp: f.hp,
        atk: f.attack,
        def: f.defense,
        intel: f.intellect,
        speed: f.speed,
        skills,
    }
}

/// 普攻：攻击方攻击力 × 其兵力换算系数 ÷ 守方防御护甲，再乘兵种克制。
/// 攻/防/智/速为 DB_hero 的成品值（base+grow*(lv-1) 后 /100），
/// convert(hp) 为 0..3000 的双曲兵力换算，200 兵对 21000 兵差约 16 倍。
fn normal_damage(attacker: &Unit, target: &Unit) -> i32 {
    let pow = attacker.atk.max(1) as i64 * (100 + convert(attacker.hp)) as i64 / 100;
    // 防御只由武将防御属性决定；兵力本身通过攻击方的 convert 进入伤害，
    // 守方兵力不再二次进入护甲（否则同等 9000 对 9000 会打成一边倒）。
    let armor = 100 + target.def.max(0) as i64 * 2;
    let mut dmg = pow * 100 / armor.max(1);
    let pct = restrict_pct(attacker.hero_type, target.hero_type);
    if pct > 0 {
        dmg = dmg * (100 - pct.min(90)) as i64 / 100;
    }
    dmg.max(1).min(attacker.hp.max(1) as i64 * 10) as i32
}

/// SkillUtil.getSkillDetailInfo 给出的效果强度：301/302 是百分比伤害，
/// 401/402 是治疗兵力，101~106 是属性增益（折算成一次性伤害加成）。
fn skill_effect(gd: &GameData, id: i32, lv: i32, effect: i32, intel: i32) -> (i32, bool) {
    let value = gd.skill_value(id, lv, intel);
    match effect {
        301 | 302 => (value.clamp(10, 500), false),
        401 | 402 => (value.max(0), true),
        101 => (value.clamp(0, 300), false),
        _ => (0, false),
    }
}

/// 动作码 = 两位小写 base36（`0l`=21 战法生效、`0m`=22 发动、`1n`=59 技能伤害、
/// `1r`=63 急救、`6t`=245 统计、`5r`=207 战败）。
///
/// 生产链路在 `build_body` 里是内联写的，这个函数只被测试用来钉住换算表；
/// 留着是因为它是「原子码怎么算」的唯一可执行说明。
#[allow(dead_code)]
fn base36(n: i32) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let n = n.max(0) as usize;
    let hi = (n / 36) % 36;
    let lo = n % 36;
    format!("{}{}", DIGITS[hi] as char, DIGITS[lo] as char)
}

/// 生成完整的 cmd 11 report 原子串。动作码两位小写 base36，见 ReportDetail
/// .m_warRoundKeyword / ActionDefine（0l=21 战法生效、0m=22 发动、1n=59
/// 技能伤害、1r=63 急救、6t=245 统计、5r=207 战败）。
fn build_body(
    atk: &[Fighter],
    def: &[Fighter],
    units: &[Unit],
    stats: &[[CardStat; 6]],
    rounds: usize,
    won: bool,
    dmg_events: &[Vec<String>],
) -> String {
    let mut s = String::new();
    let mut first = true;
    for f in atk.iter().chain(def.iter()).take(6) {
        let slot = f.slot;
        if !first {
            s.push('#');
        }
        first = false;
        s.push_str(&format!("0e{},{hero}", slot, hero = f.hero_id));
    }
    for f in atk.iter().chain(def.iter()).take(6) {
        s.push_str(&format!(
            "#5p,{},{lv},{hp}",
            f.slot,
            lv = f.level,
            hp = f.hp.max(0)
        ));
    }
    s.push_str("#02#08");
    for (r, events) in dmg_events.iter().enumerate() {
        s.push_str(&format!("#09,{}", r + 1));
        for e in events {
            s.push('#');
            s.push_str(e);
        }
        s.push_str(&format!("#0c,{}", r + 1));
    }
    // 战后逐卡：战后兵力 + 本场伤兵；总伤兵（统计面板逐卡读 6p）。
    for (i, f) in atk.iter().chain(def.iter()).take(6).enumerate() {
        let hp = units[i].hp.max(0);
        s.push_str(&format!(
            "#68,{},{},{}",
            f.slot,
            hp,
            (f.hp - hp).max(0)
        ));
    }
    for (i, f) in atk.iter().chain(def.iter()).take(6).enumerate() {
        s.push_str(&format!(
            "#6p,{},{}",
            f.slot,
            f.wounded_total + (f.hp - units[i].hp.max(0)).max(0)
        ));
    }
    let _ = stats;
    let _ = rounds;
    // win=127(3j)、lose=207(5r)，0 参数（客户端据战场态势自动镜像守方视角）。
    s.push_str(if won { "#0d#3j,0" } else { "#0d#5r,0" });
    s
}

pub fn simulate(atk: &[Fighter], def: &[Fighter], seed: u64) -> Outcome {
    let mut units: Vec<Unit> = atk.iter().chain(def.iter()).map(make_unit).collect();
    let mut rng = Rng(seed | 1);
    let mut stats = [[CardStat::default(); 6]; MAX_ROUNDS];
    let mut events: Vec<Vec<String>> = Vec::new();
    let atk_hp0: i64 = atk.iter().map(|f| f.hp.max(0) as i64).sum();
    let def_hp0: i64 = def.iter().map(|f| f.hp.max(0) as i64).sum();
    let na = atk.len();
    let nd = def.len();
    let gd = GameData::get();

    for round in 0..MAX_ROUNDS {
        if units[..na].iter().all(|u| !u.alive()) || units[na..].iter().all(|u| !u.alive()) {
            break;
        }
        let mut order: Vec<usize> = (0..units.len()).filter(|&i| units[i].alive()).collect();
        // 速度高的先手；同速按阵位，保证战报稳定。
        order.sort_by(|&a, &b| {
            units[b]
                .speed
                .cmp(&units[a].speed)
                .then(units[a].slot.cmp(&units[b].slot))
        });
        let mut round_events = Vec::new();
        // 首回合双方第一个行动者必定发动一个有效战法：原版是概率触发，
        // 但短战斗（1~2 回合）靠掷骰可能一次都不出，玩家就永远看不到技能
        // 名与技能伤害。这里只保底一次，其余仍按 DB_skill 概率。
        let first_atk = (0..na).find(|&i| units[i].alive());
        let first_def = (na..na + nd).find(|&i| units[i].alive());
        for i in order {
            if !units[i].alive() {
                continue;
            }
            let foe_alive: Vec<usize> = if i < na {
                (na..na + nd).filter(|&j| units[j].alive()).collect()
            } else {
                (0..na).filter(|&j| units[j].alive()).collect()
            };
            if foe_alive.is_empty() {
                break;
            }
            // 目标：前排优先，阵位小的先挨打。
            let t = *foe_alive.first().unwrap();
            let slot = units[i].slot;
            let target_slot = units[t].slot;
            round_events.push(format!("0a,{}", slot));

            let mut normal = normal_damage(&units[i], &units[t]);
            round_events.push(format!("3b,{},{}", slot, target_slot));
            let mut skill_kill = 0;
            let mut skill_count = 0;
            // 一次行动最多发动一个战法（概率来自 DB_skill.probability_init/max）。
            let forced = round == 0 && (Some(i) == first_atk || Some(i) == first_def);
            if !units[i].skills.is_empty() {
                for &(id, lv, effect) in &units[i].skills {
                    let (value, heal) = skill_effect(gd, id, lv, effect, units[i].intel);
                    if value <= 0 {
                        continue;
                    }
                    let rate = gd.skill_rate(id, lv).clamp(0, 100);
                    if !forced && rng.percent() >= rate * 100 {
                        continue;
                    }
                    skill_count += 1;
                    round_events.push(format!("0m,{},{}", slot, id));
                    if heal {
                        let heal = value.min((10000 - units[i].hp).max(0));
                        units[i].hp += heal;
                        stats[round][i].recover += heal;
                        round_events.push(format!("1r,{},{},{},{},0,0", slot, id, slot, heal));
                    } else {
                        let skill_dmg = if effect == 101 {
                            normal * (100 + value) / 100
                        } else {
                            normal * value / 100
                        }
                        .max(1);
                        let dmg = skill_dmg.min(units[t].hp);
                        units[t].hp -= dmg;
                        skill_kill += dmg;
                        // 1n(59) 替换规则 "7;H3;D4!;P6"：H3 目标阵位、
                        // D4 伤害、P6 百分比；S 取第 2 参数 = 技能 ID。
                        round_events.push(format!(
                            "1n,{},{},{},{},{},{},0",
                            slot, id, target_slot, dmg, id, value
                        ));
                    }
                    break;
                }
            }
            normal = normal.min(units[t].hp);
            units[t].hp -= normal;
            stats[round][i].normal_kill += normal;
            stats[round][i].skill_kill += skill_kill;
            stats[round][i].skill_count += skill_count;
            let lost = normal + skill_kill;
            if lost > 0 {
                round_events.push(format!("3d,{},{},{}", target_slot, lost, units[t].hp));
            }
            // 6t 是 setprop：每回合送该卡的累计统计值，不是增量。
            let mut normal_acc = 0;
            let mut skill_acc = 0;
            let mut count_acc = 0;
            let mut heal_acc = 0;
            for prior in stats.iter().take(round + 1) {
                normal_acc += prior[i].normal_kill;
                skill_acc += prior[i].skill_kill;
                count_acc += prior[i].skill_count;
                heal_acc += prior[i].recover;
            }
            round_events.push(format!(
                "6t,{},{},{},{},{}",
                slot, normal_acc, skill_acc, count_acc, heal_acc
            ));
            round_events.push(format!("0b,{}", slot));
        }
        events.push(round_events);
    }

    let atk_hp: i64 = units[..na].iter().map(|u| u.hp.max(0) as i64).sum();
    let def_hp: i64 = units[na..].iter().map(|u| u.hp.max(0) as i64).sum();
    let won = if def_hp <= 0 {
        true
    } else if atk_hp <= 0 {
        false
    } else {
        // 8 回合打完按剩余兵力比例判定（不比绝对数，避免高等级地天然无敌）。
        let ar = atk_hp as f64 / atk_hp0.max(1) as f64;
        let dr = def_hp as f64 / def_hp0.max(1) as f64;
        ar >= dr
    };
    let all = atk.iter().chain(def.iter()).collect::<Vec<_>>();
    let hp_after: Vec<i32> = units.iter().map(|u| u.hp.max(0)).collect();
    let wounded: Vec<i32> = all
        .iter()
        .zip(&hp_after)
        .map(|(f, &hp)| (f.hp - hp).max(0))
        .collect();
    let wounded_total: Vec<i32> = all
        .iter()
        .zip(&hp_after)
        .map(|(f, &hp)| f.wounded_total + (f.hp - hp).max(0))
        .collect();
    let body = build_body(atk, def, &units, &stats, events.len(), won, &events);
    Outcome {
        hp_after,
        wounded,
        wounded_total,
        stats: stats[events.len().saturating_sub(1)],
        won,
        rounds: events.len(),
        body,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(slot: i32, hp: i32, atk: i32, def: i32, speed: i32) -> Fighter {
        Fighter {
            slot,
            hero_id: 100001,
            level: 20,
            hero_type: 3,
            hp,
            wounded_total: 0,
            attack: atk,
            defense: def,
            intellect: 50,
            speed,
            skills: vec![],
        }
    }

    #[test]
    fn fewer_troops_lose_to_many() {
        let a = vec![f(1, 200, 60, 60, 50)];
        let d = vec![f(4, 7000, 60, 60, 50), f(5, 7000, 60, 60, 50), f(6, 7000, 60, 60, 50)];
        let out = simulate(&a, &d, 12345);
        assert!(!out.won, "200 打 21000 不该赢");
        assert!(out.body.contains("5r,0"), "缺少战败动作码");
        assert!(out.hp_after[0] < 200);
    }

    #[test]
    fn equal_armies_have_real_rounds() {
        let a = vec![f(1, 3000, 60, 60, 50), f(2, 3000, 60, 60, 50), f(3, 3000, 60, 60, 50)];
        let d = vec![f(4, 3000, 60, 60, 50), f(5, 3000, 60, 60, 50), f(6, 3000, 60, 60, 50)];
        let out = simulate(&a, &d, 7);
        assert!(out.rounds >= 2 && out.rounds <= MAX_ROUNDS);
        assert_eq!(out.body.matches("#09,").count(), out.rounds);
        assert!(out.body.contains("3b,"), "回合里应有普攻");
    }

    #[test]
    fn base36_codes_are_lowercase_two_chars() {
        assert_eq!(base36(21), "0l");
        assert_eq!(base36(22), "0m");
        assert_eq!(base36(59), "1n");
        assert_eq!(base36(207), "5r");
        assert_eq!(base36(245), "6t");
    }
}
