// 地面事件（原版「经验箱 / 卡包 / 流寇 / 黑市经验箱」）。
//
// 客户端数据链路（0.2.30 逆向）：
//   * DbTableDesList.user_world_event.name = "Tb_user_field_event"，
//     key_index = "userid"（注意键名错位：客户端没有 Tb_user_world_event）；
//   * FieldEventData.getWorldEvent 读 row.event = "type,wid,param,endTime;..."，
//     每项 index0=type、index1=wid、index3=endTime；
//   * getWorldEventByWid_blackMarket 读 row.black_market_event =
//     "wid,type,endTime;..."；
//   * 事件过期时间 = endTime + ConfigData.FIELD_EVENT_EXPIRATION_INTERVAL
//     (172800 = 48h)，刷新节奏 FIELD_EVENT_REFRESH_TIME = 50s。
//
// 事件只能出现在「主城周围已占领的领地」上（lang 文案：经验箱/卡包/流寇
// 刷在主城附近已占领领地，扫荡无需战斗）。领地归属变化或在其上建造时事件
// 消失——本模块在 refresh 时按当前 lands 过滤，logic 侧在占地/建造后调用
// `drop_at` 主动清理。
//
// 真人玩家与 AI 走同一套：都调用 refresh / take，奖励都来自
// data/field_event_exp.txt（原版 DB_field_event_exp）。

use std::fs;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use crate::logic::unix_now;
use crate::game::land;

/// 卡包（免费招募一张英雄卡）。
pub const TYPE_CARD: i32 = 2;
/// 经验箱（部队获得经验，无需战斗）。
pub const TYPE_EXP: i32 = 3;
/// 流寇（战斗事件）。
pub const TYPE_THIEF: i32 = 4;
/// 黑市经验箱（走 black_market_event 字段）。
pub const TYPE_BLACK_MARKET: i32 = 5;

/// ConfigData.FIELD_EVENT_REFRESH_TIME。
const REFRESH_SECS: u64 = 50;
/// ConfigData.FIELD_EVENT_EXPIRATION_INTERVAL = 172800（48h）。
const EXPIRE_SECS: u64 = 172800;
/// 每个账号同时存在的最大事件数（原版未导出明确上限，取 8 与领地数匹配）。
const MAX_EVENTS: usize = 8;
/// 事件刷新半径（主城周围格数）。
const RADIUS: i32 = 5;

static LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FieldEvent {
    pub wid: i32,
    pub kind: i32,
    /// 经验箱档位（DB_field_event_exp 的 key，1..5 / 11..14）；其余类型 0。
    pub param: i32,
    /// 过期时间（unix 秒）。
    pub end: u64,
}

fn file_path(dir: &str) -> String {
    format!("{dir}/field_events.txt")
}

fn clock_path(dir: &str) -> String {
    format!("{dir}/field_event_clock.txt")
}

/// 读某账号的全部事件（含已过期，调用方自行过滤）。
pub fn load(dir: &str, account: &str) -> Vec<FieldEvent> {
    let _g = lock();
    let text = fs::read_to_string(file_path(dir)).unwrap_or_default();
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 5 || f[0] != account {
            continue;
        }
        let wid = match f[1].parse::<i32>() {
            Ok(v) => v,
            Err(_) => continue,
        };
        let kind = f[2].parse::<i32>().unwrap_or(0);
        let param = f[3].parse::<i32>().unwrap_or(0);
        let end = f[4].parse::<u64>().unwrap_or(0);
        out.push(FieldEvent { wid, kind, param, end });
    }
    out
}

/// 全量写回（只替换本账号的行，其它账号原样保留）。
pub fn save(dir: &str, account: &str, events: &[FieldEvent]) {
    let _g = lock();
    let path = file_path(dir);
    let text = fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            lines.push(line.to_string());
            continue;
        }
        if t.split('\t').next() == Some(account) {
            continue;
        }
        lines.push(line.to_string());
    }
    for e in events {
        lines.push(format!(
            "{}\t{}\t{}\t{}\t{}",
            account, e.wid, e.kind, e.param, e.end
        ));
    }
    let mut body = lines.join("\n");
    body.push('\n');
    write_atomic(&path, &body);
}

