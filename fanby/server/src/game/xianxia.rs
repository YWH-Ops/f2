//! 修仙版战斗模拟器。
//!
//! 保留原 `battle.rs` 的 6 卡输入、8 回合结构与 cmd11 战报原子码，
//! 但把「率土式兵种克制 + 概率战法」替换为修仙规则：
//!   * 五行相克：金克木、木克土、土克水、水克火、火克金；
//!   * 境界修为：境界差带来压制/逆伐修正；
//!   * 灵力/神识：术法消耗灵力，神识决定暴击；
//!   * 主动术法/被动心法：术法来自玩家已学技能，心法按五行自动生效；
//!   * 法宝：血量过半触发一次性护主效果；
//!   * 阵法：开场按三卡五行给全队增益。
//!
//! 战报原子串在战斗当刻固化，客户端仍按 0m/1n/3b/6t 等原子播动画。

use crate::game::battle::{CardStat, Fighter, Outcome};
use crate::load::tables::{GameData, XHero, XSkill};

const MAX_ROUNDS: usize = 8;

const REALM_NAMES: [&str; 7] = ["炼气", "筑基", "金丹", "元婴", "化神", "合体", "大乘"];
const ELEMENT_NAMES: [&str; 5] = ["金", "木", "水", "火", "土"];

#[allow(dead_code)]
pub fn realm_name(realm: i32) -> &'static str {
    REALM_NAMES[(realm.clamp(1, 7) - 1) as usize]
}

#[allow(dead_code)]
pub fn element_name(element: i32) -> &'static str {
    ELEMENT_NAMES[(element.clamp(0, 4)) as usize]
}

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

fn convert(hp: i32) -> i32 {
    if hp <= 0 {
        0
    } else {
        (3000i64 * hp as i64 / (hp as i64 + 3500)) as i32
    }
}

/// 五行相克：返回攻击方伤害倍率（百分数）。
fn element_mult(atk: i32, def: i32) -> i32 {
    let beats = [(0, 1), (1, 4), (4, 2), (2, 3), (3, 0)];
    if beats.contains(&(atk, def)) {
        118
    } else if beats.contains(&(def, atk)) {
        86
    } else {
        100
    }
}

/// 五行相生：金生水、水生木、木生火、火生土、土生金。
fn generates(a: i32, b: i32) -> bool {
    matches!((a, b), (0, 2) | (2, 1) | (1, 3) | (3, 4) | (4, 0))
}

fn realm_mult(atk: i32, def: i32) -> i32 {
    let d = atk - def;
    if d > 0 {
        100 + (d * 8).min(30)
    } else if d < 0 {
        100 - ((-d) * 6).min(24)
    } else {
        100
    }
}

#[allow(dead_code)] // 表/协议保留字段：解析时填充，当前链路不读；删掉会丢原始数据
#[derive(Clone)]
struct Unit {
    slot: i32,
    hero_id: i32,
    side: usize, // 0 攻方，1 守方
    hp: i32,
    hp0: i32,
    atk: i32,
    def: i32,
    intel: i32,
    speed: i32,
    x: XHero,
    skills: Vec<(i32, i32, XSkill)>,
    mana: i32,
    shield: i32,
    buff_atk: i32,
    buff_def: i32,
    debuff_atk: i32,
    debuff_def: i32,
    crit_bonus: i32,
    artifact_used: bool,
    regen: i32,
    formation: i32,
}

impl Unit {
    fn alive(&self) -> bool {
        self.hp > 0
    }
    fn eff_atk(&self) -> i32 {
        (self.atk * (100 + self.buff_atk - self.debuff_atk).max(40) / 100).max(1)
    }
    fn eff_def(&self) -> i32 {
        (self.def * (100 + self.buff_def - self.debuff_def).max(40) / 100).max(0)
    }
}

