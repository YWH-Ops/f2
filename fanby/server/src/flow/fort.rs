// 玩家前线要塞（WORLD_BUILD_FORT = 53）。
//
// 原版通过 CreateBuildInfo 的「要塞」入口发送 `[wid, buildCfgId, name]`，
// buildCfgId = LandBuildUtil.buildCfgIdList.fortType(2)。建造时长按原版
// DB_world_build 表 city_type=4（stronghold / 要塞）那一条：
//   time_cost = 16200s（4h30m）
//   occupy_junxian_time_cost = 10800s（3h，地块属于郡县时用这个）
// 后续升级每级 1800s，上限 5 级。所有进度都落盘，重启可恢复。
use std::fs;
use std::io::Write;

pub const FORT_MAX_LEVEL: i32 = 5;
pub const FORT_BUILD_SECONDS: u64 = 16200;
// 郡县地块按原版 occupy_junxian_time_cost 走 10800s；服务端暂无郡县归属表，
// 判定接上之前先保留该原版常量，避免再次用自定数值。
#[allow(dead_code)]
pub const FORT_BUILD_SECONDS_JUNXIAN: u64 = 10800;
// 要塞内部建筑（DB_build build_id=11）按等级的原版 time_cost（DB_build_cost）：
// 1101=3600 / 1102=3600 / 1103=10800 / 1104=54000 / 1105=64800。
// 建要塞时 init_build="11,1" 直接给到 Lv1，所以升级用目标等级那一条。
#[allow(dead_code)] // 要塞升级：客户端 cmd 未接
pub const FORT_UPGRADE_SECONDS: u64 = 3600;
#[allow(dead_code)] // 要塞升级：客户端 cmd 未接
pub fn upgrade_seconds(to_level: i32) -> u64 {
    match to_level {
        2 => 3600,   // 1102
        3 => 10800,  // 1103
        4 => 54000,  // 1104
        5 => 64800,  // 1105
        _ => 3600,
    }
}

#[derive(Clone, Debug)]
pub struct Fort {
    pub wid: i32,
    pub guild_id: i32,
    pub owner_uid: u32,
    pub owner_name: String,
    pub level: i32,
    pub state: u8, // 0=building 1=done
    pub start: u64,
    pub end: u64,
    pub name: String,
}

fn path(dir: &str) -> String {
    format!("{dir}/player_forts.txt")
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

// 只在要塞列表/日志 JSON 里用到；那些入口目前还没接客户端 cmd，
// 所以单独放行 dead_code（否则 esc 会被连带判成死代码）。
#[allow(dead_code)]
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

pub fn load(dir: &str) -> Vec<Fort> {
    let Ok(text) = fs::read_to_string(path(dir)) else {
        return Vec::new();
    };
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 9 {
                return None;
            }
            Some(Fort {
                wid: f[0].parse().ok()?,
                guild_id: f[1].parse().ok()?,
                owner_uid: f[2].parse().unwrap_or(0),
                owner_name: f[3].to_string(),
                level: f[4].parse().unwrap_or(1),
                state: f[5].parse().unwrap_or(0),
                start: f[6].parse().unwrap_or(0),
                end: f[7].parse().unwrap_or(0),
                name: f[8].to_string(),
            })
        })
        .collect()
}

pub fn save(dir: &str, forts: &[Fort]) {
    let mut out = String::from("# wid\tgid\towner_uid\towner_name\tlevel\tstate\tstart\tend\tname\n");
    for f in forts {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            f.wid,
            f.guild_id,
            f.owner_uid,
            clean(&f.owner_name),
            f.level,
            f.state,
            f.start,
            f.end,
            clean(&f.name)
        ));
    }
    let _ = fs::write(path(dir), out);
}

pub fn find(dir: &str, wid: i32) -> Option<Fort> {
    load(dir).into_iter().find(|f| f.wid == wid)
}

/// 建造是否已到点完工。state 0=building / 1=done；end 已过也算完工。
/// 历史数据里有一批 end==start（建造时长 0）的坏记录，只认 state 的话
/// 它们要么永久卡在工地，要么永远拿不到倒计时。
pub fn is_done(f: &Fort, now: u64) -> bool {
    f.state != 0 || (f.end > 0 && now >= f.end)
}

