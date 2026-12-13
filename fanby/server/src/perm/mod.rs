//! 权限层：谁能在公会里做管理动作。
//!
//! 客户端把职位存在两处：成员表里的 `position`，和 `Tb_user_union_attr` 的
//! `official_id`（UserData.isUnionLeader / isUnionManager 只读后者）。两处取值
//! 同构：1=会长 2=副会长 3/4=官员 5=指挥官 0=普通成员。
//! 判定集中在这里，避免每个玩法模块各写一遍 `matches!(x, 1 | 2 | 5)`。

pub mod roles;
