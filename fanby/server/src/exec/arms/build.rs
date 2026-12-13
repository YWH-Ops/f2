//! 城建：`13` BUILDING_BUILD / `14` BUILDING_UPGRADE / `15` BUILDING_DEGRADE，
//! 以及 `16` 取消建造、`19` 立即完成（花钻石）。
//!
//! 客户端真实抓包是单参数 json=[build_id_u]，其中
//!   build_id_u = cityWid*100 + buildId（PoliticsUtil.getBuildInfo）
//! 例：cmd=14 json=[148091710] = 升级市政厅 10。
//! 旧实现取 json_int_at(text,1) 当 buildId，单参数时会 fallback 到
//! 148091710 整个数，升级按钮因此一直空转。这里同时兼容自测脚本用的
//! 两参数格式 [cityWid, buildId]。
//! 客户端 receiveMegAfterBuildingChange 不解析回包，只看随后 90005
//! 推下来的 Tb_build / Tb_user_city / Tb_build_effect_city，所以必须
//! 真改等级并推 {build_packet}（推送由 dispatch 统一收尾，见 `exec/deliver`）。
//!
//! S32 从 `exec/dispatch.rs` 整段搬出，行为零变化；第二个返回值即原来的
//! `cx.refresh_attr = true`。

use std::net::SocketAddr;

use crate::exec::json::json_int_at;
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::{build_max_level, UserCtx};

pub(crate) fn upsert(
    user: &mut UserCtx,
    cfg: &Config,
    peer: &SocketAddr,
    cmd_id: u32,
    text: &str,
) -> (String, bool) {
    let first = json_int_at(text, 0).unwrap_or(0) as i32;
    let second = json_int_at(text, 1).unwrap_or(0) as i32;
    let build_id = if (1..=99).contains(&second) {
        second // [cityWid, buildId]
    } else if first > 99 {
        first % 100 // [build_id_u]
    } else {
        first // 直接给 buildId
    };
    let cur = user.build_level(build_id);
    let max_lv = build_max_level(build_id);
    let next = match cmd_id {
        13 => cur.max(1).min(max_lv),
        14 => (cur + 1).min(max_lv),
        _ => (cur - 1).max(0),
    };
    // 不再瞬间改等级：入队并下发 state=1 + end_time，
    // 客户端 TechUpgradeDialog 才会显示「升级中 + 倒计时」。
    let ok = build_id > 0 && next != cur && user.build_job.is_none();
    if ok {
        let state = if cmd_id == 15 { 2 } else { 1 };
        user.start_build_job(build_id, cur, next, state);
        user.save(&cfg.data_dir);
        let j = user.build_job.as_ref().unwrap();
        log_line(&format!(
            "[{peer}] build {build_id} queued {cur} -> {next} state={} start={} end={} ({}s)",
            j.state,
            j.start,
            j.end,
            j.end - j.start
        ));
        ("{\"result\":1}".to_string(), true)
    } else {
        log_line(&format!(
            "[{peer}] build {build_id} rejected cur={cur} next={next} busy={}",
            user.build_job.is_some()
        ));
        ("{\"result\":0}".to_string(), false)
    }
}

/// 取消建造：清空队列、等级不变，靠 90005 里 state=0 关掉升级中面板。
pub(crate) fn cancel(user: &mut UserCtx, cfg: &Config) -> (String, bool) {
    let ok = user.cancel_build_job();
    if ok {
        user.save(&cfg.data_dir);
    }
    (
        if ok {
            "{\"result\":1}".to_string()
        } else {
            "{\"result\":0}".to_string()
        },
        ok,
    )
}

/// 立即完成（花钻石）：跳过剩余倒计时，直接结算等级。
pub(crate) fn finish_now(user: &mut UserCtx, cfg: &Config) -> (String, bool) {
    let ok = user.finish_build_now();
    if ok {
        user.save(&cfg.data_dir);
    }
    (
        if ok {
            "{\"result\":1}".to_string()
        } else {
            "{\"result\":0}".to_string()
        },
        ok,
    )
}
