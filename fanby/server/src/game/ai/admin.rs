//! 后台 API 支撑：计划读写、AI 列表、状态字段热改、踢人。
//!
//! 只做「JSON 字符串 ↔ 内部结构」的转换，真正的 HTTP 在 `gateway/admin_http.rs`。

use super::*;

pub(crate) fn update_state(handle: &Arc<AiHandle>, st: &AiState) {
    let dir = handle.cfg.data_dir.clone();
    let mut states = handle.states.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(slot) = states.iter_mut().find(|s| s.account == st.account) {
        *slot = st.clone();
    } else {
        states.push(st.clone());
    }
    save_states(&dir, &states);
}

// ---------------------------------------------------------------------------
// 后台 API 支撑
// ---------------------------------------------------------------------------

pub fn plan_json(instance: u32) -> Option<String> {
    let h = handle_of(instance)?;
    let p = h.plan.lock().unwrap_or_else(|e| e.into_inner()).clone();
    Some(p.to_json())
}

/// 直接按数据目录读/写配置：区服未运行时后台也能看和改，下次启动生效。
pub fn read_plan_json(data_dir: &str) -> String {
    Plan::load(data_dir).to_json()
}

pub fn write_plan(data_dir: &str, body: &str) -> bool {
    let _ = std::fs::create_dir_all(data_dir);
    let mut p = Plan::load(data_dir);
    p.apply_json(body);
    p.save(data_dir);
    true
}

pub fn save_plan(instance: u32, body: &str) -> bool {
    let Some(h) = handle_of(instance) else {
        return false;
    };
    let mut p = h.plan.lock().unwrap_or_else(|e| e.into_inner());
    p.apply_json(body);
    p.save(&h.cfg.data_dir);
    true
}

pub fn list_json(instance: u32) -> String {
    let Some(h) = handle_of(instance) else {
        return "[]".to_string();
    };
    let dir = h.cfg.data_dir.clone();
    let states = h.states.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut out = Vec::new();
    for s in states {
        // 公会/势力值从存档行取，避免再加载整个 UserCtx。
        let (name, region, level, lands, guild, x, y) = char_brief(&dir, &s.account);
        out.push(format!(
            "{{\"account\":\"{}\",\"uid\":{},\"name\":\"{}\",\"region\":{},\
             \"x\":{},\"y\":{},\
             \"level\":{},\"lands\":{},\"guild_id\":{},\"tier\":{},\"member\":{},\
             \"active\":{},\"merit\":{},\"director\":{},\"next_tick\":{}}}",
            s.account,
            s.uid,
            logic::escape_json(&name),
            region,
            x,
            y,
            level,
            lands,
            guild,
            s.tier,
            s.member,
            if s.active { 1 } else { 0 },
            s.merit,
            if s.director { 1 } else { 0 },
            s.next_tick
        ));
    }
    format!("[{}]", out.join(","))
}

pub(crate) fn char_brief(dir: &str, account: &str) -> (String, i32, i32, usize, i32, i32, i32) {
    for line in store::read_chars(&format!("{dir}/characters.txt")).lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 8 && f[0] == account {
            let lands = f[8].split(';').filter(|p| !p.trim().is_empty()).count();
            return (
                f[2].to_string(),
                f[3].parse().unwrap_or(0),
                f[7].parse().unwrap_or(1),
                lands,
                crate::game::guild::guild_id_of(dir, account),
                f[4].parse().unwrap_or(0),
                f[5].parse().unwrap_or(0),
            );
        }
    }
    (String::new(), 0, 1, 0, 0, 0, 0)
}

/// 后台单条调整：member / tier / active；也可让某条立刻行动。
pub fn update_state_fields(instance: u32, body: &str) -> bool {
    let Some(h) = handle_of(instance) else {
        return false;
    };
    let account = json_str(body, "account").unwrap_or_default();
    if account.is_empty() {
        return false;
    }
    let mut states = h.states.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = states.iter_mut().find(|s| s.account == account) else {
        return false;
    };
    if let Some(v) = json_i64(body, "member") {
        s.member = v.clamp(0, 2) as u8;
    }
    if let Some(v) = json_i64(body, "tier") {
        s.tier = v.clamp(1, 3) as u8;
    }
    if let Some(v) = json_i64(body, "active") {
        s.active = v != 0;
    }
    if json_i64(body, "trigger").unwrap_or(0) != 0 {
        s.next_tick = 0;
    }
    save_states(&h.cfg.data_dir, &states);
    true
}

pub(crate) fn json_i64(body: &str, key: &str) -> Option<i64> {
    let pat = format!("\"{key}\"");
    let i = body.find(&pat)? + pat.len();
    let rest = &body[i..];
    let colon = rest.find(':')? + 1;
    let tail = rest[colon..].trim_start();
    let end = tail
        .find(|c: char| !(c.is_ascii_digit() || c == '-'))
        .unwrap_or(tail.len());
    tail[..end].parse().ok()
}

pub(crate) fn json_str(body: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let i = body.find(&pat)? + pat.len();
    let rest = &body[i..];
    let colon = rest.find(':')? + 1;
    let tail = rest[colon..].trim_start();
    let stripped = tail.strip_prefix('"')?;
    let end = stripped.find('"')?;
    Some(stripped[..end].to_string())
}

/// 让某条 AI 立刻行动（后台「立即行动」）。
///
/// 历史名字是 `kick`，但它不删任何东西：只是把 `next_tick` 归零，
/// 让 `run()` 下一轮马上把它排上。改名是为了不让后台误以为这是「踢人」。
pub(crate) fn nudge_now(instance: u32, account: &str) -> bool {
    let Some(h) = handle_of(instance) else {
        return false;
    };
    let mut states = h.states.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = states.iter_mut().find(|s| s.account == account) else {
        return false;
    };
    s.next_tick = 0;
    save_states(&h.cfg.data_dir, &states);
    true
}

// ---------------------------------------------------------------------------
// 测试
// ---------------------------------------------------------------------------