fn fallback_hero(f: &Fighter) -> XHero {
    XHero {
        realm: (f.level / 8).clamp(1, 7).max(1),
        element: (f.hero_type % 5).clamp(0, 4),
        root: 3,
        artifact: 1,
        formation: 1,
    }
}

fn fallback_skill(id: i32) -> XSkill {
    XSkill {
        kind: 0,
        element: (id % 5).clamp(0, 4),
        power: 110,
        mana: 20,
        target: 0,
        duration: 2,
    }
}

fn make_units(fighters: &[Fighter], side: usize, gd: &GameData) -> Vec<Unit> {
    fighters
        .iter()
        .enumerate()
        .map(|(_, f)| {
            let x = gd.x_hero(f.hero_id).copied().unwrap_or_else(|| fallback_hero(f));
            let skills = f
                .skills
                .iter()
                .filter_map(|(id, lv)| {
                    let xs = gd.x_skill(*id).copied().unwrap_or_else(|| fallback_skill(*id));
                    Some((*id, (*lv).clamp(1, 10), xs))
                })
                .collect();
            Unit {
                slot: f.slot,
                hero_id: f.hero_id,
                side,
                hp: f.hp.max(0),
                hp0: f.hp.max(0),
                atk: f.attack,
                def: f.defense,
                intel: f.intellect,
                speed: f.speed,
                x,
                skills,
                mana: 60 + f.intellect / 10,
                shield: 0,
                buff_atk: 0,
                buff_def: 0,
                debuff_atk: 0,
                debuff_def: 0,
                crit_bonus: 0,
                artifact_used: false,
                regen: 0,
                formation: 1,
            }
        })
        .collect()
}

fn apply_formation(units: &mut [Unit]) -> usize {
    // 阵法只改数值，不发原子。`0l`（21 战法生效）的参数是**技能 id**，
    // 阵法 id 是 1..4，客户端表里查不到，硬发会在战斗播报里显示空技能名。
    // 等客户端确认有独立的阵法原子再加回来。
    let mut buffed = 0;
    for side in 0..2 {
        let idx: Vec<usize> = units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.side == side && u.alive())
            .map(|(i, _)| i)
            .collect();
        if idx.is_empty() {
            continue;
        }
        let elements: Vec<i32> = idx.iter().map(|&i| units[i].x.element).collect();
        let same = elements.windows(2).all(|w| w[0] == w[1]);
        let mut formed = elements.clone();
        formed.sort();
        formed.dedup();
        let cycle = formed.len() == 3
            && (0..3).any(|k| generates(formed[k], formed[(k + 1) % 3]));
        let (fid, atk, def) = if same {
            (3, 12, 0) // 五行归一：攻击 +12%
        } else if cycle {
            (4, 0, 10) // 生生不息：防御 +10%
        } else {
            (1, 4, 4) // 混元阵：攻防 +4%
        };
        for &i in &idx {
            units[i].formation = fid;
            units[i].buff_atk += atk;
            units[i].buff_def += def;
            buffed += 1;
        }
    }
    buffed
}

fn apply_passive(u: &Unit, dmg: i32) -> i32 {
    if u.x.element == 0 {
        dmg * 110 / 100 // 金·破甲
    } else {
        dmg
    }
}

/// 法宝：血量过半时一次性护主。只改数值，不发原子 —— 理由同 `apply_formation`：
/// `0l`/`1r` 的参数位是技能 id，法宝 id 是 1..7，客户端查不到会显示空技能名。
fn artifact_effect(u: &mut Unit) -> bool {
    if u.artifact_used || u.hp * 2 > u.hp0 {
        return false;
    }
    u.artifact_used = true;
    match u.x.artifact {
        1 => u.buff_atk += 18,
        2 => u.buff_def += 28,
        3 => {
            let heal = u.hp0 / 4;
            u.hp = (u.hp + heal).min(u.hp0);
        }
        4 => u.regen = 3,
        5 => u.crit_bonus += 1500,
        6 => u.shield += u.hp0 / 5,
        _ => {
            u.buff_atk += 8;
            u.buff_def += 8;
        }
    }
    true
}

