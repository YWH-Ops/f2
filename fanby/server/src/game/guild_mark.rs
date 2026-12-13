//! 公会/同盟标记（Tb_world_mark）。
//!
//! 原版语义（客户端 `GuildUtil` / `TerrainGuildMark` / `GuildMarkInfo`）：
//! - 官员（会长 1 / 副会长 2 / 官员 3）在任意地块插旗，填「名称 + 描述」；
//! - `UNION_MARK_MAX = 2` 个并发标记，名称 10 字 / 描述 60 字；
//! - 全公会成员在 2008 地图上看到旗子（客户端自己画，服务端只需给数据）；
//! - 只有发布者本人能改/删；
//! - 新增/修改/删除分别走通知 2121 / 2123 / 2122，登录时由
//!   userGameInfo[3]（guildMarks）整表下发。
//!
//! 存档：`data/guild_marks.txt`，一行一个标记。
//! `mark_id \t guild_id \t wid \t user_id \t name \t official_id \t create_time \t title \t content`

use std::fs;

pub const MARK_MAX: usize = 2;
pub const TITLE_MAX_CHARS: usize = 10;
pub const CONTENT_MAX_CHARS: usize = 120;
/// 两次插旗的最小间隔。原版把这个值放在 `Tb_user_union_attr.next_union_mark_time`
/// 里下发给客户端（`GuildUtil.getGuildMarkTimeLeft` 用 `next - serverTime` 算
/// 「还需%d秒才能再次标记」），但客户端和 configdata 都没暴露秒数，这里取 60s。
pub const MARK_COOLDOWN: u64 = 60;

#[derive(Clone, Debug)]
pub struct Mark {
    pub id: i32,
    pub gid: i32,
    pub wid: i32,
    pub uid: u32,
    pub name: String,
    pub official: u32,
    pub created: u64,
    pub title: String,
    pub content: String,
}

fn path(dir: &str) -> String {
    format!("{dir}/guild_marks.txt")
}

/// 制表符/换行会把行协议撑破，写盘前统一压成空格。
fn flat(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ").trim().to_string()
}

pub fn load(dir: &str) -> Vec<Mark> {
    let Ok(text) = fs::read_to_string(path(dir)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim_end();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 9 {
            continue;
        }
        out.push(Mark {
            id: f[0].parse().unwrap_or(0),
            gid: f[1].parse().unwrap_or(0),
            wid: f[2].parse().unwrap_or(0),
            uid: f[3].parse().unwrap_or(0),
            name: f[4].to_string(),
            official: f[5].parse().unwrap_or(0),
            created: f[6].parse().unwrap_or(0),
            title: f[7].to_string(),
            content: f[8].to_string(),
        });
    }
    out
}

pub fn save(dir: &str, marks: &[Mark]) {
    let mut out = String::from(
        "# mark_id\tguild_id\twid\tuser_id\tname\tofficial_id\tcreate_time\ttitle\tcontent\n",
    );
    for m in marks {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            m.id, m.gid, m.wid, m.uid, m.name, m.official, m.created, m.title, m.content
        ));
    }
    let _ = fs::write(path(dir), out);
}

pub fn of_guild(dir: &str, gid: i32) -> Vec<Mark> {
    let mut out: Vec<Mark> = load(dir).into_iter().filter(|m| m.gid == gid).collect();
    out.sort_by_key(|m| m.id);
    out
}

#[allow(dead_code)] // 按坐标查标记：客户端未发
pub fn find(dir: &str, gid: i32, wid: i32) -> Option<Mark> {
    of_guild(dir, gid).into_iter().find(|m| m.wid == wid)
}

#[allow(dead_code)] // 按 id 查标记：现用 of_guild + 遍历
pub fn find_id(dir: &str, gid: i32, id: i32) -> Option<Mark> {
    of_guild(dir, gid).into_iter().find(|m| m.id == id)
}

/// 客户端 `Tb_world_mark` 行。字段名按 `GuildMarkInfo.refreshContent` /
/// `GuildUtil.handleAddMark` 的读取项给：id / wid / title / content / name /
/// user_id / official_id。
pub fn row_json(m: &Mark) -> String {
    format!(
        "{{\"id\":{},\"mark_id\":{},\"union_id\":{},\"wid\":{},\"user_id\":{},\"name\":\"{}\",\"official_id\":{},\"title\":\"{}\",\"content\":\"{}\",\"create_time\":{}}}",
        m.id,
        m.id,
        m.gid,
        m.wid,
        m.uid,
        crate::logic::escape_json(&m.name),
        m.official,
        crate::logic::escape_json(&m.title),
        crate::logic::escape_json(&m.content),
        m.created
    )
}

