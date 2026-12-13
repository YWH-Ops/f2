//! 放弃领地 / 取消放弃：`56 | 307` 开始、`308` 取消。
//!
//! 客户端链路：`MapSelect_Down.btnDrop(OP_TYPE_GIVEUP=53)` →
//! `TerrainOpUtils.requestDropLand` → 确认框 → `dealWithDropLand` →
//! `dealWithDropConfirm` → `Network.send(NetworkdCmd.WORLD_DESERT_FIELD=56, [wid])`；
//! 取消放弃按钮发 `PacketDefine.PACKET_CANCEL_DROP_LAND=308`。
//! 旧假服两条都没处理，按钮要么不显示、要么点了没反应。
//!
//! 放弃不再是「立刻删地块」：客户端的放弃是有倒计时的——`TerrainCountDown`
//! 遍历 `Tb_world_city`，遇到 `end_time != 0 && userid == 自己 && state ==
//! removing(2)` 就在地块上画倒计时；`TerrainMessageUI.setGiveUpType` 同样靠
//! `state==removing` 把按钮从 `OP_TYPE_GIVEUP` 换成 `OP_TYPE_DEGIVEUP`。
//! 所以这里只把地块标记成「放弃中」，到期由 `finish_drops_if_due` 真正移除。
//!
//! S28 从 `exec/dispatch.rs` 整段搬出，行为零变化；「地块状态变了要重推
//! 2008 + 90005」通过 `CmdCtx::drop_started` 交给调用方收尾。

use std::net::SocketAddr;

use crate::exec::ctx::CmdCtx;
use crate::exec::json::json_int_at;
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::{now_u32, UserCtx};

/// `56 | 307`：开始放弃（进入倒计时）。
pub(crate) fn start(
    user: &mut UserCtx,
    cfg: &Config,
    peer: &SocketAddr,
    text: &str,
    cx: &mut CmdCtx,
) -> String {
    let wid = json_int_at(text, 0).unwrap_or(0) as i32;
    let now = now_u32();
    let ok = user.start_drop(wid, now);
    if ok {
        user.save(&cfg.data_dir);
    }
    // 资源加成要在真正移除后才变，这里先不重算 FieldAdd。
    let del = user
        .lands
        .iter()
        .find(|(w, _, _)| *w == wid)
        .map(|(_, _, d)| *d)
        .unwrap_or(0);
    log_line(&format!(
        "[{peer}] drop land START wid={wid} ({},{}) ok={ok} drop_end={del} in={}s novice={}",
        wid / 10000,
        wid % 10000,
        del.saturating_sub(now),
        user.novice_active(now)
    ));
    if ok {
        cx.drop_started = Some(wid);
    }
    if ok { "{\"result\":1}".to_string() } else { "{\"result\":0}".to_string() }
}

/// `308`：取消放弃（把 state 改回 normal，地块保留，倒计时消失）。
pub(crate) fn cancel(
    user: &mut UserCtx,
    cfg: &Config,
    peer: &SocketAddr,
    text: &str,
    cx: &mut CmdCtx,
) -> String {
    let wid = json_int_at(text, 0).unwrap_or(0) as i32;
    let ok = user.cancel_drop(wid);
    if ok {
        user.save(&cfg.data_dir);
    }
    log_line(&format!(
        "[{peer}] drop land CANCEL wid={wid} ({},{}) ok={ok}",
        wid / 10000,
        wid % 10000
    ));
    if ok {
        cx.drop_started = Some(wid);
    }
    "{\"result\":1}".to_string()
}