fn raw_power(u: &Unit, target: &Unit) -> i32 {
    let pow = u.eff_atk() as i64 * (100 + convert(u.hp)) as i64 / 100;
    let armor = 100 + target.eff_def() as i64 * 2;
    let mut dmg = pow * 100 / armor.max(1);
    dmg = dmg * element_mult(u.x.element, target.x.element) as i64 / 100;
    dmg = dmg * realm_mult(u.x.realm, target.x.realm) as i64 / 100;
    dmg = dmg * (100 + u.x.root * 3) as i64 / 100;
    if target.x.element == 4 {
        dmg = dmg * 88 / 100; // 土·磐石
    }
    apply_passive(u, dmg as i32).max(1).min((u.hp0 * 2).max(1))
}

fn apply_damage(target: &mut Unit, dmg: i32) -> i32 {
    let absorbed = dmg.min(target.shield);
    target.shield -= absorbed;
    // 与 classic 的 `dmg.min(units[t].hp)` 对齐：伤害不得超过剩余兵力。
    // 不封顶会让 `#3d,slot,lost,hp` 出现 lost=9000 / 卡只有 3000 兵的画面，
    // 客户端血条会画出三倍伤害，战后结算却又只掉 3000（对比模式实测出来的）。
    let real = (dmg - absorbed).min(target.hp.max(0));
    target.hp -= real;
    real
}

fn pick_target(units: &[Unit], side: usize, kind_target: i32, self_idx: usize) -> Vec<usize> {
    let alive: Vec<usize> = units
        .iter()
        .enumerate()
        .filter(|(_, u)| u.alive())
        .map(|(i, _)| i)
        .collect();
    match kind_target {
        1 => alive
            .iter()
            .filter(|&&i| units[i].side == side)
            .min_by_key(|&&i| units[i].hp)
            .copied()
            .into_iter()
            .collect(),
        3 => alive.into_iter().filter(|&i| units[i].side == side).collect(),
        4 => vec![self_idx],
        _ => alive.into_iter().filter(|&i| units[i].side != side).collect(),
    }
}

fn build_body(
    fighters: &[&Fighter],
    units: &[Unit],
    events: &[Vec<String>],
    won: bool,
) -> String {
    let mut s = String::new();
    for (i, f) in fighters.iter().enumerate() {
        if i > 0 {
            s.push('#');
        }
        s.push_str(&format!("0e{},{hero}", f.slot, hero = f.hero_id));
    }
    for f in fighters {
        s.push_str(&format!("#5p,{},{lv},{hp}", f.slot, lv = f.level, hp = f.hp.max(0)));
    }
    s.push_str("#02#08");
    for (r, ev) in events.iter().enumerate() {
        s.push_str(&format!("#09,{}", r + 1));
        for e in ev {
            s.push('#');
            s.push_str(e);
        }
        s.push_str(&format!("#0c,{}", r + 1));
    }
    for (i, f) in fighters.iter().enumerate() {
        let lost = (f.hp - units[i].hp.max(0)).max(0);
        s.push_str(&format!("#68,{},{},{}", f.slot, units[i].hp.max(0), lost));
    }
    for (i, f) in fighters.iter().enumerate() {
        let total = f.wounded_total + (f.hp - units[i].hp.max(0)).max(0);
        s.push_str(&format!("#6p,{},{}", f.slot, total));
    }
    s.push_str(if won { "#0d#3j,0" } else { "#0d#5r,0" });
    s
}

