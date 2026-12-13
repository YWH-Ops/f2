// PB 编码器（字段号照抄 _peek/Msg.proto）+ 读类 cmd 回包

use std::sync::OnceLock;

use crate::exec::pb;

use super::*;

// ---------------------------------------------------------------------------
// PB 编码器（字段号照抄 _peek/Msg.proto）
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 公会等级表（客户端 DB_union_level，经验条上限与人数上限同源）
// ---------------------------------------------------------------------------

pub(crate) struct UnionLevel {
    level: u32,
    /// 本级升到下一级所需经验（经验条的分母）。
    exp: u32,
    people_max: u32,
}

pub(crate) static UNION_LEVELS: OnceLock<Vec<UnionLevel>> = OnceLock::new();

pub(crate) fn union_levels() -> &'static [UnionLevel] {
    UNION_LEVELS.get_or_init(|| {
        let mut rows = Vec::new();
        for line in include_str!("../../../data/union_level.txt").lines() {
            if line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 4 {
                continue;
            }
            let num = |i: usize| f[i].trim().parse::<u32>().unwrap_or(0);
            rows.push(UnionLevel {
                level: num(0),
                exp: num(1),
                people_max: num(3),
            });
        }
        rows
    })
}

pub fn union_people_max(level: u32) -> u32 {
    union_levels()
        .iter()
        .find(|l| l.level == level)
        .map(|l| l.people_max)
        .unwrap_or(50)
}

/// 加经验并按阈值连续升级，返回 (新等级, 升级后剩余经验)。
pub(crate) fn union_add_exp(level: u32, exp: u32, gain: u32) -> (u32, u32) {
    let max = union_levels().last().map(|l| l.level).unwrap_or(level).max(1);
    let mut lv = level.max(1);
    let mut e = exp.saturating_add(gain);
    while lv < max {
        let need = union_levels()
            .iter()
            .find(|l| l.level == lv + 1)
            .map(|l| l.exp)
            .unwrap_or(0);
        if need == 0 || e < need {
            break;
        }
        e -= need;
        lv += 1;
    }
    (lv, e)
}

/// 公会主页（cmd 100）的 snappy 压缩 pb，供捐献/升级后主动推送给在线成员。
pub fn overview_pb(data_dir: &str, gid: i32) -> Vec<u8> {
    // 占城数按**真实占城状态**算：npc_city_count 是累加值，城池状态被重置/丢失
    // 后会残留成「公会已占领 N 座城」的假象（用户反馈「没占领城池却显示占领」）。
    let live = live_city_count(data_dir, gid);
    let s = store(data_dir);
    let g = s.guilds.iter().find(|g| g.id == gid);
    pb::snappy_compress(&guild_overview_pb(g, live))
}

/// 公会当前真实占城数（world 状态表里 owner==gid 的城/关卡数量）。
pub fn live_city_count(data_dir: &str, gid: i32) -> u32 {
    if gid <= 0 {
        return 0;
    }
    crate::game::world::owned_by_guild(data_dir, gid).len() as u32
}

/// 成员在公会里的职位（1 会长 2 副会长 3/4/5 官员/指挥官 0 普通）。
/// AI 任务节奏按职位分配任务类别，所以要能按 uid 查。
pub fn member_position(data_dir: &str, gid: i32, uid: u32) -> u32 {
    if gid <= 0 || uid == 0 {
        return 0;
    }
    let s = store(data_dir);
    s.guilds
        .iter()
        .find(|g| g.id == gid)
        .and_then(|g| g.members.iter().find(|m| m.uid == uid))
        .map(|m| m.position)
        .unwrap_or(0)
}

/// 把 guilds.txt 里累加的 npc_city_count 校正成真实占城数（启动时调用一次）。
pub fn sync_city_counts(data_dir: &str) {
    let live: Vec<(i32, u32)> = {
        let s = store(data_dir);
        s.guilds.iter().map(|g| (g.id, live_city_count(data_dir, g.id))).collect()
    };
    let mut s = store(data_dir);
    let mut changed = false;
    for g in s.guilds.iter_mut() {
        if let Some((_, n)) = live.iter().find(|(id, _)| *id == g.id) {
            if g.npc_city_count != *n {
                g.npc_city_count = *n;
                changed = true;
            }
        }
    }
    if changed {
        s.save();
    }
}

