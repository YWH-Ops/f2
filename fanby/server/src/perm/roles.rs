//! 公会职位 → 能不能干某件事（纯函数，取值同 `position` / `official_id`）。

pub const CHAIRMAN: u32 = 1;
pub const VICE: u32 = 2;
#[allow(dead_code)] // 职位常量：现用数字 3/4
pub const OFFICER: u32 = 3;
#[allow(dead_code)] // 职位常量：现用数字 3/4
pub const OFFICER_2: u32 = 4;
pub const COMMANDER: u32 = 5;

/// 插公会标记（Tb_world_mark）／发布公会作战（描述框里的 `@OP` 任务）。
///
/// 注意只到 1/2/5：客户端地图菜单也是按 `official_id` 这三档才显示「公会标记」，
/// 官员（3/4）在原版里没有这个入口，别在这里放宽。
pub fn may_place_mark(official: u32) -> bool {
    matches!(official, CHAIRMAN | VICE | COMMANDER)
}

/// 审批入会申请（104 列表 / 105 处理）：只有会长与副会长。
pub fn may_approve_join(position: u32) -> bool {
    matches!(position, CHAIRMAN | VICE)
}

/// 公会管理类操作（改公告、设职位、踢人、解散）：会长/副会长。
pub fn may_manage_guild(position: u32) -> bool {
    matches!(position, CHAIRMAN | VICE)
}

/// 解散公会：只有会长。副会长能管理日常事务，但不能把整个公会抹掉。
pub fn may_dissolve_guild(position: u32) -> bool {
    position == CHAIRMAN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_permission_is_chairman_vice_commander() {
        assert!(may_place_mark(1));
        assert!(may_place_mark(2));
        assert!(may_place_mark(5));
        // 官员（3/4）在原版客户端没有插旗入口，服务端不能放宽
        assert!(!may_place_mark(3));
        assert!(!may_place_mark(4));
        assert!(!may_place_mark(0));
    }

    #[test]
    fn apply_approval_is_chairman_vice_only() {
        assert!(may_approve_join(1));
        assert!(may_approve_join(2));
        assert!(!may_approve_join(5));
        assert!(!may_approve_join(0));
        assert_eq!(may_manage_guild(3), false);
    }

    #[test]
    fn only_chairman_may_dissolve() {
        assert!(may_dissolve_guild(CHAIRMAN));
        assert!(!may_dissolve_guild(VICE));
        assert!(!may_dissolve_guild(COMMANDER));
        assert!(!may_dissolve_guild(0));
    }
}
