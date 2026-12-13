// 官员/成员/编号/领地归属/同步与测试

use std::collections::HashMap;
use std::fs;
use crate::log::log_line;

use super::*;

pub fn set_position(data_dir: &str, gid: i32, uid: u32, pos: u32) -> bool {
    let mut s = store(data_dir);
    let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) else {
        return false;
    };
    // 会长唯一：任命新会长时旧会长自动降为普通成员（原版禅让语义）。
    if pos == 1 {
        for m in g.members.iter_mut() {
            if m.position == 1 && m.uid != uid {
                m.position = 0;
            }
        }
        if let Some(m) = g.members.iter().find(|m| m.uid == uid) {
            g.leader_uid = m.uid;
            g.leader_name = m.name.clone();
        }
    }
    if let Some(m) = g.members.iter_mut().find(|m| m.uid == uid) {
        m.position = pos.min(5);
        s.save();
        true
    } else {
        false
    }
}

/// 公会成员的账号列表（按 uid 反查 characters.txt），用于给在线成员推送。
pub fn member_accounts(data_dir: &str, gid: i32) -> Vec<String> {
    let uids: std::collections::HashSet<u32> =
        members_of(data_dir, gid).into_iter().map(|m| m.uid).collect();
    let mut out = Vec::new();
    if uids.is_empty() {
        return out;
    }
    for line in fs::read_to_string(format!("{data_dir}/characters.txt"))
        .unwrap_or_default()
        .lines()
    {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 2 {
            if let Ok(uid) = f[1].parse::<u32>() {
                if uids.contains(&uid) {
                    out.push(f[0].to_string());
                }
            }
        }
    }
    out
}

/// uid → 登录账号（characters.txt 第一列账号、第二列 uid）。
pub fn account_of_uid(data_dir: &str, uid: u32) -> Option<String> {    for line in fs::read_to_string(format!("{data_dir}/characters.txt"))
        .unwrap_or_default()
        .lines()
    {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 2 {
            if f[1].parse::<u32>().ok() == Some(uid) {
                return Some(f[0].to_string());
            }
        }
    }
    None
}

/// 城池归属变化时同步公会的 npc_city_count（公会榜/总览用）。
pub fn bump_city_count(data_dir: &str, gid: i32, delta: i32) {
    let mut s = store(data_dir);
    if let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) {
        g.npc_city_count = (g.npc_city_count as i32 + delta).max(0) as u32;
        s.save();
    }
}

pub fn set_notice(data_dir: &str, gid: i32, text: &str) -> bool {
    let mut s = store(data_dir);
    if let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) {
        g.notice = text.to_string();
        s.save();
        true
    } else {
        false
    }
}

pub fn notice_of(data_dir: &str, gid: i32) -> String {
    store(data_dir)
        .guilds
        .iter()
        .find(|g| g.id == gid)
        .map(|g| g.notice.clone())
        .unwrap_or_default()
}

pub fn members_of(data_dir: &str, gid: i32) -> Vec<GuildMember> {
    store(data_dir)
        .guilds
        .iter()
        .find(|g| g.id == gid)
        .map(|g| g.members.clone())
        .unwrap_or_default()
}

/// 编组列表（142）——必须是客户端要的「数组的数组」六元组。
pub fn group_list_json(data_dir: &str, gid: i32) -> String {
    let mut powers = HashMap::new();
    let mut names = HashMap::new();
    if gid > 0 {
        for m in members_from_file(data_dir, gid) {
            powers.insert(m.uid, m.power);
            names.insert(m.uid, m.name);
        }
    }
    crate::game::guild_group::json_list(data_dir, gid, &powers, &names)
}

/// 编组成员归属（143）：[[uid, 组id, 组名]]。
pub fn group_brief_json(data_dir: &str, gid: i32) -> String {
    let uids: Vec<u32> = members_from_file(data_dir, gid)
        .iter()
        .map(|m| m.uid)
        .collect();
    crate::game::guild_group::brief_members_json(data_dir, gid, &uids)
}