pub(crate) fn guild_overview_pb(g: Option<&Guild>, cities: u32) -> Vec<u8> {
    let mut out = Vec::new();
    pb::bool(&mut out, 1, g.is_some()); // guildExist
    let (leader, vice, gid, name, notice, level, exp, count, region, power, apply, lang, cities) =
        match g {
            Some(g) => (
                g.leader_name.clone(),
                g.members
                    .iter()
                    .find(|m| m.position == 2)
                    .map(|m| m.name.clone())
                    .unwrap_or_default(),
                g.id as u32,
                g.name.clone(),
                g.notice.clone(),
                g.level,
                g.exp,
                g.member_count(),
                g.region,
                g.power,
                g.apply_state,
                g.language.clone(),
                cities,
            ),
            None => (
                String::new(), String::new(), 0, String::new(), String::new(),
                0, 0, 0, 0, 0, false, String::new(), 0,
            ),
        };
    // 客户端公会页「城池」= field 4：用调用方给的实时占城数，别用累加残留值。
    let _ = cities;
    pb::string(&mut out, 2, &leader);
    pb::bool(&mut out, 3, false); // isTraineeUser
    pb::uint32(&mut out, 4, cities);
    pb::uint32(&mut out, 5, gid); // guildId (int32, 正数)
    pb::string(&mut out, 6, &name);
    pb::uint32(&mut out, 7, g.map(|g| g.leader_uid).unwrap_or(0));
    pb::uint32(&mut out, 8, 0); // viceLeaderId（用名字足够渲染）
    pb::bool(&mut out, 9, apply);
    pb::string(&mut out, 10, &notice);
    pb::uint32(&mut out, 11, level);
    pb::uint32(&mut out, 12, exp);
    pb::uint32(&mut out, 13, count);
    pb::uint32(&mut out, 14, region);
    pb::uint32(&mut out, 15, power);
    pb::uint32(&mut out, 16, 0); // demiseEndTime
    pb::uint32(&mut out, 17, 0); // demiseTargetUid
    pb::uint32(&mut out, 18, 0); // woodNpcAdd
    pb::uint32(&mut out, 19, 0); // ironNpcAdd
    pb::uint32(&mut out, 20, 0); // stoneNpcAdd
    pb::uint32(&mut out, 21, 0); // foodNpcAdd
    pb::string(&mut out, 22, &lang);
    pb::string(&mut out, 23, "CN"); // leaderCountry
    let _ = vice;
    out
}

pub(crate) fn member_info_pb(
    m: &GuildMember,
    wid: u32,
    land_count: u32,
    group: Option<(i32, &str)>,
) -> Vec<u8> {
    let mut out = Vec::new();
    pb::uint32(&mut out, 1, m.uid);
    pb::string(&mut out, 2, &m.name);
    pb::uint32(&mut out, 3, m.donate);
    pb::uint32(&mut out, 4, m.position);
    pb::bool(&mut out, 5, false); // isDemise
    pb::bool(&mut out, 6, false); // isAffiliated
    // 客户端「所在州」列 = StateUtil.getStateName(wid/10000, wid%10000)，
    // 这里下发成员主城坐标（x*10000+y），否则恒显示 (0,0)。
    pb::uint32(&mut out, 7, wid);
    pb::uint32(&mut out, 8, m.donate_weekly);
    pb::uint32(&mut out, 9, m.power); // valMight
    pb::uint32(&mut out, 10, 0); // officialWid
    pb::uint32(&mut out, 11, 0); // valHonor
    let (group_id, group_name) = match group {
        Some((id, name)) => (id as u32, name.to_string()),
        None => (0, String::new()),
    };
    pb::uint32(&mut out, 12, group_id); // userGuildGroupId
    pb::string(&mut out, 13, &group_name); // userGuildGroupName
    pb::string(&mut out, 14, &m.country);
    // 客户端「总量」列（总领地）= UserData.getLandCount；不下发则恒 0。
    pb::uint32(&mut out, 15, land_count);
    out
}