/// 标记行 + 可选结构化任务。任务存在时多一个 `operation` 对象，旧客户端
/// 读不到就忽略；增强客户端用它渲染完整表单/详情。
pub fn row_json_with_op(dir: &str, m: &Mark) -> String {
    match crate::flow::guild_operation::by_mark(dir, m.id) {
        Some(o) => {
            // 原版标记列表只读 content，不认 operation 对象；把进度写进
            // content 的第一段，旧客户端也能直接看到「待攻/要塞/队伍」。
            let (fm, fr) = crate::flow::guild_operation::fort_progress(dir, &o);
            let (mt, st) = crate::flow::guild_operation::team_counts(dir, o.id);
            let p = crate::flow::guild_operation::resolve_participants(dir, &o).len() as u32;
            let mut view = m.clone();
            // 标题改成一眼能认出的任务名（原版标题限 10 字，够放）。
            view.title = format!(
                "作战#{} {}",
                o.id,
                crate::flow::guild_operation::state_zh(o.state)
            );
            view.content = format!(
                "[{}] 要塞成员{}/{} 队{}/{} | {}",
                crate::flow::guild_operation::state_zh(o.state),
                fm.min(fr),
                p,
                mt + st,
                o.main_total + o.siege_total,
                o.summary()
            );
            let base = row_json(&view);
            let obj = crate::flow::guild_operation::json(dir, &o, true);
            format!("{},\"operation\":{}}}", &base[..base.len() - 1], obj)
        }
        None => row_json(m),
    }
}

/// 登录包 userGameInfo[3] 的 guildMarks 数组（该公会全部标记）。
pub fn rows_json(dir: &str, gid: i32) -> String {
    if gid <= 0 {
        return "[]".to_string();
    }
    let rows: Vec<String> = of_guild(dir, gid)
        .iter()
        .map(|m| row_json_with_op(dir, m))
        .collect();
    format!("[{}]", rows.join(","))
}

fn next_id(marks: &[Mark]) -> i32 {
    marks.iter().map(|m| m.id).max().unwrap_or(0) + 1
}

// ---------------------------------------------------------------------------
// Tb_user_union_attr：客户端只认这一张表里的两个字段
//   next_union_mark_time —— 冷却结束的绝对秒（与 serverTime 同基准）
//   new_union_mark       —— 1 表示有别人新插的旗，标记页显示红点
// GuildUtil.getGuildMarkTimeLeft / getGuildMarkNewState 都只取表里第一行，
// 所以每个客户端只能收到「自己那一行」，绝对不能推全公会的行。
// 存档：`data/union_mark_attr.txt`，`user_id \t next_time \t new_flag`
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default)]
pub struct Attr {
    pub uid: u32,
    pub next: u64,
    pub new: u32,
}

fn attr_path(dir: &str) -> String {
    format!("{dir}/union_mark_attr.txt")
}

fn attr_load(dir: &str) -> Vec<Attr> {
    let Ok(text) = fs::read_to_string(attr_path(dir)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim_end();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 3 {
            continue;
        }
        out.push(Attr {
            uid: f[0].parse().unwrap_or(0),
            next: f[1].parse().unwrap_or(0),
            new: f[2].parse().unwrap_or(0),
        });
    }
    out
}

fn attr_save(dir: &str, rows: &[Attr]) {
    let mut out = String::from("# user_id\tnext_union_mark_time\tnew_union_mark\n");
    for a in rows {
        out.push_str(&format!("{}\t{}\t{}\n", a.uid, a.next, a.new));
    }
    let _ = fs::write(attr_path(dir), out);
}

pub fn attr_of(dir: &str, uid: u32) -> Attr {
    attr_load(dir)
        .into_iter()
        .find(|a| a.uid == uid)
        .unwrap_or(Attr { uid, next: 0, new: 0 })
}

/// 剩余冷却秒数（0 = 可以插旗）。
pub fn cooldown_left(dir: &str, uid: u32, now: u64) -> u64 {
    attr_of(dir, uid).next.saturating_sub(now)
}

fn attr_upsert(dir: &str, uid: u32, f: impl FnOnce(&mut Attr)) {
    let mut rows = attr_load(dir);
    let idx = match rows.iter().position(|a| a.uid == uid) {
        Some(i) => i,
        None => {
            rows.push(Attr { uid, next: 0, new: 0 });
            rows.len() - 1
        }
    };
    f(&mut rows[idx]);
    attr_save(dir, &rows);
}

