// 公会编组编号：组名去掉组织后缀当前缀，组内按势力值从高到低编两位序号，
// 结果写进个人介绍（AttrUser.introduction），同时用于要塞命名。
//
// 例：组「黑风团」→ 前缀「黑风」→ 黑风01 / 黑风02 …（势力值第一的是 01）
//
// 存储 <data_dir>/player_intro.txt：uid \t code \t base
//   code = 当前编号（如「黑风08」）；未入组为空
//   base = 玩家自己写的介绍原文（501 设置），编号变动时不会被吞掉
//
// 个人资料页显示的文本 = base 为空 ? code : (code 为空 ? base : "code · base")
use std::collections::HashMap;
use std::fs;

use crate::game::guild_group::Group;

/// 组名末尾的组织字。「黑风团」去掉「团」剩「黑风」。
const SUFFIXES: &[&str] = &[
    "团", "队", "组", "营", "连", "军", "部", "会", "盟", "社", "阁", "堂", "班", "伍", "旅",
];

#[derive(Clone, Debug, Default)]
pub struct IntroRow {
    pub code: String,
    pub base: String,
}

fn path(dir: &str) -> String {
    format!("{dir}/player_intro.txt")
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

pub fn load(dir: &str) -> HashMap<u32, IntroRow> {
    let mut m = HashMap::new();
    for line in fs::read_to_string(path(dir)).unwrap_or_default().lines() {
        if line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 2 {
            continue;
        }
        let Ok(uid) = f[0].trim().parse::<u32>() else {
            continue;
        };
        m.insert(
            uid,
            IntroRow {
                code: f[1].trim().to_string(),
                base: f.get(2).map(|s| s.trim().to_string()).unwrap_or_default(),
            },
        );
    }
    m
}

fn save(dir: &str, rows: &HashMap<u32, IntroRow>) {
    let mut out = String::from("# uid\tcode\tbase（由公会编组自动维护，code 空 = 未分组）\n");
    let mut ids: Vec<&u32> = rows.keys().collect();
    ids.sort();
    for uid in ids {
        let r = &rows[uid];
        out.push_str(&format!("{}\t{}\t{}\n", uid, clean(&r.code), clean(&r.base)));
    }
    let _ = fs::write(path(dir), out);
}

fn join(code: &str, base: &str) -> String {
    match (code.trim(), base.trim()) {
        ("", "") => String::new(),
        (c, "") => c.to_string(),
        ("", b) => b.to_string(),
        (c, b) => format!("{c} · {b}"),
    }
}

/// 一行存储记录 → 资料页显示文本。
pub fn intro_text(r: &IntroRow) -> String {
    join(&r.code, &r.base)
}

/// 资料页显示的介绍文本。
pub fn intro_of(dir: &str, uid: u32) -> String {
    load(dir)
        .get(&uid)
        .map(|r| join(&r.code, &r.base))
        .unwrap_or_default()
}

/// 当前编号（如「黑风08」）；未入组返回空串。
pub fn code_of(dir: &str, uid: u32) -> String {
    load(dir).get(&uid).map(|r| r.code.clone()).unwrap_or_default()
}

/// 501 设置自定义介绍：只改 base，编号保留。
pub fn set_base(dir: &str, uid: u32, base: &str) -> String {
    let mut rows = load(dir);
    let entry = rows.entry(uid).or_default();
    entry.base = clean(base.trim());
    let intro = join(&entry.code, &entry.base);
    save(dir, &rows);
    intro
}

/// 组名前缀：去掉末尾组织字，取前两个字（「黑风团」→「黑风」）。
pub fn prefix_of(name: &str) -> String {
    let raw = name.trim();
    if raw.is_empty() {
        return "编组".to_string();
    }
    let mut s = raw.to_string();
    loop {
        let mut hit = None;
        for suf in SUFFIXES {
            if s.ends_with(suf) && s.chars().count() > suf.chars().count() {
                hit = Some(suf.chars().count());
                break;
            }
        }
        match hit {
            Some(n) => {
                let keep = s.chars().count() - n;
                s = s.chars().take(keep).collect();
            }
            None => break,
        }
    }
    let chars: Vec<char> = s.chars().collect();
    let take: String = chars.iter().take(2).collect();
    if take.is_empty() {
        raw.chars().take(2).collect()
    } else {
        take
    }
}

/// 编号：「黑风」+ 序号（01 起，超两位不截断）。
pub fn number(prefix: &str, idx: usize) -> String {
    if idx < 100 {
        format!("{prefix}{idx:02}")
    } else {
        format!("{prefix}{idx}")
    }
}

/// 重算本公会所有成员的编号并落盘，返回编号发生变化的 (uid, 新介绍文本)。
///
/// member_uids：本公会全体成员（不在这批里的 uid 不会被改动，避免误清
/// 同一份文件里其他公会成员）。powers：uid → 势力值（缺省按 0）。
pub fn refresh(
    dir: &str,
    gid: i32,
    groups: &[Group],
    member_uids: &[u32],
    powers: &HashMap<u32, u32>,
) -> Vec<(u32, String)> {
    let mut rows = load(dir);
    // 目标状态：先默认「无编号」，再按组覆盖。
    let mut want: HashMap<u32, String> = HashMap::new();
    for uid in member_uids {
        want.insert(*uid, String::new());
    }
    for g in groups.iter().filter(|g| g.guild_id == gid) {
        let prefix = prefix_of(&g.name);
        let mut members: Vec<u32> = g.members.clone();
        members.sort_by(|a, b| {
            let pa = powers.get(a).copied().unwrap_or(0);
            let pb = powers.get(b).copied().unwrap_or(0);
            pb.cmp(&pa).then(a.cmp(b))
        });
        members.dedup();
        for (i, uid) in members.iter().enumerate() {
            if want.contains_key(uid) {
                want.insert(*uid, number(&prefix, i + 1));
            }
        }
    }

    let mut changed = Vec::new();
    for (uid, code) in want {
        let row = rows.entry(uid).or_default();
        if row.code == code {
            continue;
        }
        row.code = code;
        let intro = join(&row.code, &row.base);
        changed.push((uid, intro));
    }
    if !changed.is_empty() {
        save(dir, &rows);
    }
    changed
}

/// 退出公会/解散编组时清掉编号。
pub fn clear(dir: &str, uids: &[u32]) -> Vec<(u32, String)> {
    let mut rows = load(dir);
    let mut changed = Vec::new();
    for uid in uids {
        if let Some(row) = rows.get_mut(uid) {
            if row.code.is_empty() {
                continue;
            }
            row.code.clear();
            changed.push((*uid, join(&row.code, &row.base)));
        }
    }
    if !changed.is_empty() {
        save(dir, &rows);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(id: i32, gid: i32, name: &str, members: Vec<u32>) -> Group {
        Group {
            id,
            guild_id: gid,
            name: name.to_string(),
            leader_uid: members.first().copied().unwrap_or(0),
            members,
        }
    }

    #[test]
    fn prefix_and_number() {
        assert_eq!(prefix_of("黑风团"), "黑风");
        assert_eq!(prefix_of("黑风"), "黑风");
        assert_eq!(prefix_of("铁血军团"), "铁血");
        assert_eq!(prefix_of("先锋营"), "先锋");
        assert_eq!(number("黑风", 1), "黑风01");
        assert_eq!(number("黑风", 8), "黑风08");
        assert_eq!(number("黑风", 120), "黑风120");
    }

    #[test]
    fn refresh_orders_by_power_and_writes_intro() {
        let d = crate::testutil::tmp("sd_num");
        let _ = fs::create_dir_all(&d);
        let ds = d.to_str().unwrap();
        let groups = vec![group(1, 9, "黑风团", vec![101, 102, 103])];
        let mut powers = HashMap::new();
        powers.insert(101, 5_000);
        powers.insert(102, 90_000);
        powers.insert(103, 40_000);
        let changed = refresh(ds, 9, &groups, &[101, 102, 103, 104], &powers);
        assert_eq!(changed.len(), 3);
        assert_eq!(code_of(ds, 102), "黑风01");
        assert_eq!(code_of(ds, 103), "黑风02");
        assert_eq!(code_of(ds, 101), "黑风03");
        assert_eq!(code_of(ds, 104), "");
        assert_eq!(intro_of(ds, 102), "黑风01");
        // 自定义介绍保留，编号追加在前面。
        set_base(ds, 102, "我是老王");
        assert_eq!(intro_of(ds, 102), "黑风01 · 我是老王");
        // 换组后编号重排，base 不被吞。
        let groups = vec![group(2, 9, "黑风团", vec![101, 104])];
        refresh(ds, 9, &groups, &[101, 102, 103, 104], &powers);
        assert_eq!(code_of(ds, 101), "黑风01");
        assert_eq!(intro_of(ds, 102), "我是老王");
        let _ = fs::remove_dir_all(&d);
    }
}
