//! 迷你地图三条：MINI_MAP_WORLD_INFO(261) / MINI_MAP_REGION_INFO(262) /
//! MINI_MAP_ALLY(263)。
//!
//! 大地图「我方势力 / 公会作战」里的成员蓝点依赖 262 的
//! `unionMemberList`，原先落到通用分支只回 `{"result":0}`，
//! 客户端 `data[2]` 不存在，`drawUnionMemberNode` 一个点都画不出来。
//!
//! 从 `exec/dispatch.rs` 的 `261 | 262 | 263` 三条臂整段搬出（S26），
//! 三条都不读写跨分支标志。

use crate::exec::json::json_int_at;
use crate::exec::reply::{mini_map_ally_json, mini_map_region_json, mini_map_world_json};
use crate::load::config::Config;
use crate::logic::UserCtx;

pub(crate) fn world_map(cfg: &Config) -> String {
    mini_map_world_json(cfg)
}

pub(crate) fn region_map(user: &UserCtx, cfg: &Config, text: &str) -> String {
    let region = json_int_at(text, 0).unwrap_or(user.region as i64) as i32;
    mini_map_region_json(user, cfg, region)
}

pub(crate) fn ally_map(user: &UserCtx, cfg: &Config) -> String {
    mini_map_ally_json(user, cfg)
}
