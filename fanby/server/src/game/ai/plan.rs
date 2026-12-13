//! AI 计划与配置：难度配比（TierMix）、区服计划（Plan）与三份落盘文件。
//!
//! `data/ai_plan.txt` 是运营在后台改的那份；`ai_state.txt` 是每个 AI 的进度；
//! `ai_host.txt` 是「谁在托管」的名单。三个路径都从这里出，别处不要再拼字符串。

use super::*;

pub const AI_UID_BASE: u32 = 200_000;
pub const MAX_AI: usize = 300;

// ---------------------------------------------------------------------------
// 开服配置
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TierMix {
    Weak,
    Normal,
    Strong,
    Mixed,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub enabled: bool,
    pub count: usize,
    pub regions: Vec<i32>,
    pub strength: TierMix,
    pub strong_ratio: u32,
    pub normal_ratio: u32,
    pub member_ratio: u32,
    pub auto_guild: bool,
    pub max_per_region: usize,
    pub tick_secs: u64,
    pub seed: u64,
    /// 开服一次性发放的氦晶档位（AI 抽卡/加速的来源；真人靠充值）。
    pub recharge_weak: i32,
    pub recharge_normal: i32,
    pub recharge_strong: i32,
    /// 「夜猫子」AI 占比（%）：这部分账号作息延到凌晨，模拟真人里晚上在线的个例。
    pub night_ratio: u32,
    /// 每占一块地的氦晶奖励（模拟真人的占地/攻城奖励）。
    pub land_diamond: i32,
    /// 卡包上限（与客户端 userCardMax 对齐；客户端无 sys_user_config 表时
    /// 回退 CARD_MAX_CAPACITY_SEASON[season-1] = 60000）。真人/AI 共用。
    pub card_max: usize,
}

impl Default for Plan {
    fn default() -> Self {
        Plan {
            // 默认关闭：已有区服升级后不会突然多出一批 AI；新建区服时由后台
            // 写入自己的 ai_plan.txt（默认 20 个，见 admin）。
            enabled: false,
            count: 0,
            regions: vec![1],
            strength: TierMix::Mixed,
            strong_ratio: 20,
            normal_ratio: 50,
            member_ratio: 20,
            auto_guild: true,
            max_per_region: 10,
            tick_secs: 10,
            seed: 20261117,
            recharge_weak: 600,
            recharge_normal: 1500,
            recharge_strong: 4000,
            night_ratio: 20,
            land_diamond: 20,
            card_max: crate::logic::CARD_BAG_MAX,
        }
    }
}

pub(crate) fn plan_path(data_dir: &str) -> String {
    format!("{data_dir}/ai_plan.txt")
}
pub(crate) fn state_path(data_dir: &str) -> String {
    format!("{data_dir}/ai_state.txt")
}
/// 「AI 托管」真实账号名单：每行一个账号。与 ai_state.txt 分开存放，
/// 便于后台/手工增减；启动时并入 states（host=true）。
pub(crate) fn host_path(data_dir: &str) -> String {
    format!("{data_dir}/ai_host.txt")
}

pub(crate) fn read_host_list(data_dir: &str) -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(text) = std::fs::read_to_string(host_path(data_dir)) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            v.push(line.to_string());
        }
    }
    v
}

pub(crate) fn write_host_list(data_dir: &str, list: &[String]) {
    let mut out = String::from("# 每行一个被 AI 托管的真实账号（AI 与玩家共存：玩家仍可操作）\n");
    for a in list {
        out.push_str(a);
        out.push('\n');
    }
    let _ = std::fs::write(host_path(data_dir), out);
}

/// 从 characters.txt 取账号的 uid（第 2 列），托管真实账号时用来对齐
/// 存档行；取不到返回 0（仅影响部分按 uid 取数的展示逻辑）。
pub(crate) fn uid_of(dir: &str, account: &str) -> u32 {
    for line in store::read_chars(&format!("{dir}/characters.txt")).lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 2 && f[0] == account {
            if let Ok(uid) = f[1].parse::<u32>() {
                return uid;
            }
        }
    }
    0
}

pub(crate) fn parse_regions(s: &str) -> Vec<i32> {
    let mut v: Vec<i32> = s
        .split([',', ' ', ';'])
        .filter_map(|p| p.trim().parse::<i32>().ok())
        .filter(|r| (1..=13).contains(r))
        .collect();
    v.sort_unstable();
    v.dedup();
    if v.is_empty() {
        v.push(1);
    }
    v
}

