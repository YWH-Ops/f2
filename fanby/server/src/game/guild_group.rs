// 公会编组（客户端 UNION_*_GROUP 系列 139..148）。
// 原版编组只用于组织成员；这里把它落盘，任务可以按组选参与者。
use std::collections::HashMap;
use std::fs;

#[derive(Clone, Debug)]
pub struct Group {
    pub id: i32,
    pub guild_id: i32,
    pub name: String,
    pub leader_uid: u32,
    pub members: Vec<u32>,
}

fn path(dir: &str) -> String {
    format!("{dir}/guild_groups.txt")
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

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

pub fn load(dir: &str) -> Vec<Group> {
    let Ok(text) = fs::read_to_string(path(dir)) else {
        return Vec::new();
    };
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 5 {
                return None;
            }
            Some(Group {
                id: f[0].parse().ok()?,
                guild_id: f[1].parse().ok()?,
                name: f[2].to_string(),
                leader_uid: f[3].parse().unwrap_or(0),
                members: f[4]
                    .split(';')
                    .filter_map(|x| x.trim().parse().ok())
                    .collect(),
            })
        })
        .collect()
}

pub fn save(dir: &str, groups: &[Group]) {
    let mut out = String::from("# id\tgid\tname\tleader_uid\tmembers\n");
    for g in groups {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            g.id,
            g.guild_id,
            clean(&g.name),
            g.leader_uid,
            g.members
                .iter()
                .map(|u| u.to_string())
                .collect::<Vec<_>>()
                .join(";")
        ));
    }
    let _ = fs::write(path(dir), out);
}

pub fn list(dir: &str, gid: i32) -> Vec<Group> {
    load(dir).into_iter().filter(|g| g.guild_id == gid).collect()
}

pub fn find(dir: &str, gid: i32, id: i32) -> Option<Group> {
    load(dir)
        .into_iter()
        .find(|g| g.guild_id == gid && g.id == id)
}

#[allow(dead_code)] // 编组名查询：现随列表一起下发
pub fn name_of(dir: &str, gid: i32, id: i32) -> Option<String> {
    find(dir, gid, id).map(|g| g.name)
}

pub fn group_of(dir: &str, gid: i32, uid: u32) -> Option<Group> {
    list(dir, gid).into_iter().find(|g| g.members.contains(&uid))
}

pub fn member_uids(dir: &str, gid: i32, id: i32) -> Vec<u32> {
    find(dir, gid, id).map(|g| g.members).unwrap_or_default()
}

pub fn create(
    dir: &str,
    gid: i32,
    name: &str,
    leader_uid: u32,
    extra_members: &[u32],
    now: u64,
) -> Option<Group> {
    if gid <= 0 {
        return None;
    }
    let mut groups = load(dir);
    if groups.iter().filter(|g| g.guild_id == gid).count() >= 6 {
        return None;
    }
    let id = groups.iter().map(|g| g.id).max().unwrap_or(0) + 1;
    let name = if name.trim().is_empty() {
        format!("编组{id}")
    } else {
        clean(name.trim())
    };
    let mut members = Vec::new();
    if leader_uid > 0 {
        members.push(leader_uid);
    }
    for uid in extra_members {
        // 139 创建分组时客户端会把勾选的成员一起带上来；同一人只进一个组。
        if *uid == 0 || members.contains(uid) {
            continue;
        }
        if groups.iter().any(|g| g.guild_id == gid && g.members.contains(uid)) {
            continue;
        }
        members.push(*uid);
    }
    let g = Group {
        id,
        guild_id: gid,
        name,
        leader_uid,
        members,
    };
    groups.push(g.clone());
    save(dir, &groups);
    crate::flow::guild_operation::event(dir, 0, leader_uid, "group_create", &format!("gid={gid} group={id} name={} t={now}", g.name), now);
    Some(g)
}

pub fn rename(dir: &str, gid: i32, id: i32, name: &str) -> bool {
    let mut groups = load(dir);
    let Some(g) = groups.iter_mut().find(|g| g.guild_id == gid && g.id == id) else {
        return false;
    };
    g.name = clean(name.trim());
    save(dir, &groups);
    true
}

pub fn destroy(dir: &str, gid: i32, id: i32) -> bool {
    let mut groups = load(dir);
    let before = groups.len();
    groups.retain(|g| !(g.guild_id == gid && g.id == id));
    save(dir, &groups);
    before != groups.len()
}