fn write_atomic(path: &str, body: &str) {
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    let tmp = format!("{path}.tmp");
    if fs::write(&tmp, body).is_ok() {
        let _ = fs::rename(&tmp, path);
    }
}

fn read_clock(dir: &str, account: &str) -> u64 {
    let _g = lock();
    let text = fs::read_to_string(clock_path(dir)).unwrap_or_default();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 2 && f[0] == account {
            return f[1].parse().unwrap_or(0);
        }
    }
    0
}

fn write_clock(dir: &str, account: &str, v: u64) {
    let _g = lock();
    let path = clock_path(dir);
    let text = fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<String> = Vec::new();
    let mut replaced = false;
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 2 && f[0] == account {
            lines.push(format!("{account}\t{v}"));
            replaced = true;
        } else {
            lines.push(line.to_string());
        }
    }
    if !replaced {
        lines.push(format!("{account}\t{v}"));
    }
    let mut body = lines.join("\n");
    body.push('\n');
    write_atomic(&path, &body);
}

/// 已过期事件清理（end + EXPIRE_SECS <= now）。
pub fn prune(dir: &str, account: &str, now: u64) -> Vec<FieldEvent> {
    let mut ev = load(dir, account);
    let before = ev.len();
    ev.retain(|e| e.end + EXPIRE_SECS > now);
    if ev.len() != before {
        save(dir, account, &ev);
    }
    ev
}

/// 该地块上的事件（未过期）。
pub fn at(dir: &str, account: &str, wid: i32, now: u64) -> Option<FieldEvent> {
    load(dir, account)
        .into_iter()
        .find(|e| e.wid == wid && e.end + EXPIRE_SECS > now)
}

/// 选一个可扫荡的事件（未过期）。真人按目标地块精确取，AI 用本函数：
/// 优先经验箱（练级主路径），其次卡包、流寇、黑市。同优先级取最早刷出的。
pub fn pick(dir: &str, account: &str, now: u64) -> Option<FieldEvent> {
    let mut ev = load(dir, account);
    ev.retain(|e| e.end + EXPIRE_SECS > now);
    ev.sort_by_key(|e| rank(e.kind));
    ev.into_iter().next()
}

fn rank(kind: i32) -> i32 {
    match kind {
        TYPE_EXP => 0,
        TYPE_CARD => 1,
        TYPE_THIEF => 2,
        TYPE_BLACK_MARKET => 3,
        _ => 4,
    }
}

/// 领地归属变化 / 建造时调用：删掉该地块上的事件。
pub fn drop_at(dir: &str, account: &str, wid: i32) {
    let mut ev = load(dir, account);
    let before = ev.len();
    ev.retain(|e| e.wid != wid);
    if ev.len() != before {
        save(dir, account, &ev);
    }
}

/// 按地块等级选经验箱档位（1..5）。
fn tier_for_level(level: i32) -> i32 {
    match level {
        1..=2 => 1,
        3..=4 => 2,
        5..=6 => 3,
        7..=8 => 4,
        _ => 5,
    }
}