pub(crate) fn member_list_pb(data_dir: &str, gid: i32, members: &[GuildMember]) -> Vec<u8> {
    let groups = crate::game::guild_group::list(data_dir, gid);
    // uid -> (主城 wid, 领地数)。主城 wid 取 characters.txt 第 2/5/6 列
    // （uid/x/y），领地数取第 9 列 lands 的分号段数。
    let mut city_wid = std::collections::HashMap::new();
    let mut land_count = std::collections::HashMap::new();
    for line in crate::data::store::read_chars(&format!("{}/characters.txt", data_dir)).lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 6 || f[0].starts_with('#') {
            continue;
        }
        if let (Ok(uid), Ok(x), Ok(y)) = (
            f[1].parse::<u32>(),
            f[4].parse::<i32>(),
            f[5].parse::<i32>(),
        ) {
            city_wid.insert(uid, (x * 10000 + y) as u32);
        }
        if let Ok(uid) = f[1].parse::<u32>() {
            let n = f
                .get(8)
                .map(|s| s.split(';').filter(|x| !x.trim().is_empty()).count() as u32)
                .unwrap_or(0);
            land_count.insert(uid, n);
        }
    }
    let mut out = Vec::new();
    for m in members {
        let wid = city_wid.get(&m.uid).copied().unwrap_or(0);
        let n = land_count.get(&m.uid).copied().unwrap_or(0);
        let group = groups
            .iter()
            .find(|gp| gp.members.contains(&m.uid))
            .map(|gp| (gp.id, gp.name.as_str()));
        pb::message(&mut out, 1, |b| {
            b.extend_from_slice(&member_info_pb(m, wid, n, group))
        });
    }
    out
}

/// 其他公会的公开信息（100 带 guildId 时返回）：只给名字/等级/人数/州/势力/
/// 申请开关，**不带公告与内部数据**。客户端据此打开 GuildDetailMainOther；
/// 旧实现忽略 guildId 一律回自己公会，导致点别人公会会弹出自己的内部面板。
pub(crate) fn guild_overview_public_pb(g: Option<&Guild>) -> Vec<u8> {
    let mut out = Vec::new();
    pb::bool(&mut out, 1, g.is_some());
    if let Some(g) = g {
        pb::string(&mut out, 2, &g.leader_name);
        pb::uint32(&mut out, 5, g.id as u32);
        pb::string(&mut out, 6, &g.name);
        pb::uint32(&mut out, 7, g.leader_uid);
        pb::bool(&mut out, 9, g.apply_state);
        pb::uint32(&mut out, 11, g.level);
        pb::uint32(&mut out, 13, g.member_count());
        pb::uint32(&mut out, 14, g.region);
        pb::uint32(&mut out, 15, g.power);
        pb::string(&mut out, 22, &g.language);
        pb::string(&mut out, 23, "CN");
    }
    out
}

pub(crate) fn applicant_list_pb(applies: &[Apply]) -> Vec<u8> {
    let mut out = Vec::new();
    for a in applies {
        pb::message(&mut out, 1, |b| {
            pb::uint32(b, 1, a.uid);
            pb::uint32(b, 2, a.time as u32);
            pb::string(b, 3, &a.name);
            pb::uint32(b, 4, a.power);
            pb::uint32(b, 5, a.region);
            pb::bool(b, 6, true); // isNew
            pb::string(b, 7, "CN");
        });
    }
    out
}