impl Plan {
    pub fn load(data_dir: &str) -> Plan {
        let mut p = Plan::default();
        let Ok(text) = std::fs::read_to_string(plan_path(data_dir)) else {
            return p;
        };
        p.from_text(&text);
        p
    }

    pub fn from_text(&mut self, text: &str) {
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "enabled" => self.enabled = v == "1" || v.eq_ignore_ascii_case("true"),
                "count" => self.count = v.parse().unwrap_or(0),
                "regions" => self.regions = parse_regions(v),
                "strength" => {
                    self.strength = match v {
                        "weak" => TierMix::Weak,
                        "normal" => TierMix::Normal,
                        "strong" => TierMix::Strong,
                        _ => TierMix::Mixed,
                    }
                }
                "strong_ratio" => self.strong_ratio = v.parse().unwrap_or(20),
                "normal_ratio" => self.normal_ratio = v.parse().unwrap_or(50),
                "member_ratio" => self.member_ratio = v.parse().unwrap_or(20),
                "auto_guild" => self.auto_guild = v == "1" || v.eq_ignore_ascii_case("true"),
                "max_ai_per_region" => self.max_per_region = v.parse().unwrap_or(10),
                "tick_secs" => self.tick_secs = v.parse().unwrap_or(10),
                "seed" => self.seed = v.parse().unwrap_or(20261117),
                "recharge_weak" => self.recharge_weak = v.parse().unwrap_or(600),
                "recharge_normal" => self.recharge_normal = v.parse().unwrap_or(1500),
                "recharge_strong" => self.recharge_strong = v.parse().unwrap_or(4000),
                "night_ratio" => self.night_ratio = v.parse().unwrap_or(20),
                "land_diamond" => self.land_diamond = v.parse().unwrap_or(20),
                "card_max" => self.card_max = v.parse().unwrap_or(60000),
                _ => {}
            }
        }
        self.normalize();
    }

    pub(crate) fn normalize(&mut self) {
        self.count = self.count.min(MAX_AI);
        self.strong_ratio = self.strong_ratio.min(100);
        self.normal_ratio = self.normal_ratio.min(100 - self.strong_ratio);
        self.member_ratio = self.member_ratio.min(100);
        self.max_per_region = self.max_per_region.clamp(1, 100);
        self.tick_secs = self.tick_secs.clamp(1, 300);
        self.recharge_weak = self.recharge_weak.max(0);
        self.recharge_normal = self.recharge_normal.max(0);
        self.recharge_strong = self.recharge_strong.max(0);
        self.night_ratio = self.night_ratio.min(100);
        self.land_diamond = self.land_diamond.max(0);
        // 客户端卡包上限最小 1（表值），最大沿用回退常量 60000。
        self.card_max = self.card_max.clamp(1, 60000);
        if self.regions.is_empty() {
            self.regions.push(1);
        }
    }

    pub fn save(&self, data_dir: &str) {
        let text = format!(
            "# AI 玩家配置（后台「AI 管理」页读写；改完重启区服生效）\n\
             enabled={}\ncount={}\nregions={}\nstrength={}\nstrong_ratio={}\n\
             normal_ratio={}\nmember_ratio={}\nauto_guild={}\nmax_ai_per_region={}\n\
             tick_secs={}\nseed={}\nrecharge_weak={}\nrecharge_normal={}\nrecharge_strong={}\nnight_ratio={}\nland_diamond={}\ncard_max={}\n",
            if self.enabled { 1 } else { 0 },
            self.count,
            self.regions
                .iter()
                .map(|r| r.to_string())
                .collect::<Vec<_>>()
                .join(","),
            match self.strength {
                TierMix::Weak => "weak",
                TierMix::Normal => "normal",
                TierMix::Strong => "strong",
                TierMix::Mixed => "mixed",
            },
            self.strong_ratio,
            self.normal_ratio,
            self.member_ratio,
            if self.auto_guild { 1 } else { 0 },
            self.max_per_region,
            self.tick_secs,
            self.seed,
            self.recharge_weak,
            self.recharge_normal,
            self.recharge_strong,
            self.night_ratio,
            self.land_diamond,
            self.card_max,
        );
        let _ = std::fs::write(plan_path(data_dir), text);
    }

    pub fn to_json(&self) -> String {
        format!(
            "{{\"enabled\":{},\"count\":{},\"regions\":[{}],\"strength\":\"{}\",\
             \"strong_ratio\":{},\"normal_ratio\":{},\"member_ratio\":{},\
             \"auto_guild\":{},\"max_per_region\":{},\"tick_secs\":{},\"seed\":{},\
             \"recharge_weak\":{},\"recharge_normal\":{},\"recharge_strong\":{},\
             \"night_ratio\":{},\"land_diamond\":{},\"card_max\":{}}}",
            if self.enabled { 1 } else { 0 },
            self.count,
            self.regions
                .iter()
                .map(|r| r.to_string())
                .collect::<Vec<_>>()
                .join(","),
            match self.strength {
                TierMix::Weak => "weak",
                TierMix::Normal => "normal",
                TierMix::Strong => "strong",
                TierMix::Mixed => "mixed",
            },
            self.strong_ratio,
            self.normal_ratio,
            self.member_ratio,
            if self.auto_guild { 1 } else { 0 },
            self.max_per_region,
            self.tick_secs,
            self.seed,
            self.recharge_weak,
            self.recharge_normal,
            self.recharge_strong,
            self.night_ratio,
            self.land_diamond,
            self.card_max,
        )
    }

    /// 从后台 JSON 覆盖（只认白名单键，缺省字段保持原值）。
    pub fn apply_json(&mut self, body: &str) {
        fn num(body: &str, key: &str) -> Option<i64> {
            let pat = format!("\"{key}\"");
            let i = body.find(&pat)? + pat.len();
            let rest = &body[i..];
            let colon = rest.find(':')? + 1;
            let tail = rest[colon..].trim_start();
            let end = tail
                .find(|c: char| !(c.is_ascii_digit() || c == '-' || c == '.'))
                .unwrap_or(tail.len());
            tail[..end].parse().ok()
        }
        fn text(body: &str, key: &str) -> Option<String> {
            let pat = format!("\"{key}\"");
            let i = body.find(&pat)? + pat.len();
            let rest = &body[i..];
            let colon = rest.find(':')? + 1;
            let tail = rest[colon..].trim_start();
            if let Some(stripped) = tail.strip_prefix('"') {
                let end = stripped.find('"')?;
                return Some(stripped[..end].to_string());
            }
            let end = tail.find([',', '}']).unwrap_or(tail.len());
            Some(tail[..end].trim().to_string())
        }
        if let Some(v) = num(body, "count") {
            self.count = v.max(0) as usize;
        }
        if let Some(v) = num(body, "enabled") {
            self.enabled = v != 0;
        }
        if let Some(v) = text(body, "regions") {
            self.regions = parse_regions(&v.replace(['[', ']'], ""));
        }
        if let Some(v) = text(body, "strength") {
            self.strength = match v.as_str() {
                "weak" => TierMix::Weak,
                "normal" => TierMix::Normal,
                "strong" => TierMix::Strong,
                _ => TierMix::Mixed,
            };
        }
        for (key, slot) in [
            ("strong_ratio", &mut self.strong_ratio),
            ("normal_ratio", &mut self.normal_ratio),
            ("member_ratio", &mut self.member_ratio),
        ] {
            if let Some(v) = num(body, key) {
                *slot = v.clamp(0, 100) as u32;
            }
        }
        if let Some(v) = num(body, "max_per_region") {
            self.max_per_region = v.clamp(1, 100) as usize;
        }
        if let Some(v) = num(body, "auto_guild") {
            self.auto_guild = v != 0;
        }
        if let Some(v) = num(body, "tick_secs") {
            self.tick_secs = v.clamp(1, 300) as u64;
        }
        if let Some(v) = num(body, "recharge_weak") {
            self.recharge_weak = v.max(0) as i32;
        }
        if let Some(v) = num(body, "recharge_normal") {
            self.recharge_normal = v.max(0) as i32;
        }
        if let Some(v) = num(body, "recharge_strong") {
            self.recharge_strong = v.max(0) as i32;
        }
        if let Some(v) = num(body, "night_ratio") {
            self.night_ratio = v.clamp(0, 100) as u32;
        }
        if let Some(v) = num(body, "land_diamond") {
            self.land_diamond = v.max(0) as i32;
        }
        if let Some(v) = num(body, "card_max") {
            self.card_max = v.clamp(1, 60000) as usize;
        }
        self.normalize();
    }
}

