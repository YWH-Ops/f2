//! 战斗入口（玩法层）。
//!
//! 全服只有一条战斗调用路径：`combat::simulate(atk, def, seed)`。
//! 它按启动配置在两种引擎之间选择：
//!   * `classic`（默认）—— `game/battle.rs`，率土式兵种克制 + 概率战法，
//!     线上一直是这套，行为与改层前完全一致；
//!   * `xianxia` —— `game/xianxia.rs`，修仙版（五行相克/境界压制/灵力神识/
//!     术法心法/法宝/阵法），输入输出都是 `battle::{Fighter, CardStat, Outcome}`，
//!     战报原子码沿用 0m/1n/3b/6t，客户端不用改。
//!
//! 为什么要有这一层：之前 `xianxia::simulate` 没有任何调用方，631 行代码
//! 编进来也是死代码（20 条 dead_code 警告）；而直接替换 `battle::simulate`
//! 又会一次性改掉所有战斗手感、无法回滚。加一层选择器后，切引擎只是改
//! 启动参数 `--battle-engine xianxia`，不改代码、不改存档格式。
//!
//! 选择结果存 OnceLock：进程内只定一次。`engine_of` 是纯函数，测试用它，
//! 避免测试之间抢同一个全局状态。

use crate::game::battle::{Fighter, Outcome};
use std::sync::OnceLock;

static XIANXIA: OnceLock<bool> = OnceLock::new();

/// 引擎名 -> 是否走修仙版。只认小写 `xianxia`，其余（含拼错）一律 classic，
/// 保证「配错了也不会悄悄换掉战斗手感」。
pub fn engine_of(name: &str) -> bool {
    name.trim().eq_ignore_ascii_case("xianxia")
}

/// 启动时定引擎。重复调用只保留第一次，返回最终生效的是否修仙版。
pub fn init(name: &str) -> bool {
    let x = engine_of(name);
    let chosen = *XIANXIA.get_or_init(|| x);
    let label = if chosen { "xianxia" } else { "classic" };
    crate::log::log_line(&format!(
        "[combat] engine={label} (asked={name})"
    ));
    chosen
}

/// 当前生效的引擎名。生产链路只记日志不打这个字符串，但测试用它钉住
/// 「默认必须是 classic」这条契约（配错引擎名不能悄悄换手感）。
#[allow(dead_code)]
pub fn engine_name() -> &'static str {
    match XIANXIA.get() {
        Some(true) => "xianxia",
        _ => "classic",
    }
}

/// 唯一战斗入口。签名与 `battle::simulate` 完全一致，调用方无感。
pub fn simulate(atk: &[Fighter], def: &[Fighter], seed: u64) -> Outcome {
    simulate_with(*XIANXIA.get().unwrap_or(&false), atk, def, seed)
}

/// 显式指定引擎的同一入口（测试用它对比两套引擎的契约是否一致，
/// 也方便以后做「某场特殊战斗强制用修仙规则」这类玩法）。
pub(crate) fn simulate_with(xianxia: bool, atk: &[Fighter], def: &[Fighter], seed: u64) -> Outcome {
    if xianxia {
        crate::game::xianxia::simulate(atk, def, seed)
    } else {
        crate::game::battle::simulate(atk, def, seed)
    }
}

// ---------------------------------------------------------------------------
// 双引擎对比（诊断工具，`--compare-battle` 触发）
// ---------------------------------------------------------------------------

/// 按真实英雄表造一张卡：攻击/防御/智力/速度取 `battle_data.txt` 的
/// base + grow*level，兵力固定 3,000，带两个常见术法。
fn fighter(slot: i32, hero_id: i32, level: i32) -> Option<Fighter> {
    let gd = crate::load::tables::GameData::get();
    let b = gd.battle_hero(hero_id)?;
    let hero_type = gd.hero(hero_id).map(|h| h.hero_type).unwrap_or(3);
    Some(Fighter {
        slot,
        hero_id,
        level,
        hero_type,
        hp: 3000,
        wounded_total: 0,
        attack: b.attack_base + b.attack_grow * level,
        defense: b.defence_base + b.defence_grow * level,
        intellect: b.intel_base + b.intel_grow * level,
        speed: b.speed_base + b.speed_grow * level,
        skills: vec![(200001, 1), (200003, 1)],
    })
}

