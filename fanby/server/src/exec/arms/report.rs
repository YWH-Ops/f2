//! 战报：`10` GET_ALL_BATTLE_REPORT_PROFILE_CMD（列表心跳）与 `11`
//! GET_THE_BATTLE_REPORT_CMD（单条详情）。
//!
//! 两条的 json 段都只是「非空对象」`{}`，真正的数据在 pb 段
//! （`BattleReportProfileList` / `BattleReportDetailInfo`，由 `reply_pb` 生成）。
//! 它们的副作用是**已读高水位**：`user.reports_read = 最大 battleId`。
//!
//! 注意 `{}`（2 字节）与空串是两回事：C++ `GCJsonCmdHandler` 把空 json 交给
//! `onCallback` 会 `console.log(error)+return`，不清 `m_bNeedResendCmd`，
//! 客户端就会反复重发、弹「网络不给力」。
//!
//! S35 从 `exec/dispatch.rs` 整段搬出，行为零变化。

use crate::log::log_line;
use crate::exec::json::json_int_at;
use crate::load::config::Config;
use crate::logic::UserCtx;

/// `10` 打开战报列表即视为已读：客户端 `RemindManager.unreadMessageUpdata`
/// 收到 `read:0` 会拉一次 cmd 10，标记后下次心跳重推 `read:1`，
/// 不再每 30 秒循环弹「占领土地成功」。
///
/// 客户端每 30 秒会连发 6 次这条心跳。旧实现每次都全量重写
/// `characters.txt`（全局锁），既卡又会把本连接的旧内存状态写回，
/// 覆盖其它连接刚做的下阵/升级 —— 这也是「时灵时不灵」的来源。
/// 只在已读数真的变化时才落盘。已读语义 = battleId 高水位。
pub(crate) fn list(user: &mut UserCtx, cfg: &Config) -> String {
    let n = user.battles.last().map(|b| b.battle_id).unwrap_or(0) as usize;
    if user.reports_read != n {
        user.reports_read = n;
        user.save(&cfg.data_dir);
    }
    "{}".to_string()
}

/// `11` 单条战报：json=[battleId]，pb 段回 `BattleReportDetailInfo`
/// （`ReportData.receiveOneReport`）。已读高水位取 `max`。
pub(crate) fn detail(user: &mut UserCtx, cfg: &Config, text: &str) -> String {
    let battle_id = json_int_at(text, 0).unwrap_or(1).max(1) as usize;
    user.reports_read = user.reports_read.max(battle_id);
    user.save(&cfg.data_dir);
    log_line(&format!("[report] detail open id={battle_id} read={}", user.reports_read));
    "{}".to_string()
}