/// 刷新节奏：每 REFRESH_SECS 秒最多新增一个事件。返回是否有变化。
///
/// `lands` = 当前已占领地块；事件只刷在主城 RADIUS 格内、且没有事件的地上。
pub fn refresh(
    dir: &str,
    account: &str,
    lands: &[(i32, u32, u32)],
    cx: i32,
    cy: i32,
    now: u64,
) -> bool {
    let mut ev = prune(dir, account, now);
    let last = read_clock(dir, account);
    if now < last + REFRESH_SECS {
        return false;
    }
    if ev.len() >= MAX_EVENTS {
        write_clock(dir, account, now);
        return false;
    }
    // 候选：主城周围、无事件、非主城本体。
    let mut cand: Vec<i32> = Vec::new();
    for (w, _, _) in lands {
        let (x, y) = (w / 10000, w % 10000);
        if (x - cx).abs() > RADIUS || (y - cy).abs() > RADIUS {
            continue;
        }
        if *w == cx * 10000 + cy {
            continue;
        }
        if ev.iter().any(|e| e.wid == *w) {
            continue;
        }
        cand.push(*w);
    }
    if cand.is_empty() {
        write_clock(dir, account, now);
        return false;
    }
    // 确定性选取（同一秒内多次调用结果一致，避免重复刷）。
    let idx = (now as usize) % cand.len();
    let wid = cand[idx];
    let level = land::land_def(wid).level;
    // 类型分布：经验箱为主，卡包/流寇/黑市点缀。
    let r = ((now / REFRESH_SECS) % 100) as i32;
    let (kind, param) = if r < 55 {
        (TYPE_EXP, tier_for_level(level))
    } else if r < 80 {
        (TYPE_CARD, 0)
    } else if r < 92 {
        (TYPE_THIEF, 0)
    } else {
        (TYPE_BLACK_MARKET, tier_for_level(level))
    };
    ev.push(FieldEvent {
        wid,
        kind,
        param,
        end: now + EXPIRE_SECS,
    });
    save(dir, account, &ev);
    write_clock(dir, account, now);
    true
}

/// 推给客户端的 Tb_user_field_event 行（90005）。
/// `event` 项格式 "type,wid,param,endTime"；黑市项格式 "wid,type,endTime"。
pub fn row_json(user_id: u32, events: &[FieldEvent]) -> String {
    let mut normal = String::new();
    let mut black = String::new();
    for e in events {
        if e.end + EXPIRE_SECS <= unix_now() {
            continue;
        }
        if e.kind == TYPE_BLACK_MARKET {
            black.push_str(&format!("{},{},{};", e.wid, e.kind, e.end));
        } else {
            normal.push_str(&format!("{},{},{},{};", e.kind, e.wid, e.param, e.end));
        }
    }
    format!(
        "[2,\"Tb_user_field_event\",{{\"userid\":{user_id},\"event\":\"{normal}\",\"black_market_event\":\"{black}\"}}]"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> String {
        let p = std::env::temp_dir().join(format!(
            "stardust-event-test-{tag}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let s = p.to_string_lossy().to_string();
        let _ = fs::remove_dir_all(&s);
        let _ = fs::create_dir_all(&s);
        s
    }

    #[test]
    fn pick_prefers_exp_box() {
        let dir = tmpdir("pick");
        let now = unix_now();
        save(
            &dir,
            "p",
            &[
                FieldEvent { wid: 11, kind: TYPE_CARD, param: 0, end: now + 1000 },
                FieldEvent { wid: 12, kind: TYPE_EXP, param: 3, end: now + 1000 },
                FieldEvent { wid: 13, kind: TYPE_BLACK_MARKET, param: 2, end: now + 1000 },
            ],
        );
        let got = pick(&dir, "p", now).unwrap();
        assert_eq!(got.wid, 12);
        assert_eq!(got.kind, TYPE_EXP);
    }

    #[test]
    fn row_json_matches_client_format() {
        let now = unix_now();
        let evs = vec![
            FieldEvent { wid: 12, kind: TYPE_EXP, param: 3, end: now + 1000 },
            FieldEvent { wid: 13, kind: TYPE_BLACK_MARKET, param: 2, end: now + 1000 },
        ];
        let row = row_json(200_001, &evs);
        assert!(row.starts_with("[2,\"Tb_user_field_event\","));
        assert!(row.contains("\"userid\":200001"));
        // 普通项 "type,wid,param,endTime"；黑市项 "wid,type,endTime"。
        assert!(row.contains(&format!("3,12,3,{};", now + 1000)));
        assert!(row.contains(&format!("13,5,{};", now + 1000)));
    }
}
