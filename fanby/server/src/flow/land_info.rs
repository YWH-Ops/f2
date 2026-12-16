//! 地块面板（`cmd 21/22`）的城池与资源地口径。
//!
//! 城池走 `city_panel`（耐久 `durability_max`、守军按 `DB_army_count`），
//! 资源地走 `land_def`（等级 / 资源类型 / 满编守军）。命令臂只负责把
//! 这些字段拼成 13 元位置数组（S48）。

use crate::game::{guild, land, world};

/// 城池面板口径：(守军当前, 守军上限, 耐久, 耐久上限)；非城池返回 `None`。
pub fn city_panel(data_dir: &str, wid: i32) -> Option<(i32, i32, i32, i32)> {
    world::city_panel(data_dir, wid)
}

/// 资源地定义（等级 / 资源类型 / 满编守军）。
pub fn land_def(wid: i32) -> land::LandDef {
    land::land_def(wid)
}

/// 守军上限下限（`ConfigData.NPC_RECRUIT_REDIF_MAX` = 100）。
pub fn garrison_max() -> i32 {
    land::GARRISON_MAX
}

/// 地块归属反查 characters.txt：(uid, 名字, 公会 id)。
pub fn land_owner_of(data_dir: &str, wid: i32) -> Option<(u32, String, i32)> {
    guild::land_owner_of(data_dir, wid)
}

/// 公会名（面板 [2] alliance / [3] superAlliance）。
pub fn guild_name_of(data_dir: &str, gid: i32) -> Option<String> {
    guild::guild_name_of(data_dir, gid)
}