/// 直接读 guilds.txt 取成员（不走全局 Mutex 缓存，供持锁场景下调用）。
pub(crate) fn members_from_file(data_dir: &str, gid: i32) -> Vec<GuildMember> {
    let mut out = Vec::new();
    for line in fs::read_to_string(guilds_path(data_dir))
        .unwrap_or_default()
        .lines()
    {
        if line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 12 || f[0].trim().parse::<i32>().ok() != Some(gid) {
            continue;
        }
        for part in f[11].split(';') {
            let p: Vec<&str> = part.split(':').collect();
            if p.len() < 6 {
                continue;
            }
            let Ok(uid) = p[0].trim().parse::<u32>() else {
                continue;
            };
            out.push(GuildMember {
                uid,
                name: p[1].to_string(),
                position: p[2].trim().parse().unwrap_or(0),
                donate: p[3].trim().parse().unwrap_or(0),
                donate_weekly: p[4].trim().parse().unwrap_or(0),
                power: p[5].trim().parse().unwrap_or(0),
                region: p.get(6).and_then(|v| v.trim().parse().ok()).unwrap_or(0),
                country: p.get(7).map(|v| v.to_string()).unwrap_or_else(|| "CN".into()),
            });
        }
    }
    out
}

/// 重算本公会所有成员的编组编号并写个人介绍，返回编号变化的 (uid, 新介绍)。
///
/// 只读 guilds.txt，不碰全局 Mutex —— 上层在持有公会锁时也能直接调用。
pub fn refresh_numbers(data_dir: &str, gid: i32) -> Vec<(u32, String)> {
    if gid <= 0 {
        return Vec::new();
    }
    let members = members_from_file(data_dir, gid);
    let mut powers = HashMap::new();
    let mut uids = Vec::new();
    for m in &members {
        powers.insert(m.uid, m.power);
        uids.push(m.uid);
    }
    let groups = crate::game::guild_group::list(data_dir, gid);
    crate::game::guild_number::refresh(data_dir, gid, &groups, &uids, &powers)
}

/// 公会成员 (uid, 名字) 列表（读文件，不碰全局锁）。
pub fn member_named(data_dir: &str, gid: i32) -> Vec<(u32, String)> {
    members_from_file(data_dir, gid)
        .into_iter()
        .map(|m| (m.uid, m.name))
        .collect()
}

/// 公会成员 uid（读文件，不碰全局锁）。
pub fn member_uids(data_dir: &str, gid: i32) -> Vec<u32> {
    members_from_file(data_dir, gid).iter().map(|m| m.uid).collect()
}

/// uid → 公会 id（读 guilds.txt 的成员串，段格式 `uid:名字:职位:...`）。
pub fn gid_of_uid(data_dir: &str, uid: u32) -> i32 {
    for line in fs::read_to_string(guilds_path(data_dir))
        .unwrap_or_default()
        .lines()
    {
        if line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 12 {
            continue;
        }
        let Ok(gid) = f[0].trim().parse::<i32>() else {
            continue;
        };
        for part in f[11].split(';') {
            if part.split(':').next().and_then(|v| v.trim().parse::<u32>().ok()) == Some(uid) {
                return gid;
            }
        }
    }
    0
}

/// 地块归属：wid → (uid, 名字, 公会id)。
///
/// 读 characters.txt 的 lands 列（第 9 列，`wid[:保护到期];wid[:...]`）。
/// AI 玩家和真人共用这张表，所以别人的地也查得到——客户端
/// MapSelect_Top 的人像行（归属玩家名）和菱形行（公会名）就靠它，
/// 一直下发空串时那两行永远是空白。
pub fn land_owner_of(data_dir: &str, wid: i32) -> Option<(u32, String, i32)> {
    if wid <= 0 {
        return None;
    }
    for line in crate::data::store::read_chars(&format!("{data_dir}/characters.txt")).lines() {
        if line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 9 {
            continue;
        }
        let Ok(uid) = f[1].trim().parse::<u32>() else {
            continue;
        };
        let hit = f[8].split(';').any(|seg| {
            seg.split(':')
                .next()
                .and_then(|v| v.trim().parse::<i32>().ok())
                == Some(wid)
        });
        if !hit {
            continue;
        }
        let name = f[2].trim().to_string();
        let gid = gid_of_uid(data_dir, uid);
        return Some((uid, name, gid));
    }
    None
}