pub fn add_member(dir: &str, gid: i32, id: i32, uid: u32) -> bool {
    let mut groups = load(dir);
    let Some(g) = groups.iter_mut().find(|g| g.guild_id == gid && g.id == id) else {
        return false;
    };
    if uid == 0 || g.members.contains(&uid) {
        return false;
    }
    g.members.push(uid);
    save(dir, &groups);
    true
}

pub fn remove_member(dir: &str, gid: i32, uid: u32) -> bool {
    let mut groups = load(dir);
    let mut changed = false;
    for g in groups.iter_mut().filter(|g| g.guild_id == gid) {
        let before = g.members.len();
        g.members.retain(|u| *u != uid);
        if g.leader_uid == uid {
            g.leader_uid = g.members.first().copied().unwrap_or(0);
        }
        changed |= before != g.members.len();
    }
    if changed {
        save(dir, &groups);
    }
    changed
}

pub fn set_leader(dir: &str, gid: i32, id: i32, uid: u32) -> bool {
    let mut groups = load(dir);
    let Some(g) = groups.iter_mut().find(|g| g.guild_id == gid && g.id == id) else {
        return false;
    };
    if !g.members.contains(&uid) {
        return false;
    }
    g.leader_uid = uid;
    save(dir, &groups);
    true
}

pub fn json_list(
    dir: &str,
    gid: i32,
    powers: &HashMap<u32, u32>,
    names: &HashMap<u32, String>,
) -> String {
    // 客户端 GuildUtil.onGuildGetGroupList 把 142 回包当「数组的数组」，每行
    // 按位置取 6 个字段：
    //   [groupId, groupName, leaderId, leaderName, memberNums, honorNums]
    // leaderId==0 时 leaderName 写一个空格。返回对象数组会让客户端解析全错，
    // 列表恒空 —— 表现就是「建了分组但看不见」。
    let rows = list(dir, gid)
        .into_iter()
        .map(|g| {
            let leader_name = if g.leader_uid > 0 {
                names.get(&g.leader_uid).cloned().unwrap_or_default()
            } else {
                " ".to_string()
            };
            let honor: u32 = g
                .members
                .iter()
                .map(|u| powers.get(u).copied().unwrap_or(0))
                .sum();
            format!(
                "[{},\"{}\",{},\"{}\",{},{}]",
                g.id,
                esc(&g.name),
                g.leader_uid,
                esc(&leader_name),
                g.members.len(),
                honor
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("[{rows}]")
}

/// 143 UNION_GET_ALL_MEMBER_LIST_FOR_CHAT：[uid, groupId, groupName] 三元组的
/// 数组。客户端先把每行 uid 拿去公会成员列表里找，找不到就跳过 —— 所以这里
/// 只输出「确实还在公会里且已分组」的成员。
pub fn brief_members_json(dir: &str, gid: i32, member_uids: &[u32]) -> String {
    let mut rows = Vec::new();
    for g in list(dir, gid) {
        for uid in &g.members {
            if !member_uids.contains(uid) {
                continue;
            }
            rows.push(format!("[{},{},\"{}\"]", uid, g.id, esc(&g.name)));
        }
    }
    format!("[{}]", rows.join(","))
}

#[allow(dead_code)] // 成员所属编组：客户端未发
pub fn group_id_of_uid(dir: &str, gid: i32, uid: u32) -> i32 {
    group_of(dir, gid, uid).map(|g| g.id).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_move_and_destroy() {
        let d = crate::testutil::tmp("sd_grp");
        let _ = fs::create_dir_all(&d);
        let ds = d.to_str().unwrap();
        let main = create(ds, 7, "主力", 101, &[103], 100).unwrap();
        assert_eq!(member_uids(ds, 7, main.id), vec![101, 103]);
        let two = create(ds, 7, "二队", 201, &[], 101).unwrap();
        assert_eq!(two.members, vec![201]);
        assert_eq!(list(ds, 7).len(), 2);
        let powers = HashMap::new();
        let names = HashMap::new();
        assert!(json_list(ds, 7, &powers, &names).starts_with("[["));
        assert!(brief_members_json(ds, 7, &[101, 103]).contains("\"主力\""));
        assert!(add_member(ds, 7, main.id, 102));
        assert!(!add_member(ds, 7, main.id, 102));
        assert_eq!(member_uids(ds, 7, main.id), vec![101, 103, 102]);
        assert_eq!(group_id_of_uid(ds, 7, 102), main.id);
        assert!(remove_member(ds, 7, 101));
        assert_eq!(find(ds, 7, main.id).unwrap().leader_uid, 103);
        assert!(destroy(ds, 7, main.id));
        assert_eq!(list(ds, 7).len(), 1);
        let _ = fs::remove_dir_all(&d);
    }
}