/// 插旗成功后：记冷却、清掉自己的新标记红点。
pub fn mark_used(dir: &str, uid: u32, now: u64) {
    attr_upsert(dir, uid, |a| {
        a.next = now + MARK_COOLDOWN;
        a.new = 0;
    });
}

pub fn set_new(dir: &str, uid: u32, flag: u32) {
    attr_upsert(dir, uid, |a| a.new = flag);
}

fn attr_row_object(attr: &Attr, now: u64, official: u32) -> String {
    // 冷却已过期就下发 now，客户端 `next - serverTime` 会夹到 0。
    let next = if attr.next > now { attr.next } else { now };
    // official_id 是客户端的公会权限来源：UserData.isUnionLeader/isUnionManager
    // 只读这一行（不是公会成员列表里的 position）。缺了它，地图菜单根本
    // 不出「公会标记」这一项。取值 1=会长 2=副会长 3/4=官员 5=指挥官。
    format!(
        "{{\"user_id\":{},\"official_id\":{},\"next_union_mark_time\":{},\"new_union_mark\":{}}}",
        attr.uid, official, next, attr.new
    )
}

/// 登录包 `userGameInfo[0]` 里的表行：["Tb_user_union_attr",[{...}]] 的对象部分。
pub fn attr_object(dir: &str, uid: u32, now: u64, official: u32) -> String {
    attr_row_object(&attr_of(dir, uid), now, official)
}

/// 90005 单表推送行：`[2,"Tb_user_union_attr",{...}]`（只给本人）。
pub fn attr_push_row(dir: &str, uid: u32, now: u64, official: u32) -> String {
    format!(
        "[2,\"Tb_user_union_attr\",{}]",
        attr_row_object(&attr_of(dir, uid), now, official)
    )
}

fn validate(title: &str, content: &str, owner_ok: bool) -> Result<(), &'static str> {
    if !owner_ok {
        return Err("no_permission");
    }
    if title.trim().is_empty() || content.trim().is_empty() {
        return Err("empty");
    }
    if title.chars().count() > TITLE_MAX_CHARS {
        return Err("title_too_long");
    }
    if content.as_bytes().len() > CONTENT_MAX_CHARS {
        return Err("content_too_long");
    }
    Ok(())
}

pub fn add(
    dir: &str,
    gid: i32,
    uid: u32,
    name: &str,
    official: u32,
    wid: i32,
    title: &str,
    content: &str,
    now: u64,
) -> Result<Mark, &'static str> {
    let mut marks = load(dir);
    // 客户端 `GuildUtil.getOpTypeForGuildMark` 的上限是
    // isUnionCommander(5) || isUnionManager(1/2)，官员 3/4 根本看不到入口，
    // 服务端按同一集合放行，避免出现「客户端能发但服务端拒」或反过来的错位。
    let owner_ok = gid > 0 && crate::perm::roles::may_place_mark(official);
    validate(title, content, owner_ok)?;
    if wid <= 0 {
        return Err("bad_wid");
    }
    // 原版 UI 在弹窗前先查上限、再查冷却；服务端同样顺序（上限 → 冷却）。
    if marks.iter().filter(|m| m.gid == gid).count() >= MARK_MAX {
        return Err("limit");
    }
    if cooldown_left(dir, uid, now) > 0 {
        return Err("cooldown");
    }
    if marks.iter().any(|m| m.gid == gid && m.wid == wid) {
        return Err("exists");
    }
    let m = Mark {
        id: next_id(&marks),
        gid,
        wid,
        uid,
        name: flat(name),
        official,
        created: now,
        title: flat(title),
        content: flat(content),
    };
    marks.push(m.clone());
    save(dir, &marks);
    mark_used(dir, uid, now);
    Ok(m)
}

pub fn edit(
    dir: &str,
    gid: i32,
    uid: u32,
    wid: i32,
    title: &str,
    content: &str,
    now: u64,
) -> Result<Mark, &'static str> {
    let mut marks = load(dir);
    let idx = marks
        .iter()
        .position(|m| m.gid == gid && m.wid == wid && m.uid == uid)
        .ok_or("not_found")?;
    validate(title, content, true)?;
    marks[idx].title = flat(title);
    marks[idx].content = flat(content);
    marks[idx].created = now;
    let m = marks[idx].clone();
    save(dir, &marks);
    Ok(m)
}

