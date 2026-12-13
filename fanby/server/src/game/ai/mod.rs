// AI 玩家：真实存档账号 + 每个区服一个后台 tick 线程。
//
// 设计要点（与 README「AI 玩家」章一致）：
//   * AI 不是协议层的假人：它和真人共用 characters.txt / builds.txt /
//     player_state.txt，所以排行榜、公会成员、后台玩家列表天然可见；
//   * AI 没有 socket：决策在 tick 内完成，世界变化通过 Shared::queue_for
//     广播给同州在线玩家（2008 + 90005）；
//   * AI 账号前缀 ai_，登录入口拒绝它们（logic::dispatch 里有守卫）；
//   * 配置来自每个区服自己的 data_dir/ai_plan.txt，运行时状态在
//     ai_state.txt，重启后继续。
//
// 成长路径与真人完全一致：氦晶抽卡（logic::recruit_one，同一卡池）→
// 地面事件扫荡（event::pick + logic::apply_event_reward，经验箱给经验）→
// heroexp::gain 按原版 DB_hero_level 升级 → 打更硬的野地。AI 没有专属
// 卡池/概率/等级/品质，强度只来自充值档位换来的抽卡数量。
// 作息模拟真人：普通 AI 06:00-24:00 活跃，night_ratio 比例的夜猫子延到
// 次日 02:00；非活跃时段只低频 tick（240s）且不成长；最近 10 分钟有
// PvP 时一律算在线。
// 其余覆盖：开服批量落地、经济/征兵/建造、会员权益、后台查看与单独调整。

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use crate::exec::cmds::{hero_skill_pairs, join_skill_pairs};
use crate::load::config::Config;
use crate::load::tables::GameData;
use crate::log::log_line;
use crate::game::land;
use crate::logic::{self, Shared, UserCtx, UserSkill};
use crate::data::store;

mod plan;
mod state;
mod tick;
mod act;
mod guild;
mod admin;

// 六个子模块的公开名字统一在 `ai` 这一层重新导出，`crate::game::ai::X` 对全仓不变。
pub(crate) use plan::*;
pub(crate) use state::*;
pub(crate) use tick::*;
pub(crate) use act::*;
pub(crate) use guild::*;
pub(crate) use admin::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_parse_and_normalize() {
        let mut p = Plan::default();
        p.from_text("enabled=1\ncount=999\nregions=2,1,2\nstrong_ratio=90\nnormal_ratio=90\ntick_secs=0");
        assert!(p.enabled);
        assert_eq!(p.count, MAX_AI);
        assert_eq!(p.regions, vec![1, 2]);
        assert!(p.strong_ratio + p.normal_ratio <= 100);
        assert_eq!(p.tick_secs, 1);
    }

    #[test]
    fn plan_json_roundtrip() {
        let mut p = Plan::default();
        p.enabled = true;
        p.count = 12;
        p.regions = vec![3, 5];
        p.apply_json("{\"count\":7,\"enabled\":0,\"regions\":\"[4,6]\",\"member_ratio\":50}");
        assert_eq!(p.count, 7);
        assert!(!p.enabled);
        assert_eq!(p.regions, vec![4, 6]);
        assert_eq!(p.member_ratio, 50);
    }

    #[test]
    fn recharge_tiers_are_monotonic() {
        let p = Plan::default();
        assert!(p.recharge_weak < p.recharge_normal && p.recharge_normal < p.recharge_strong);
        assert!(p.recharge_weak >= 0 && p.land_diamond >= 0);
        assert!((0..=100).contains(&p.night_ratio));
    }

    #[test]
    fn schedule_respects_day_night_and_war() {
        // 2026-01-01T00:00:00Z = 本地 08:00。
        let base = 1_767_225_600u64;
        assert_eq!(local_hour(base), 8);
        let mut st = AiState {
            account: "ai_0001".into(),
            ..Default::default()
        };
        // 作息表本身：普通账号 08:00 活跃、03:00 休息；夜猫子凌晨 1 点仍活跃、
        // 3 点休息；战争期（最近 10 分钟有 PvP）普通账号凌晨也保持活跃。
        assert!(is_awake_scheduled(&st, base));
        let three_am = base + 19 * 3600;
        assert_eq!(local_hour(three_am), 3);
        assert!(!is_awake_scheduled(&st, three_am));
        st.owl = true;
        assert!(is_awake_scheduled(&st, base + 17 * 3600)); // 本地 01:00
        assert!(!is_awake_scheduled(&st, three_am));
        st.owl = false;
        st.last_attack = three_am - 60;
        assert!(is_awake_scheduled(&st, three_am));
        // 测试服开关打开时，任何时段都在线（否则凌晨看不到 AI 打地）。
        if AI_ALWAYS_AWAKE {
            assert!(is_awake(&st, three_am));
            let mut off = AiState { account: "ai_0001".into(), ..Default::default() };
            off.owl = false;
            assert!(is_awake(&off, base + 19 * 3600));
        }
    }

    #[test]
    fn names_are_unique_and_player_like() {
        let mut names = HashSet::new();
        for i in 0..50 {
            let n = make_name(&mut names, 42, i);
            assert!(n.chars().count() >= 2);
            assert!(!n.starts_with("ai"));
        }
        assert_eq!(names.len(), 50);
    }
}