pub(crate) fn nearby_guild_list_pb(
    guilds: &[Guild],
    my_gid: i32,
    applies: &[Apply],
    account: &str,
) -> Vec<u8> {
    let mut out = Vec::new();
    for g in guilds {
        // 列表只展示「其他公会」；自己的公会用公会主页看，不混在申请列表里。
        if g.id == my_gid {
            continue;
        }
        let applied = applies
            .iter()
            .any(|a| a.guild_id == g.id && a.account == account);
        pb::message(&mut out, 1, |b| {
            pb::uint32(b, 1, g.id as u32); // guildId
            pb::string(b, 2, &g.name);
            pb::uint32(b, 3, g.level);
            pb::uint32(b, 4, g.member_count());
            pb::uint32(b, 5, g.region);
            pb::uint32(b, 6, 100); // distance
            pb::bool(b, 7, applied); // applyed = 已申请（决定按钮是「申请」还是「取消申请」）
            pb::string(b, 8, &g.language);
        });
    }
    out
}

pub(crate) fn nearby_player_list_pb(region: u32) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, uid, power, reg) in SEED_PLAYERS {
        pb::message(&mut out, 1, |b| {
            pb::uint32(b, 1, *uid);
            pb::string(b, 2, name);
            pb::uint32(b, 3, *power);
            pb::uint32(b, 4, *reg);
            pb::uint32(b, 5, 50); // distance
            pb::bool(b, 6, false); // alreadyInvite
            pb::string(b, 7, "CN");
        });
    }
    let _ = region;
    out
}

// ---------------------------------------------------------------------------
// 对外：PB 回包（读类 cmd）
// ---------------------------------------------------------------------------

pub fn pb_reply(data_dir: &str, cmd: u32, text: &str, u: &UserView) -> Vec<u8> {
    let s = store(data_dir);
    let body = match cmd {
        100 => {
            // UNION_OVERVIEW [guildId]：0/自己公会 → 完整信息（含公告/内部）；
            // 其他公会 → 公开信息（不含公告与成员明细）。
            let want = json_int_at(text, 0).unwrap_or(0) as i32;
            let my_gid = s.my_guild_id(u);
            if want <= 0 || want == my_gid {
                let live = live_city_count(data_dir, my_gid);
                guild_overview_pb(s.my_guild_ref(u), live)
            } else {
                guild_overview_public_pb(s.guilds.iter().find(|g| g.id == want))
            }
        }
        103 => {
            // UNION_MEMBER_LIST（客户端固定发 []）：只回自己公会的成员，
            // 非成员拿不到别人的成员明细。
            let my_gid = s.my_guild_id(u);
            let members = s
                .my_guild_ref(u)
                .map(|g| g.members.clone())
                .unwrap_or_default();
            member_list_pb(data_dir, my_gid, &members)
        }
        121 | 136 | 148 => {
            // 简易/附属/简表成员列表：客户端拿的是同一套 GuildMemberInfo 字段，
            // 直接复用成员列表，避免面板空白。
            let my_gid = s.my_guild_id(u);
            let members = s
                .my_guild_ref(u)
                .map(|g| g.members.clone())
                .unwrap_or_default();
            member_list_pb(data_dir, my_gid, &members)
        }
        104 => {
            // UNION_APPLICANT_LIST：只给本公会（且是会长/副会长）的申请列表。
            let gid = s.my_guild_id(u);
            let allowed = s
                .guilds
                .iter()
                .find(|g| g.id == gid)
                .and_then(|g| g.members.iter().find(|m| m.uid == u.user_id))
                .map(|m| crate::perm::roles::may_approve_join(m.position))
                .unwrap_or(false);
            let list: Vec<Apply> = if allowed {
                s.applies
                    .iter()
                    .filter(|a| a.guild_id == gid)
                    .cloned()
                    .collect()
            } else {
                Vec::new()
            };
            applicant_list_pb(&list)
        }
        111 => nearby_guild_list_pb(&s.guilds, s.my_guild_id(u), &s.applies, &u.account),
        112 => nearby_player_list_pb(u.region), // UNION_NEARBY_PLAYER_LIST
        _ => Vec::new(),
    };
    drop(s);
    pb::snappy_compress(&body)
}

// ---------------------------------------------------------------------------