pub fn delete(dir: &str, gid: i32, uid: u32, id: i32) -> Result<i32, &'static str> {
    let mut marks = load(dir);
    let idx = marks
        .iter()
        .position(|m| m.gid == gid && m.id == id && m.uid == uid)
        .ok_or("not_found")?;
    marks.remove(idx);
    save(dir, &marks);
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> String {
        let d = crate::testutil::tmp(&format!("sd_mark_{tag}"));
        let _ = fs::create_dir_all(&d);
        d.to_str().unwrap().to_string()
    }

    #[test]
    fn add_edit_delete_roundtrip() {
        let d = tmp("crud");
        let m = add(&d, 8, 200001, "夜霄玄客", 1, 623651, "集合", "都来建鹿砦", 100).unwrap();
        assert_eq!(m.id, 1);
        assert!(row_json(&m).contains("\"title\":\"集合\""));
        let e = edit(&d, 8, 200001, 623651, "改点", "改到码头", 200).unwrap();
        assert_eq!(e.content, "改到码头");
        assert_eq!(delete(&d, 8, 200001, 1).unwrap(), 1);
        assert!(of_guild(&d, 8).is_empty());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn limit_permission_and_lengths() {
        let d = tmp("rules");
        // 指挥官 5 / 会长 1 / 副会长 2 可插旗；官员 3/4 客户端无入口，服务端同拒
        assert!(add(&d, 7, 100, "指挥官", 5, 111111, "集合", "来", 1).is_ok());
        assert!(add(&d, 8, 101, "官员", 3, 222222, "集合", "来", 1).is_err());
        assert!(add(&d, 8, 102, "路人", 0, 333333, "集合", "来", 1).is_err());
        // 上限 2 个
        add(&d, 8, 200001, "甲", 1, 623651, "一", "说明", 1).unwrap();
        add(&d, 8, 200001, "甲", 1, 623652, "二", "说明", 1001).unwrap();
        assert!(add(&d, 8, 200001, "甲", 1, 623653, "三", "说明", 2001).is_err());
        // 名称 10 字、描述 60 字
        let long: String = "标".repeat(11);
        assert!(add(&d, 9, 1, "乙", 1, 623651, &long, "说明", 1).is_err());
        let long: String = "述".repeat(61);
        assert!(add(&d, 9, 1, "乙", 1, 623651, "名称", &long, 1).is_err());
        // 同格不能重复插旗，别人不能改别人的旗
        assert!(add(&d, 8, 200001, "甲", 1, 623651, "重复", "说明", 4).is_err());
        assert!(edit(&d, 8, 999, 623651, "偷改", "说明", 5).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn cooldown_and_union_attr() {
        let d = tmp("cd");
        add(&d, 7, 300001, "丙", 1, 111111, "一", "说明", 1000).unwrap();
        // 冷却内再插：拒
        assert_eq!(cooldown_left(&d, 300001, 1001), MARK_COOLDOWN - 1);
        assert!(add(&d, 7, 300001, "丙", 1, 222222, "二", "说明", 1001).is_err());
        // 冷却结束后放行
        assert_eq!(cooldown_left(&d, 300001, 1000 + MARK_COOLDOWN), 0);
        add(&d, 7, 300001, "丙", 1, 222222, "二", "说明", 1000 + MARK_COOLDOWN).unwrap();
        // 表行：冷却绝对时间 + 红点
        set_new(&d, 300001, 1);
        let obj = attr_object(&d, 300001, 1000 + MARK_COOLDOWN, 2);
        assert!(obj.contains("\"new_union_mark\":1"));
        assert!(obj.contains("\"user_id\":300001"));
        assert!(obj.contains("\"official_id\":2"));
        set_new(&d, 300001, 0);
        assert!(attr_push_row(&d, 300001, 1000 + MARK_COOLDOWN, 2)
            .starts_with("[2,\"Tb_user_union_attr\","));
        // 没插过旗的账号也要有一行（客户端拿不到行会直接 return，禁止弹窗）
        assert_eq!(attr_of(&d, 400001).next, 0);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn rows_json_only_own_guild() {        let d = tmp("guilds");
        add(&d, 8, 200001, "甲", 1, 623651, "一", "说明", 1).unwrap();
        add(&d, 9, 10001, "乙", 2, 623652, "二", "说明", 2).unwrap();
        let rows = rows_json(&d, 8);
        assert!(rows.starts_with('['));
        assert_eq!(rows.matches("\"wid\":").count(), 1);
        assert!(rows.contains("623651"));
        assert!(!rows.contains("623652"));
        assert_eq!(rows_json(&d, 0), "[]");
        let _ = fs::remove_dir_all(&d);
    }
}