/// AI 成员的周期性捐献：把 amount 资源折成公会经验（不扣资源，AI 视为已捐）。
/// 返回公会 id（成功时），供调用方推送公会主页刷新经验条。
pub fn ai_donate(data_dir: &str, account: &str, uid: u32, amount: u32) -> Option<i32> {
    let gid = guild_id_of(data_dir, account);
    if gid <= 0 || amount == 0 {
        return None;
    }
    let mut s = store(data_dir);
    let g = s.guilds.iter_mut().find(|g| g.id == gid)?;
    let (level, exp) = union_add_exp(g.level, g.exp, amount);
    let leveled = level != g.level;
    g.level = level;
    g.exp = exp;
    if let Some(m) = g.members.iter_mut().find(|m| m.uid == uid) {
        m.donate += amount;
        m.donate_weekly += amount;
    }
    s.save();
    if leveled {
        log_line(&format!("[guild] #{gid} level up -> {level} (ai donate {uid})"));
    } else {
        log_line(&format!("[guild] #{gid} ai donate {uid} +{amount} -> lv={level} exp={exp}"));
    }
    Some(gid)
}

#[allow(dead_code)] // 会长查询：现用 member_of + position
pub fn leader_of(data_dir: &str, gid: i32) -> Option<GuildMember> {
    store(data_dir)
        .guilds
        .iter()
        .find(|g| g.id == gid)
        .and_then(|g| g.members.iter().find(|m| m.position == 1).cloned())
}

pub fn guild_of_account(data_dir: &str, account: &str) -> Option<Guild> {
    let s = store(data_dir);
    let gid = s.my_guild.get(account).copied().unwrap_or(0);
    s.guilds.iter().find(|g| g.id == gid).cloned()
}

pub fn all_guilds(data_dir: &str) -> Vec<Guild> {
    store(data_dir).guilds.clone()
}

pub fn member_of(data_dir: &str, gid: i32, uid: u32) -> Option<GuildMember> {
    members_of(data_dir, gid).into_iter().find(|m| m.uid == uid)
}

/// AI 建会（与 102 同语义，但由服务端模拟器调用，不经过协议）。
pub fn ai_create_guild(data_dir: &str, name: &str, u: &UserView) -> Option<i32> {
    let mut s = store(data_dir);
    if name.chars().count() < 3 || s.guilds.iter().any(|g| g.name == name) {
        return None;
    }
    let gid = s.guilds.iter().map(|g| g.id).max().unwrap_or(0) + 1;
    s.guilds.push(Guild {
        id: gid,
        name: name.to_string(),
        leader_uid: u.user_id,
        leader_name: u.name.clone(),
        level: 1,
        exp: 0,
        notice: String::new(),
        region: u.region,
        power: u.power,
        apply_state: true,
        language: "zh".into(),
        npc_city_count: 0,
        members: vec![GuildMember {
            uid: u.user_id,
            name: u.name.clone(),
            position: 1,
            donate: 0,
            donate_weekly: 0,
            power: u.power,
            region: u.region,
            country: "CN".into(),
        }],
    });
    s.my_guild.insert(u.account.clone(), gid);
    s.save();
    Some(gid)
}

/// AI 入会：只允许 open（apply_state）且未满 50 人的公会。
pub fn ai_join_guild(data_dir: &str, gid: i32, u: &UserView) -> bool {
    let mut s = store(data_dir);
    let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) else {
        return false;
    };
    if !g.apply_state || g.members.len() >= 50 {
        return false;
    }
    if g.members.iter().any(|m| m.uid == u.user_id) {
        s.my_guild.insert(u.account.clone(), gid);
        s.save();
        return true;
    }
    g.members.push(GuildMember {
        uid: u.user_id,
        name: u.name.clone(),
        position: 0,
        donate: 0,
        donate_weekly: 0,
        power: u.power,
        region: u.region,
        country: "CN".into(),
    });
    s.my_guild.insert(u.account.clone(), gid);
    s.save();
    true
}

#[allow(dead_code)] // AI 退会：AI 侧只建会/入会
pub fn ai_leave_guild(data_dir: &str, account: &str, uid: u32) {
    let mut s = store(data_dir);
    let gid = s.my_guild.get(account).copied().unwrap_or(0);
    if let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) {
        g.members.retain(|m| m.uid != uid);
    }
    s.my_guild.remove(account);
    s.save();
}

