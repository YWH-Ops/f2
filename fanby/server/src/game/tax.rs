// 内政-税收（ Tb_user_revenue / cmd 750 REVENUE / 751 REVENUE_CLEAR_CD ）。
//
// 客户端 InternalAffairTaxation.taxChange 完全读服务端下发的
// DbTableDesList.user_revenue 表行：
//   userid            键
//   revenue_info      "时间,金额;时间,金额"（StringUtil.AnalyzeMsg 拆成
//                     [[时间,金额],...]，槽位 lbl_timing_i/lbl_money_i 显示）
//   revenue_time      上次征税时间；serverTime - revenue_time <= REVENUE_CD
//                     且 revenue_info 非空 -> 进入 CD 倒计时（征税按钮隐藏）
//   next_refresh_time 客户端 PushUtil.reloadTaxPush 用它设推送闹钟
//   force_count       今日强征次数；taxChange 用
//                     REVENUE_FORCE_COUNT_A_DAY - force_count 显示剩余
// 配置常量取自客户端 ConfigData（84426a9f64ec/864k...ConfigData.js）：
//   REVENUE_COUNT_A_DAY=3、REVENUE_FORCE_COUNT_A_DAY=3、REVENUE_CD=7200s、
//   REVENUE_CLEAR_CD_MONEY=20、REVENUE_FORCE_MONEY=20。
//
// 独立存 data/tax.txt（account 维度）：后台「保存玩家」会把 characters.txt
// 按固定列重写，新增列会被丢掉，所以不能挂在 characters.txt 上。

use crate::data::store;

pub const TAX_CD: u32 = 7200;
pub const TAX_FREE_DAILY: i32 = 3;
pub const TAX_FORCE_DAILY: i32 = 3;
#[allow(dead_code)] // 原版数值表：对应功能未接
pub const TAX_CLEAR_CD_MONEY: i32 = 20;
#[allow(dead_code)] // 原版数值表：对应功能未接
pub const TAX_FORCE_MONEY: i32 = 20;

const TAX_FILE: &str = "tax.txt";

#[derive(Clone, Debug)]
pub struct TaxState {
    /// 已征条目 [(征税时间, 金额)]，最多 TAX_FREE_DAILY + TAX_FORCE_DAILY 条。
    pub revenue_info: Vec<(u32, i64)>,
    pub revenue_time: u32,
    pub next_refresh_time: u32,
    pub force_count: i32,
    /// 上次每日重置的 GMT 日（ts / 86400），跨天清零次数与条目。
    pub day: u32,
}

impl Default for TaxState {
    fn default() -> Self {
        TaxState {
            revenue_info: Vec::new(),
            revenue_time: 0,
            next_refresh_time: 0,
            force_count: 0,
            day: 0,
        }
    }
}

impl TaxState {
    pub fn day_of(ts: u32) -> u32 {
        ts / 86400
    }

    /// 跨天重置每日次数与已征条目（客户端同样按 GMT0:00 归零）。
    pub fn daily_reset(&mut self, now: u32) {
        let d = Self::day_of(now);
        if self.day != d {
            self.day = d;
            self.revenue_info.clear();
            self.force_count = 0;
        }
    }

    /// revenue_info 的线上格式："时间,金额;时间,金额"。
    pub fn info_string(&self) -> String {
        self.revenue_info
            .iter()
            .map(|(t, a)| format!("{t},{a}"))
            .collect::<Vec<_>>()
            .join(";")
    }

    /// Tb_user_revenue 行（90005 推送 / 登录包都用这个形状）。
    pub fn row_json(&self, user_id: u32) -> String {
        format!(
            "{{\"userid\":{user_id},\"force_count\":{},\"revenue_info\":\"{}\",\"next_refresh_time\":{},\"revenue_time\":{}}}",
            self.force_count,
            self.info_string(),
            self.next_refresh_time,
            self.revenue_time,
        )
    }

    pub fn encode(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}",
            self.revenue_time,
            self.next_refresh_time,
            self.force_count,
            self.day,
            self.info_string()
        )
    }

    pub fn decode(s: &str) -> Option<TaxState> {
        let f: Vec<&str> = s.split('\t').collect();
        if f.len() < 5 {
            return None;
        }
        let mut info = Vec::new();
        if !f[4].is_empty() {
            for part in f[4].split(';') {
                let mut it = part.split(',');
                let t = it.next()?.parse().ok()?;
                let a = it.next()?.parse().ok()?;
                info.push((t, a));
            }
        }
        Some(TaxState {
            revenue_time: f[0].parse().unwrap_or(0),
            next_refresh_time: f[1].parse().unwrap_or(0),
            force_count: f[2].parse().unwrap_or(0),
            day: f[3].parse().unwrap_or(0),
            revenue_info: info,
        })
    }
}

/// 税收金额：与主城等级挂钩（1 级 1000，每级 +1000）。
pub fn tax_amount(level: i32) -> i64 {
    (level.max(1) as i64) * 1000
}

pub fn read_state(data_dir: &str, account: &str) -> TaxState {
    if account.is_empty() {
        return TaxState::default();
    }
    let path = format!("{data_dir}/{TAX_FILE}");
    let raw = store::read_chars(&path);
    for line in raw.lines() {
        let l = line.trim_end();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let mut it = l.splitn(2, '\t');
        let head = it.next().unwrap_or("");
        if head == account {
            if let Some(st) = TaxState::decode(it.next().unwrap_or("")) {
                crate::log::log_line(&format!(
                    "[tax] read_state loaded entries={} force={}",
                    st.revenue_info.len(),
                    st.force_count
                ));
                return st;
            }
        }
    }
    TaxState::default()
}

pub fn write_state(data_dir: &str, account: &str, st: &TaxState) {
    if account.is_empty() {
        return;
    }
    let path = format!("{data_dir}/{TAX_FILE}");
    let acct = account.to_string();
    let body = st.encode();
    let _ = store::update_chars(&path, move |cur| {
        let mut lines: Vec<String> = Vec::new();
        let mut replaced = false;
        for line in cur.lines() {
            let l = line.trim_end();
            if l.trim().is_empty() || l.starts_with('#') {
                lines.push(l.to_string());
            } else if l.split('\t').next() == Some(acct.as_str()) {
                lines.push(format!("{acct}\t{body}"));
                replaced = true;
            } else {
                lines.push(l.to_string());
            }
        }
        if !replaced {
            lines.push(format!("{acct}\t{body}"));
        }
        lines.join("\n")
    });
}