pub fn of_guild(dir: &str, gid: i32) -> Vec<Fort> {
    load(dir)
        .into_iter()
        .filter(|f| f.guild_id == gid)
        .collect()
}

/// 已完工要塞的等级；建造中的不算合格。
pub fn level_of(dir: &str, wid: i32) -> Option<i32> {
    find(dir, wid).and_then(|f| if f.state == 1 { Some(f.level) } else { None })
}

pub fn is_building(dir: &str, wid: i32) -> bool {
    find(dir, wid).map(|f| f.state == 0).unwrap_or(false)
}

/// 要塞名牌：编号 + 城名（周边有城）或 编号 + 州郡名（周边无城）。
///
/// 例：黑风08 在巴劳城下建塞 → 「黑风08巴劳」；在无城区域 → 「黑风08安提普斯」。
/// 未进编组（没有编号）时沿用旧的「Lv.N 要塞」。
pub fn display_name(dir: &str, uid: u32, wid: i32, region: i32, level: i32) -> String {
    let code = crate::game::guild_number::code_of(dir, uid);
    if code.is_empty() {
        return format!("Lv.{level} 要塞");
    }
    match crate::game::place::place_of(wid, region) {
        Some(place) => format!("{code}{place}"),
        None => code,
    }
}

/// characters.txt 第 4 列是角色所在州，用于无城区域回落到州郡名。
fn region_of_uid(dir: &str, uid: u32) -> i32 {
    for line in fs::read_to_string(format!("{dir}/characters.txt"))
        .unwrap_or_default()
        .lines()
    {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 4 && f[1].trim().parse::<u32>().ok() == Some(uid) {
            return f[3].trim().parse().unwrap_or(0);
        }
    }
    0
}

/// 编组重排后把本公会已建要塞的编号同步过来（名字里的编号是快照）。
pub fn resync_names(dir: &str, gid: i32) -> usize {
    let mut forts = load(dir);
    let mut n = 0;
    for f in forts.iter_mut().filter(|f| f.guild_id == gid) {
        let name = display_name(dir, f.owner_uid, f.wid, region_of_uid(dir, f.owner_uid), f.level);
        if f.name != name {
            f.name = name;
            n += 1;
        }
    }
    if n > 0 {
        save(dir, &forts);
    }
    n
}

pub fn build(
    dir: &str,
    uid: u32,
    name: &str,
    gid: i32,
    wid: i32,
    owns_land: bool,
    region: i32,
    now: u64,
) -> Result<Fort, &'static str> {
    if gid <= 0 {
        return Err("no_guild");
    }
    if !owns_land || crate::game::world::is_city(wid) || crate::game::world::is_city_area(wid) {
        return Err("bad_land");
    }
    let mut forts = load(dir);
    if forts.iter().any(|f| f.wid == wid) {
        return Err("exists");
    }
    if forts.iter().filter(|f| f.guild_id == gid && f.owner_uid == uid).count() >= 5 {
        return Err("limit");
    }
    let f = Fort {
        wid,
        guild_id: gid,
        owner_uid: uid,
        owner_name: clean(name),
        level: 1,
        state: 0,
        start: now,
        end: now + FORT_BUILD_SECONDS,
        name: display_name(dir, uid, wid, region, 1),
    };
    forts.push(f.clone());
    save(dir, &forts);
    crate::flow::guild_operation::event(dir, 0, uid, "fort_build", &format!("wid={wid} gid={gid} level=1 name={} end={}", f.name, f.end), now);
    Ok(f)
}

#[allow(dead_code)] // 要塞升级：客户端 cmd 未接
pub fn upgrade(dir: &str, uid: u32, wid: i32, now: u64) -> Result<Fort, &'static str> {
    let mut forts = load(dir);
    let Some(f) = forts.iter_mut().find(|f| f.wid == wid) else {
        return Err("missing");
    };
    if f.owner_uid != uid {
        return Err("not_owner");
    }
    if f.state != 1 {
        return Err("busy");
    }
    if f.level >= FORT_MAX_LEVEL {
        return Err("max_level");
    }
    f.state = 0;
    f.start = now;
    f.end = now + upgrade_seconds(f.level + 1);
    f.level += 1;
    // 名字（编号+地名）不随等级变化，升级不再改写成「Lv.N 要塞」。
    let out = f.clone();
    save(dir, &forts);
    crate::flow::guild_operation::event(dir, 0, uid, "fort_upgrade", &format!("wid={wid} -> Lv.{} end={}", out.level, out.end), now);
    Ok(out)
}

