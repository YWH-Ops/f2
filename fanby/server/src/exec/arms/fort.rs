//! 玩家前线要塞（`city_type=4`）：`53` 建造 / `54` 拆除 / `55` 取消建造。
//!
//! 原版 `buildCfgId = LandBuildUtil.buildCfgIdList.fortType(2)`，服务端按
//! 真实倒计时落盘，供公会任务判断「范围内要塞等级/数量」。
//!
//! 三条都必须**立刻广播世界视图**：客户端格子上的工地贴图与施工倒计时靠
//! `Tb_world_city(city_type=4, state=1, end_time)` 这一行，不主动推就只能等
//! 下一次心跳（≤30s）或世界事件，玩家会看到「自己刚建的要塞没有倒计时」
//! 或「拆掉的塞还挂在原地」。
//!
//! S36 从 `exec/dispatch.rs` 整段搬出，行为零变化。

use std::net::SocketAddr;

use crate::exec::reply::broadcast_world;
use crate::exec::json::{json_int_at, json_string_at};
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::{unix_now, Shared, UserCtx};

/// 原版 `DB_world_build` city_type=4（要塞）的 `res_cost`：
/// 木头 8000 / 石头 10000 / 金属 8000 / 食物 8000。资源不够就建不了，
/// 与客户端本地校验一致；不够时不动任何数据。
const FORT_COST: [i32; 4] = [8000, 10000, 8000, 8000];

pub(crate) fn build(
    cfg: &Config,
    shared: &Shared,
    user: &mut UserCtx,
    peer: &SocketAddr,
    text: &str,
) -> String {
    let wid = json_int_at(text, 0).unwrap_or(0) as i32;
    let name = json_string_at(text, 2)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| user.name.clone());
    crate::flow::fort::finish_for(&user.data_dir, user.user_id, unix_now());
    let owns = user.lands.iter().any(|(w, _, _)| *w == wid);
    if user.res.iter().zip(FORT_COST.iter()).any(|(r, c)| *r < *c) {
        log_line(&format!(
            "[{peer}] fort build wid={wid} rejected: res_not_enough"
        ));
        "[-1]".to_string()
    } else {
        // 名字由服务端按规则生成（编号+城名/州郡名），忽略客户端传来的自由文本。
        match crate::flow::fort::build(
            &user.data_dir,
            user.user_id,
            &name,
            user.guild_id,
            wid,
            owns,
            user.region,
            unix_now(),
        ) {
            Ok(f) => {
                for (r, c) in user.res.iter_mut().zip(FORT_COST.iter()) {
                    *r -= *c;
                }
                user.save(&user.data_dir);
                log_line(&format!(
                    "[{peer}] fort build wid={wid} gid={} lv={} end={}",
                    user.guild_id, f.level, f.end
                ));
                broadcast_world(cfg, shared, user.region);
                "[1]".to_string()
            }
            Err(e) => {
                log_line(&format!("[{peer}] fort build wid={wid} rejected: {e}"));
                "[-1]".to_string()
            }
        }
    }
}

pub(crate) fn remove(cfg: &Config, shared: &Shared, user: &UserCtx, peer: &SocketAddr, text: &str) -> String {
    let wid = json_int_at(text, 0).unwrap_or(0) as i32;
    if crate::flow::fort::remove(&user.data_dir, wid) {
        // 拆塞后该行应立刻从客户端地图上消失（否则工地还挂在原地）。
        log_line(&format!("[{peer}] fort remove wid={wid} ok"));
        broadcast_world(cfg, shared, user.region);
        "[1]".to_string()
    } else {
        log_line(&format!("[{peer}] fort remove wid={wid} not-found"));
        "[-1]".to_string()
    }
}

pub(crate) fn cancel(cfg: &Config, shared: &Shared, user: &UserCtx, peer: &SocketAddr, text: &str) -> String {
    let wid = json_int_at(text, 0).unwrap_or(0) as i32;
    if crate::flow::fort::cancel(&user.data_dir, user.user_id, wid) {
        // 取消建造同理：立即撤掉工地行。
        log_line(&format!("[{peer}] fort cancel wid={wid} ok"));
        broadcast_world(cfg, shared, user.region);
        "[1]".to_string()
    } else {
        log_line(&format!("[{peer}] fort cancel wid={wid} not-found"));
        "[-1]".to_string()
    }
}
