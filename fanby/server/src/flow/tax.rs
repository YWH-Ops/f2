//! 内政税收（`750` 征收 / `751` 清 CD）：CD、每日次数与金额。
//!
//! 规则常量来自客户端 `ConfigData`：CD=7200s、免费 3 次/日、强征 3 次/日。
//! 命令臂只做「取 force 参数 → 调这里 → 推 90005」（S48）。

use crate::game::tax::{self, TaxState};

/// `751` 清 CD：上次征税时间归零，已征条目保留。
pub fn clear_cd(tax: &mut TaxState, now: u32) -> bool {
    tax.daily_reset(now);
    tax.revenue_time = 0;
    tax.next_refresh_time = 0;
    true
}

/// `750` 征税：`force` = 强征（消耗钻石，独立次数）。
///
/// CD 中（已有条目且未到 7200s）直接拒绝；客户端此时也不显示征税按钮，
/// 这是防御性校验。
pub fn revenue(tax: &mut TaxState, level: i32, force: bool, now: u32) -> bool {
    tax.daily_reset(now);
    let in_cd =
        !tax.revenue_info.is_empty() && now.saturating_sub(tax.revenue_time) <= tax::TAX_CD;
    if in_cd {
        return false;
    }
    if force {
        if tax.force_count >= tax::TAX_FORCE_DAILY {
            return false;
        }
        tax.force_count += 1;
    } else if tax.revenue_info.len() as i32 >= tax::TAX_FREE_DAILY {
        return false;
    }
    tax.revenue_info.push((now, tax::tax_amount(level)));
    tax.revenue_time = now;
    tax.next_refresh_time = now + tax::TAX_CD;
    true
}

pub fn write_state(data_dir: &str, account: &str, tax: &TaxState) {
    tax::write_state(data_dir, account, tax);
}