/// 更新成员的战力/贡献（AI tick 定期刷新，让成员列表的排行与官职重算有依据）。
pub fn sync_member(data_dir: &str, gid: i32, uid: u32, power: u32, merit: u32) {
    let mut s = store(data_dir);
    if let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) {
        if let Some(m) = g.members.iter_mut().find(|m| m.uid == uid) {
            m.power = power;
            m.donate_weekly = m.donate_weekly.max(merit);
        }
        s.save();
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn view(account: &str, uid: u32, name: &str) -> UserView {
        UserView {
            account: account.to_string(),
            user_id: uid,
            name: name.to_string(),
            region: 1,
            power: 1000,
        }
    }

    pub(crate) fn tmp(tag: &str) -> String {
        let d = crate::testutil::tmp(&format!("sd_guild_{tag}"));
        // 目录名只带 tag + pid，而 Windows 会复用 pid：上一轮跑测留下的
        // `sd_guild_apply_<pid>/guilds.txt` 会被这一轮当成初始状态读进来，
        // 于是 `102` 分出来的 gid 不是 1 而是 7，四条断言随机失败
        // （`apply_is_pending_until_approved` 的 `left: 7 right: 0` 就是这个）。
        // 每次开跑前清空，保证每个用例都从空目录开始。
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::create_dir_all(&d);
        d.to_str().unwrap().to_string()
    }

    /// 申请只登记、不直接入会；审批通过后才成为成员。
    #[test]
    pub(crate) fn apply_is_pending_until_approved() {
        let dir = tmp("apply");
        let leader = view("leader", 1, "会长");
        let gid = json_reply(&dir, 102, "[\"测试公会\",\"zh\"]", &leader)
            .trim_matches(['[', ']'])
            .parse::<i32>()
            .unwrap();
        let applicant = view("app", 2, "申请人");
        let reply = json_reply(&dir, 106, &format!("[{gid}]"), &applicant);
        assert_eq!(reply, format!("[{gid}]"));
        assert_eq!(guild_id_of(&dir, "app"), 0, "申请不应直接入会");
        assert!(store(&dir).applied("app", gid));
        // 会长审批通过
        let _ = json_reply(&dir, 105, &format!("[[2],[1]]"), &leader);
        assert_eq!(guild_id_of(&dir, "app"), gid);
        assert!(!store(&dir).applied("app", gid));
    }

    /// 已在公会里的人不能再申请/建会。
    #[test]
    pub(crate) fn apply_and_create_rejected_when_in_guild() {
        let dir = tmp("reject");
        let leader = view("l2", 11, "会长二");
        let gid = json_reply(&dir, 102, "[\"已有公会\",\"zh\"]", &leader)
            .trim_matches(['[', ']'])
            .parse::<i32>()
            .unwrap();
        assert_eq!(json_reply(&dir, 106, "[1]", &leader), "[-1]");
        assert_eq!(json_reply(&dir, 102, "[\"另一个会\",\"zh\"]", &leader), "[-1]");
        let _ = gid;
    }

    /// 100 带别人公会 id：回公开信息，不能带公告（内部内容）。
    #[test]
    pub(crate) fn other_guild_overview_hides_notice() {
        let dir = tmp("overview");
        let leader = view("l3", 21, "会长三");
        let gid = json_reply(&dir, 102, "[\"公开会\",\"zh\"]", &leader)
            .trim_matches(['[', ']'])
            .parse::<i32>()
            .unwrap();
        let _ = json_reply(&dir, 128, "[\"内部机密公告\"]", &leader);
        let s = store(&dir);
        let g = s.guilds.iter().find(|g| g.id == gid).unwrap();
        let bytes = guild_overview_public_pb(Some(g));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("公开会"));
        assert!(!text.contains("内部机密公告"), "公开信息不应包含公告");
        // 自己公会仍拿完整信息（含公告）
        let full = guild_overview_pb(Some(g), 0);
        assert!(String::from_utf8_lossy(&full).contains("内部机密公告"));
    }

    /// 111/104/100 的 dispatch 入口不 panic 且对非成员返回公开数据。
    #[test]
    pub(crate) fn pb_commands_do_not_panic() {
        let dir = tmp("pbs");
        let leader = view("pl", 31, "会长四");
        let gid = json_reply(&dir, 102, "[\"公开二会\",\"zh\"]", &leader)
            .trim_matches(['[', ']'])
            .parse::<i32>()
            .unwrap();
        let outsider = view("po", 32, "路人");
        // 111 附近公会（outsider 视角）
        assert!(!pb_reply(&dir, 111, "[]", &outsider).is_empty());
        // 100 查别人公会（公开）
        let other = pb_reply(&dir, 100, &format!("[{gid}]"), &outsider);
        assert!(!other.is_empty());
        // 100 查自己公会（outsider 没有公会 → guildExist=false 的空包也可解）
        let none = pb_reply(&dir, 100, "[0]", &outsider);
        assert!(!none.is_empty());
        // 104 非会长：空申请列表，但仍返回可解压的 pb
        assert!(!pb_reply(&dir, 104, "[]", &outsider).is_empty());
    }

    /// 建一个「会长 + 一名普通成员」的公会，用于权限回归。
    pub(crate) fn guild_with_member(tag: &str) -> (String, UserView, UserView) {
        let dir = tmp(tag);
        let leader = view("boss", 1, "会长");
        let gid = json_reply(&dir, 102, "[\"权限测试\",\"zh\"]", &leader)
            .trim_matches(['[', ']'])
            .parse::<i32>()
            .unwrap();
        let member = view("mem", 2, "成员");
        let _ = json_reply(&dir, 106, &format!("[{gid}]"), &member);
        let _ = json_reply(&dir, 105, "[[2],[1]]", &leader);
        assert_eq!(guild_id_of(&dir, "mem"), gid, "审批后应已入会");
        (dir, leader, member)
    }

    /// 公告/撤职/编组/解散是管理动作：普通成员一律 [-1]，会长放行。
    #[test]
    pub(crate) fn guild_management_requires_leader_or_vice() {
        let (dir, leader, member) = guild_with_member("perm");
        let gid = guild_id_of(&dir, "boss");

        let before = notice_of(&dir, gid);
        assert_eq!(json_reply(&dir, 128, "[\"被篡改\"]", &member), "[-1]");
        assert_eq!(notice_of(&dir, gid), before, "普通成员不应改到公告");
        assert_eq!(json_reply(&dir, 128, "[\"会长公告\"]", &leader), "[1]");
        assert_eq!(notice_of(&dir, gid), "会长公告");

        assert_eq!(json_reply(&dir, 123, "[[1]]", &member), "[-1]");
        assert_eq!(json_reply(&dir, 139, "[\"小组\",[[2]]]", &member), "[-1]");

        // 解散只有管理能按；退会（109）人人自由
        assert_eq!(json_reply(&dir, 108, "[]", &member), "[-1]");
        assert_eq!(guild_id_of(&dir, "mem"), gid);
        assert_eq!(json_reply(&dir, 109, "[]", &member), "[1]");
        assert_eq!(guild_id_of(&dir, "mem"), 0);
    }

    /// 解散必须真的清干净：公会、成员绑定、编组、标记、编号都要走。
    #[test]
    pub(crate) fn chairman_dissolve_cleans_side_files() {
        let (dir, leader, member) = guild_with_member("dissolve");
        let gid = guild_id_of(&dir, "boss");
        assert_eq!(json_reply(&dir, 139, "[\"一队\",[[1]]]", &leader), "[1]");
        let _ = crate::game::guild_mark::add(
            &dir, gid, 1, "会长", 1, 1500913, "旗", "内容", 1_700_000_000,
        );
        assert!(!crate::game::guild_group::list(&dir, gid).is_empty());
        assert!(!crate::game::guild_mark::of_guild(&dir, gid).is_empty());

        // 副会长（由会长任命）不能解散
        assert_eq!(json_reply(&dir, 122, "[2,2,0]", &leader), "[1]");
        assert_eq!(json_reply(&dir, 108, "[]", &member), "[-1]");
        assert_eq!(guild_id_of(&dir, "boss"), gid, "副会长解散应被拒、公会仍在");

        // 会长解散：全部清空
        assert_eq!(json_reply(&dir, 108, "[]", &leader), "[1]");
        assert_eq!(guild_id_of(&dir, "boss"), 0);
        assert_eq!(guild_id_of(&dir, "mem"), 0);
        assert!(crate::game::guild_group::list(&dir, gid).is_empty());
        assert!(crate::game::guild_mark::of_guild(&dir, gid).is_empty());
    }
}

#[cfg(test)]
pub fn save_members_for_test(dir: &str, gid: i32, members: &[(u32, &str, u32)]) {
    let rows = members
        .iter()
        .map(|(uid, name, pos)| format!("{uid}:{name}:{pos}:0:0:1000:1:CN"))
        .collect::<Vec<_>>()
        .join(";");
    let text = format!(
        "# id\tname\tleader_uid\tleader_name\tlevel\texp\tnotice\tregion\tpower\tapply_state\tlanguage\tmembers\tnpc_city_count\n{gid}\t测试盟\t{}\t盟主\t1\t0\t\t1\t1000\t1\tzh\t{rows}\t0\n",
        members.first().map(|m| m.0).unwrap_or(0)
    );
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(format!("{dir}/guilds.txt"), text);
}
