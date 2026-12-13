// 建造时长与数值表（含英雄血量公式）


use super::*;

// ---------------------------------------------------------------------------
// 主城设施升级队列
//
// 客户端 TechUpgradeDialog.setBuildState 读 Tb_build.state：
//   0=normal / 1=upgrade / 2=demolition，state=1 才显示 panel_upgrading；
// 倒计时与「立即完成」钻石花费都用 Tb_build.end_time - UserData.getServerTime()
// （unix 秒）。Tb_user_city.state 用 CommonData.cityState.building = 1。
// 所以服务端必须真的维护带起止时间的队列，收到 cmd 14 立刻改等级 = 秒升级。
// ---------------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildJob {
    pub build_id: i32,
    pub from_level: i32,
    pub to_level: i32,
    pub start: u64,
    pub end: u64,
    pub state: i32, // 1=升级中 / 2=拆除(降级)中
}

/// 升级耗时（秒）。默认 30 秒起、每级 +10 秒，能看清倒计时又不用久等；
/// STARDUST_BUILD_SECS 可整体覆盖（协议自测设 3 秒）。
pub fn build_duration(level: i32) -> u64 {
    if let Ok(v) = std::env::var("STARDUST_BUILD_SECS") {
        if let Ok(secs) = v.parse::<u64>() {
            return secs.max(1);
        }
    }
    30 + 10 * level.max(0) as u64
}

// ---------------------------------------------------------------------------
// 新手保护期 / 放弃土地倒计时
//
// 客户端没有「放弃耗时」的权威值：TerrainCountDown 用
// ConfigData.FIELD_DEL_TIME(=1800) 只画进度，真正的到期时间来自服务端下发的
// Tb_world_city.end_time。新手保护期同理：ConfigData.PROTECT_TIME_BORN
// (=172800) 只是客户端的说明文案用的常量，保护是否生效看
// Tb_world_city.protect_end_time / 2008 第 6 字段。
// ---------------------------------------------------------------------------
pub const PROTECT_TIME_BORN: u32 = 172800; // 48h 新手保护（主城保护区）
pub const FIELD_DEL_TIME: u32 = 1800; // 平时放弃资源地 30 分钟
pub const NEWBIE_FIELD_DEL_TIME: u32 = 300; // 新手期放弃更快：5 分钟

/// 放弃一块资源地需要的秒数。STARDUST_DROP_SECS 可整体覆盖（协议自测设 2 秒）。
pub fn drop_duration(novice: bool) -> u32 {
    if let Ok(v) = std::env::var("STARDUST_DROP_SECS") {
        if let Ok(secs) = v.parse::<u32>() {
            return secs.max(1);
        }
    }
    if novice {
        NEWBIE_FIELD_DEL_TIME
    } else {
        FIELD_DEL_TIME
    }
}

/// 兵营（CommonData.cityBuildDefine.bingying = 30）每级提供的兵力上限加成。
/// 客户端 HeroUtil.getHeroMaxHpInCommonArmy 的算法是
///   level * 100 + getHeroHpMaxAddByTechJinJie(advance, quality)   // 本版本恒 0
///   + DB_build_cost[3000 + 兵营等级].effect[0][1]
/// 1 级兵营时客户端面板显示「当前兵力 40/300」、可征 260，即 effect=200，
/// 服务端必须用同一套数字，否则征完兵客户端仍显示 100/300（差 200）。
pub fn bingying_hp_add(level: i32) -> i32 {
    match level {
        l if l <= 0 => 0,
        1 => 200,
        2 => 300,
        3 => 400,
        4 => 500,
        _ => 600,
    }
}

/// 武将「基础兵力」= 等级 * 100（1 级 100、升一级 +100）。
///
/// 这是**当前兵力的下限**，也是「这个武将本来该有多少人」：
/// 打输了、重伤了，兵力最多掉到基础值，绝不会掉成 40 这种碎数
/// （旧实现用 `上限 * 2 / 5`，1 级 100 上限算出来正好 40）。
/// 同时它还给征兵面板当「还差多少」的基准，所以必须和客户端一致。
pub fn hero_base_hp(h: &Hero) -> i32 {
    (h.level * 100).max(100)
}

/// 武将兵力上限（客户端 HeroUtil.getHeroMaxHpInCommonArmy）。
pub fn hero_max_hp(h: &Hero, bingying_level: i32) -> i32 {
    (hero_base_hp(h) + bingying_hp_add(bingying_level)).max(100)
}

/// 派生「客户端该看到的当前兵力」：夹在 [基础兵力, 上限] 之间。
///
/// h.hp_cur 为 0 只代表「还没算过」（老存档/刚招募），按基础兵力补齐；
/// 一旦有值就夹下限——这就是用户要的「无论伤得多重都保持 100 兵，
/// 不能突破成 40」：40 来自旧公式 `上限*2/5`，1 级上限 100 时正好 40。
pub fn hero_eff_hp(h: &Hero, max_hp: i32) -> i32 {
    let base = hero_base_hp(h).min(max_hp);
    let cur = if h.hp_cur > 0 { h.hp_cur } else { base };
    cur.clamp(base, max_hp)
}

pub(crate) fn builds_path(data_dir: &str) -> String {
    format!("{data_dir}/builds.txt")
}
