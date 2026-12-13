// 势力值（MIGHT_* 表 + UserCtx::forces_power）


use super::*;

/// 个人势力值基数：原版为 0（势力值全部来自土地/建筑等加成项，
/// 客户端文案「势力值达到500开启世界排行」即从 0 起累积）。
pub const MIGHT_BASE: i32 = 0;
/// 每块占领土地按等级提供的势力值（1..9 级）。
/// 原版数值，出处：客户端 langcn `gameFunctionalIntroData_13_subtitle_1`
/// （lang_en 同串 16EC7）——「土地Lv.1 +3 / Lv.2 +9 / Lv.3 +19 / Lv.4 +37 /
/// Lv.5 +158 / Lv.6 +197 / Lv.7 +237 / Lv.8 +280 / Lv.9 +325」。
pub const MIGHT_LAND: [i32; 9] = [3, 9, 19, 37, 158, 197, 237, 280, 325];

/// 势力值（AttrUser.power）：客户端个人榜 <500 直接清空（RankingOverview），
/// 公会总览/成员列表也读它。
impl UserCtx {
    /// 个人势力值：客户端排行榜/公会成员列表只读该字段，无本地公式
    /// （UserData.getUserForcesPower 仅取 AttrUser.power）。
    /// 按每级占领土地对应的势力值表求和（1级3 … 9级325），
    /// 不把英雄卡牌计入。
    pub fn forces_power(&self) -> i32 {
        let land_power: i32 = self
            .lands
            .iter()
            .map(|(w, _, _)| {
                let lv = crate::game::land::land_def(*w).level as usize;
                MIGHT_LAND.get(lv.wrapping_sub(1)).copied().unwrap_or(0)
            })
            .sum();
        MIGHT_BASE + land_power
    }
}

pub(crate) fn user_guild_name(user: &UserCtx) -> String {
    if user.guild_id <= 0 {
        return String::new();
    }
    // 登录时已按 data_dir 缓存，避免 pb 层再依赖目录参数。
    user.guild_name.clone()
}
