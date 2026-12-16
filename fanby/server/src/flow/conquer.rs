//! 出征（`cmd 6`）的玩法判定：地面事件、敌对关系、特殊地形。
//!
//! 命令臂只保留参数解析、回包与推送组装（S48）：`exec/arms` 不再直接
//! 引用 `crate::game`，世界 / 公会 / 地块规则一律经这一层。

use crate::game::{event, guild, land, world};

/// 目标格上的地面事件（经验箱 / 卡包 / 流寇 / 黑市经验箱）。
pub fn field_event(
    data_dir: &str,
    account: &str,
    wid: i32,
    now: u64,
) -> Option<event::FieldEvent> {
    event::at(data_dir, account, wid, now)
}

/// 扫荡领取后移除事件，客户端事件图标随之消失。
pub fn drop_event(data_dir: &str, account: &str, wid: i32) {
    event::drop_at(data_dir, account, wid);
}

/// 目标地属于其他账号时，两个公会是否任一方向敌对（只有敌对才允许开战）。
pub fn hostile_with(data_dir: &str, my_guild: i32, other_account: &str) -> bool {
    let other_guild = guild::guild_id_of(data_dir, other_account);
    guild::hostile_between(data_dir, my_guild, other_guild)
}

/// 水面 / 山体 / 城墙码头附属格不可直接占领；city_type=8 的 NPC 城池
/// 本体允许 cmd6 出征，行军到期后由 world::attack_city 逐波攻城。
pub fn unoccupiable(wid: i32) -> bool {
    land::is_special(wid) || world::is_city_area(wid)
}