pub fn finish_for(dir: &str, uid: u32, now: u64) -> usize {
    let mut forts = load(dir);
    let mut n = 0;
    for f in forts.iter_mut().filter(|f| f.owner_uid == uid && f.state == 0 && f.end <= now) {
        // 完工只翻状态：end 就是真实建成时刻，必须原样保留（start 同理），
        // 否则「完成时间」信息永久丢失，事后查不出这座塞是什么时候建成的。
        // 历史坏记录 end==0 时才用 start+建造时长兜底，仍缺就记结算时刻。
        if f.end == 0 {
            f.end = f.start.saturating_add(FORT_BUILD_SECONDS).max(now);
        }
        f.state = 1;
        // 名字在建造时已按「编号+地名」定好，完工只改状态。
        n += 1;
    }
    if n > 0 {
        save(dir, &forts);
    }
    n
}

pub fn cancel(dir: &str, uid: u32, wid: i32) -> bool {
    let mut forts = load(dir);
    let before = forts.len();
    forts.retain(|f| !(f.owner_uid == uid && f.wid == wid && f.state == 0));
    save(dir, &forts);
    before != forts.len()
}

pub fn remove(dir: &str, wid: i32) -> bool {
    let mut forts = load(dir);
    let before = forts.len();
    forts.retain(|f| f.wid != wid);
    save(dir, &forts);
    before != forts.len()
}

#[allow(dead_code)] // 要塞列表回包：现走 reply::fort_rows_json
pub fn json_of_guild(dir: &str, gid: i32) -> String {
    let rows = of_guild(dir, gid)
        .into_iter()
        .map(|f| {
            format!(
                "{{\"wid\":{},\"union_id\":{},\"user_id\":{},\"name\":\"{}\",\"level\":{},\"state\":{},\"start\":{},\"end\":{}}}",
                f.wid, f.guild_id, f.owner_uid, esc(&f.name), f.level, f.state, f.start, f.end
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("[{rows}]")
}

#[allow(dead_code)] // 要塞操作日志：日志文件未启用
pub fn append_log(dir: &str, line: &str) {
    let _ = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(format!("{dir}/fort_events.jsonl"))
        .and_then(|mut f| writeln!(f, "{line}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_upgrade_finish_and_cancel() {
        let d = crate::testutil::tmp("sd_fort");
        let _ = fs::create_dir_all(&d);
        let ds = d.to_str().unwrap();
        let f = build(ds, 101, "甲", 7, 120880, true, 10, 100).unwrap();
        assert_eq!(f.state, 0);
        // 没有编组编号时沿用旧名牌。
        assert_eq!(f.name, "Lv.1 要塞");
        assert_eq!(level_of(ds, 120880), None);
        assert_eq!(finish_for(ds, 101, 100 + FORT_BUILD_SECONDS), 1);
        assert_eq!(level_of(ds, 120880), Some(1));
        // 完工只翻状态：真实「完成时间」= 开建 + 建造时长，必须原样保留，
        // 不能被结算时刻覆盖，否则事后查不出建成时间。
        let done = find(ds, 120880).unwrap();
        assert_eq!(done.start, 100);
        assert_eq!(done.end, 100 + FORT_BUILD_SECONDS);
        let f = upgrade(ds, 101, 120880, 5000).unwrap();
        assert_eq!(f.level, 2);
        assert_eq!(f.state, 0);
        assert_eq!(f.name, "Lv.1 要塞"); // 名字不因升级改写
        assert!(upgrade(ds, 101, 120880, 5001).is_err());
        assert!(cancel(ds, 101, 120880));
        assert!(find(ds, 120880).is_none());
        assert!(build(ds, 101, "甲", 7, 120881, false, 10, 6000).is_err());
        assert!(build(ds, 101, "甲", 7, 120882, true, 10, 6000).is_ok());
        let _ = fs::remove_dir_all(&d);
    }
}