/// 从英雄表里挑 6 个有战斗基值的 id（品质从高到低），攻 3 守 3 对撞，
/// 同一 seed 跑两套引擎，返回可直接贴进文档的对比文本。
pub fn compare_demo(level: i32, seed: u64) -> String {
    let gd = crate::load::tables::GameData::get();
    let mut ids: Vec<(i32, i32)> = gd
        .heroes
        .keys()
        .filter_map(|id| gd.battle_hero(*id).map(|b| (*id, b.quality)))
        .collect();
    ids.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let picked: Vec<i32> = ids.iter().take(6).map(|(id, _)| *id).collect();
    if picked.len() < 6 {
        return format!("英雄表不足 6 张可战卡（只找到 {} 张），无法对比", picked.len());
    }
    let atk: Vec<Fighter> = (0..3)
        .filter_map(|i| fighter(i as i32 + 1, picked[i], level))
        .collect();
    let def: Vec<Fighter> = (0..3)
        .filter_map(|i| fighter(i as i32 + 4, picked[i + 3], level))
        .collect();

    let classic = simulate_with(false, &atk, &def, seed);
    let xianxia = simulate_with(true, &atk, &def, seed);

    let mut out = String::new();
    out.push_str(&format!(
        "双引擎战报对比  seed={seed}  level={level}  卡：{}\n",
        picked
            .iter()
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(" / ")
    ));
    out.push_str(&format!(
        "{:<8} {:<7} {:<9} {:<6} {}\n",
        "engine", "rounds", "body_len", "winner", "hp_after"
    ));
    for (name, o) in [("classic", &classic), ("xianxia", &xianxia)] {
        out.push_str(&format!(
            "{:<8} {:<7} {:<9} {:<6} {:?}\n",
            name,
            o.rounds,
            o.body.len(),
            if o.won { "atk" } else { "def" },
            o.hp_after
        ));
    }
    out.push_str("\n===== classic 战报 =====\n");
    out.push_str(&classic.body);
    out.push_str("\n\n===== xianxia 战报 =====\n");
    out.push_str(&xianxia.body);
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_selection_is_strict() {
        assert!(engine_of("xianxia"));
        assert!(engine_of(" XianXia "));
        assert!(!engine_of("classic"));
        assert!(!engine_of("xianxia2"));
        assert!(!engine_of(""));
    }

    /// 默认（未 init）必须走 classic：这条断言就是「不配就不会换引擎」的保证。
    #[test]
    fn default_engine_is_classic_before_init() {
        assert_eq!(engine_name(), "classic");
    }

    /// 压力扫：4 个等级 × 40 个 seed × 2 套引擎，任何一次出现
    /// 回合越界 / 兵力为负 / 战报空 / panic 都算回归。
    #[test]
    fn engine_sweep_is_stable() {
        let gd = crate::load::tables::GameData::get();
        let mut ids: Vec<i32> = gd
            .heroes
            .keys()
            .filter(|id| gd.battle_hero(**id).is_some())
            .copied()
            .collect();
        ids.sort();
        assert!(ids.len() >= 6, "可战英雄不足 6 张");
        let picked = &ids[..6];
        for level in [1, 10, 30, 60] {
            let atk: Vec<Fighter> = picked[..3]
                .iter()
                .enumerate()
                .filter_map(|(i, id)| fighter(i as i32 + 1, *id, level))
                .collect();
            let def: Vec<Fighter> = picked[3..]
                .iter()
                .enumerate()
                .filter_map(|(i, id)| fighter(i as i32 + 4, *id, level))
                .collect();
            for seed in 0..40u64 {
                for xianxia in [false, true] {
                    let out = simulate_with(xianxia, &atk, &def, seed);
                    assert!(
                        (1..=8).contains(&out.rounds),
                        "lv{level} seed{seed} xianxia={xianxia} rounds={}",
                        out.rounds
                    );
                    assert_eq!(out.hp_after.len(), 6, "lv{level} seed{seed} 卡数不对");
                    assert!(
                        out.hp_after.iter().all(|&h| h >= 0),
                        "lv{level} seed{seed} xianxia={xianxia} 兵力为负: {:?}",
                        out.hp_after
                    );
                    assert!(!out.body.is_empty(), "lv{level} seed{seed} 战报为空");
                }
            }
        }
    }

    /// 两套引擎必须守住同一份契约：回合数 1..=8、每个 fighter 一条 hp_after、
    /// 战报里仍有客户端认的原子码。任何一条断了，客户端播动画就会卡住。
    #[test]
    fn both_engines_share_the_same_contract() {
        let f = |slot: i32, hp: i32, atk: i32, def: i32, speed: i32| Fighter {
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
        };
        let a = vec![f(1, 3000, 60, 60, 50), f(2, 3000, 60, 60, 40)];
        let d = vec![f(4, 3000, 60, 60, 50), f(5, 3000, 60, 60, 40)];
        for xianxia in [false, true] {
            let out = simulate_with(xianxia, &a, &d, 7);
            assert!(
                (1..=8).contains(&out.rounds),
                "engine xianxia={xianxia} rounds={}",
                out.rounds
            );
            assert_eq!(out.hp_after.len(), 4, "engine xianxia={xianxia}");
            assert!(
                out.body.contains("#3b,"),
                "engine xianxia={xianxia} 战报缺 3b 原子"
            );
            assert!(
                out.body.len() > 40,
                "engine xianxia={xianxia} 战报过短: {}",
                out.body.len()
            );
        }
    }
}
