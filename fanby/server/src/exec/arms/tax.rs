//! 内政-税收：`750` REVENUE / `751` REVENUE_CLEAR_CD。
//!
//! 客户端 `InternalAffairTaxation`：
//!   `btnTax.onClick`     → `REVENUE [0]`         免费征税（每日 3 次）
//!   `btnForce.onClick`   → `REVENUE [1]`         强征（20 钻石，每日 3 次）
//!   `btnClearCD.onClick` → `REVENUE_CLEAR_CD []` 清 CD（20 钻石）
//! 规则常量取自客户端 `ConfigData`：CD=7200s、免费 3 次/日、强征 3 次/日、
//! 清 CD/强征各 20 钻石。界面刷新全靠 `taxChange` 读 `Tb_user_revenue` 行，
//! 所以改完必须自己推 90005 —— 这也是本函数要多带一个 `s` 的原因。
//!
//! S31 从 `exec/dispatch.rs` 整段搬出，行为零变化。

use std::net::{SocketAddr, TcpStream};

use crate::exec::json::json_int_at;
use crate::exec::wire::{self, JsonCmd, Packet};
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::{now_u32, UserCtx};

pub(crate) fn revenue(
    s: &mut TcpStream,
    peer: &SocketAddr,
    cfg: &Config,
    user: &mut UserCtx,
    cmd_id: u32,
    text: &str,
) -> std::io::Result<String> {
    let now = now_u32();
    let ok = if cmd_id == 751 {
        crate::flow::tax::clear_cd(&mut user.tax, now)
    } else {
        let force = json_int_at(text, 0).unwrap_or(0) == 1;
        crate::flow::tax::revenue(&mut user.tax, user.level, force, now)
    };
    if ok {
        crate::flow::tax::write_state(&cfg.data_dir, &user.account, &user.tax);
    }
    log_line(&format!(
        "[{peer}] tax cmd={cmd_id} ok={ok} entries={} force={} rev_time={}",
        user.tax.revenue_info.len(),
        user.tax.force_count,
        user.tax.revenue_time,
    ));
    // 推 90005 更新行，客户端 DbDataChange.changeData -> UIUpdateManager
    // UPDATE -> taxChange 刷新槽位/按钮。
    let row = format!("[[2,\"Tb_user_revenue\",{}]]", user.tax.row_json(user.user_id));
    let gp = JsonCmd {
        cmd_id: 90005,
        json: row.clone().into_bytes(),
        pb: Vec::new(),
    };
    log_line(&format!("[{peer}] -> push GCJsonCmd cmd=90005 json={row}"));
    crate::logic::send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
    Ok(if ok {
        "{\"result\":1}".to_string()
    } else {
        "{\"result\":0}".to_string()
    })
}