pub fn simulate(atk: &[Fighter], def: &[Fighter], seed: u64) -> Outcome {
    let gd = GameData::get();
    let mut units = make_units(atk, 0, gd);
    units.extend(make_units(def, 1, gd));
    let mut rng = Rng(seed | 1);
    let mut stats = [[CardStat::default(); 6]; MAX_ROUNDS];
    let mut events: Vec<Vec<String>> = Vec::new();
    let na = atk.len();
    let nd = def.len();
    let atk_hp0 = atk.iter().map(|f| f.hp.max(0) as i64).sum::<i64>();
    let def_hp0 = def.iter().map(|f| f.hp.max(0) as i64).sum::<i64>();

    // 阵法只改数值、不进战报（见 apply_formation 注释）。
    let _buffed = apply_formation(&mut units);
    // 首回合双方首个行动者保底发动一次术法，避免短战斗看不到技能名。
    let first_atk = (0..na).find(|&i| units[i].alive());
    let first_def = (na..na + nd).find(|&i| units[i].alive());

    for round in 0..MAX_ROUNDS {
        if units[..na].iter().all(|u| !u.alive()) || units[na..].iter().all(|u| !u.alive()) {
            break;
        }
        let mut order: Vec<usize> = units.iter().enumerate().filter(|(_, u)| u.alive()).map(|(i, _)| i).collect();
        order.sort_by(|&a, &b| units[b].speed.cmp(&units[a].speed).then(units[a].slot.cmp(&units[b].slot)));
        let mut round_events: Vec<String> = Vec::new();

        for i in order {
            if !units[i].alive() {
                continue;
            }
            let foes: Vec<usize> = units
                .iter()
                .enumerate()
                .filter(|(_, u)| u.alive() && u.side != units[i].side)
                .map(|(j, _)| j)
                .collect();
            if foes.is_empty() {
                break;
            }
            let target = foes[0];
            round_events.push(format!("0a,{}", units[i].slot));

            if artifact_effect(&mut units[i]) {
                // 数值已生效；不发原子（见 artifact_effect 注释）。
            }
            if units[i].regen > 0 {
                let heal = units[i].hp0 / 40;
                units[i].hp = (units[i].hp + heal).min(units[i].hp0);
                units[i].regen -= 1;
                stats[round][i].recover += heal;
            }

            let forced = round == 0 && (Some(i) == first_atk || Some(i) == first_def);
            let mut skill_dmg = 0;
            // 只有打在「本次普攻目标」身上的术法伤害才能进 `#3d`；
            // 群攻/乱射打到别的卡上的部分，已经在各自的 `1n` 里报了，
            // 再算进 `#3d` 会让这张卡的血条一次掉三四倍（9090 那种画面）。
            let mut skill_dmg_on_target = 0;
            let mut skill_heal = 0;
            let mut skill_count = 0;
            if !units[i].skills.is_empty() {
                for &(id, lv, xs) in &units[i].skills {
                    if units[i].mana < xs.mana {
                        continue;
                    }
                    let rate = (35 + lv * 4 + units[i].x.root * 2).clamp(25, 90);
                    if !forced && rng.percent() >= rate * 100 {
                        continue;
                    }
                    units[i].mana -= xs.mana;
                    skill_count += 1;
                    round_events.push(format!("0m,{},{}", units[i].slot, id));
                    let power = xs.power * (100 + lv * 5) / 100;
                    let targets = pick_target(&units, units[i].side, xs.target, i);
                    match xs.kind {
                        0 => {
                            for &t in &targets {
                                let raw = raw_power(&units[i], &units[t]) * power / 100;
                                let crit = rng.percent() < (units[i].intel * 12 + units[i].crit_bonus).max(0);
                                let dmg = if crit { raw * 3 / 2 } else { raw };
                                let cap = units[t].hp + units[t].shield;
                                let real = apply_damage(&mut units[t], dmg.min(cap));
                                skill_dmg += real;
                                if t == target {
                                    skill_dmg_on_target += real;
                                }
                                round_events.push(format!(
                                    "1n,{},{},{},{},{},{},0",
                                    units[i].slot, id, units[t].slot, real, id, power
                                ));
                            }
                        }
                        1 => {
                            for &t in &targets {
                                let heal = (units[i].intel * power / 100 + units[t].hp0 / 20)
                                    .min((units[t].hp0 - units[t].hp).max(0));
                                units[t].hp += heal;
                                skill_heal += heal;
                                stats[round][i].recover += heal;
                                round_events.push(format!(
                                    "1r,{},{},{},{},0,0", units[i].slot, id, units[t].slot, heal
                                ));
                            }
                        }
                        2 => {
                            for &t in &targets {
                                units[t].buff_atk += power / 5;
                                round_events.push(format!("0l,{},{}", units[t].slot, id));
                            }
                        }
                        3 => {
                            for &t in &targets {
                                units[t].debuff_def += power / 5;
                                round_events.push(format!("0l,{},{}", units[t].slot, id));
                            }
                        }
                        _ => {
                            for &t in &targets {
                                let shield = units[t].hp0 * power / 100;
                                units[t].shield += shield;
                                round_events.push(format!("0l,{},{}", units[t].slot, id));
                            }
                        }
                    }
                    break;
                }
            }

            let mut normal = raw_power(&units[i], &units[target]);
            let crit = rng.percent() < (units[i].intel * 12 + units[i].crit_bonus).max(0);
            if crit {
                normal = normal * 3 / 2;
            }
            round_events.push(format!("3b,{},{}", units[i].slot, units[target].slot));
            let normal_real = apply_damage(&mut units[target], normal);
            stats[round][i].normal_kill += normal_real;
            stats[round][i].skill_kill += skill_dmg;
            stats[round][i].skill_count += skill_count;
            let lost = normal_real + skill_dmg_on_target;
            if lost > 0 || skill_heal > 0 {
                round_events.push(format!(
                    "3d,{},{},{}",
                    units[target].slot,
                    lost,
                    units[target].hp.max(0)
                ));
            }
            let mut na_acc = 0;
            let mut sk_acc = 0;
            let mut cnt_acc = 0;
            let mut heal_acc = 0;
            for prior in stats.iter().take(round + 1) {
                na_acc += prior[i].normal_kill;
                sk_acc += prior[i].skill_kill;
                cnt_acc += prior[i].skill_count;
                heal_acc += prior[i].recover;
            }
            round_events.push(format!(
                "6t,{},{},{},{},{}",
                units[i].slot, na_acc, sk_acc, cnt_acc, heal_acc
            ));
            round_events.push(format!("0b,{}", units[i].slot));
        }
        events.push(round_events);
    }
    if events.is_empty() {
        events.push(Vec::new());
    }

    let atk_hp = units[..na].iter().map(|u| u.hp.max(0) as i64).sum::<i64>();
    let def_hp = units[na..].iter().map(|u| u.hp.max(0) as i64).sum::<i64>();
    let won = if def_hp <= 0 {
        true
    } else if atk_hp <= 0 {
        false
    } else {
        let ar = atk_hp as f64 / atk_hp0.max(1) as f64;
        let dr = def_hp as f64 / def_hp0.max(1) as f64;
        ar >= dr
    };

    let all: Vec<&Fighter> = atk.iter().chain(def.iter()).collect();
    let hp_after: Vec<i32> = units.iter().map(|u| u.hp.max(0)).collect();
    let wounded = all
        .iter()
        .zip(&hp_after)
        .map(|(f, &hp)| (f.hp - hp).max(0))
        .collect();
    let wounded_total = all
        .iter()
        .zip(&hp_after)
        .map(|(f, &hp)| f.wounded_total + (f.hp - hp).max(0))
        .collect();
    let body = build_body(&all, &units, &events, won);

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

    fn xu(slot: i32, element: i32, artifact: i32, hp: i32, hp0: i32) -> Unit {
        Unit {
            slot,
            hero_id: 100001,
            side: 0,
            hp,
            hp0,
            atk: 100,
            def: 100,
            intel: 50,
            speed: 50,
            x: XHero { realm: 2, element, root: 3, artifact, formation: 1 },
            skills: vec![],
            mana: 80,
            shield: 0,
            buff_atk: 0,
            buff_def: 0,
            debuff_atk: 0,
            debuff_def: 0,
            crit_bonus: 0,
            artifact_used: false,
            regen: 0,
            formation: 1,
        }
    }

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
    fn five_elements_beat_cycle() {
        assert!(element_mult(0, 1) > 100);
        assert!(element_mult(1, 0) < 100);
        assert_eq!(element_mult(0, 0), 100);
    }

    #[test]
    fn realm_suppression_is_bounded() {
        assert!(realm_mult(5, 1) <= 130);
        assert!(realm_mult(1, 5) >= 76);
    }

    #[test]
    fn artifact_triggers_once_below_half_hp() {
        let mut u = xu(1, 0, 3, 100, 400);
        assert!(artifact_effect(&mut u));
        assert_eq!(u.hp, 200); // 法宝 3 = 回四分之一兵力
        assert!(!artifact_effect(&mut u)); // 一次性，不能反复触发
    }

    #[test]
    fn same_element_formation_buffs_team() {
        let mut units = vec![xu(1, 1, 1, 100, 100), xu(2, 1, 1, 100, 100), xu(3, 1, 1, 100, 100)];
        assert_eq!(apply_formation(&mut units), 3);
        assert!(units.iter().all(|u| u.buff_atk >= 12));
        assert!(units.iter().all(|u| u.formation == 3));
    }

    /// 伤害必须封顶在剩余兵力：不封顶时 `#3d` 会写出 lost=9000 而卡只有 3000 兵，
    /// 客户端血条画三倍伤害、战后结算却只掉 3000（对比模式实测踩到过）。
    #[test]
    fn damage_is_capped_by_remaining_hp() {
        let mut u = xu(1, 0, 0, 100, 100);
        assert_eq!(apply_damage(&mut u, 9000), 100);
        assert_eq!(u.hp, 0);
        let mut v = xu(1, 0, 0, 100, 100);
        v.shield = 30;
        assert_eq!(apply_damage(&mut v, 80), 50); // 30 被护盾吃掉，50 落在兵力
        assert_eq!(v.hp, 50);
    }

    /// 战报里每条 `#3d,slot,lost,hp` 的 lost 不得超过该卡兵力，且 hp 不为负。
    #[test]
    fn report_3d_never_exceeds_hp() {
        let a = vec![f(1, 3000, 300, 40, 50), f(2, 3000, 300, 40, 40), f(3, 3000, 300, 40, 30)];
        let d = vec![f(4, 3000, 60, 60, 50), f(5, 3000, 60, 60, 40), f(6, 3000, 60, 60, 30)];
        let out = simulate(&a, &d, 99);
        for seg in out.body.split('#') {
            let f: Vec<&str> = seg.split(',').collect();
            if f.first() == Some(&"3d") && f.len() >= 4 {
                let lost: i32 = f[2].parse().unwrap_or(0);
                let hp: i32 = f[3].parse().unwrap_or(0);
                assert!(lost <= 3000, "3d 伤害 {lost} 超过兵力上限: {seg}");
                assert!(hp >= 0, "3d 剩余兵力为负: {seg}");
            }
        }
    }

    #[test]
    fn xianxia_battle_keeps_report_atoms() {
        let a = vec![f(1, 3000, 60, 60, 50), f(2, 3000, 60, 60, 40)];
        let d = vec![f(4, 3000, 60, 60, 50), f(5, 3000, 60, 60, 40)];
        let out = simulate(&a, &d, 7);
        assert!(out.rounds >= 1 && out.rounds <= MAX_ROUNDS);
        assert!(out.body.contains("#09,1"));
        assert!(out.body.contains("#3b,"));
        assert!(out.body.contains("#6t,"));
        assert!(out.body.contains("#0d#"));
        assert_eq!(out.hp_after.len(), 4);
    }
}
