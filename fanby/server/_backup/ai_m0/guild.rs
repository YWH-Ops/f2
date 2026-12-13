// 公会（UNION_*）与排行榜（RANK_LIST）功能。
//
// 原版协议逆向结论（见 _peek/Msg.proto、_peek/decrypted/34bcf1d60ae1/
// 71X2PB...dis GuildUtil.js、_peek/decrypted/83081600ba00/* Ranking*.js）：
//   * 公会「读」cmd（100/103/104/111/112）回包是 **protobuf**，客户端用
//     addSinglePbCallback + ProtoBufUtil.mMsg.<Message>.decode 解析；
//   * 公会「写」cmd（102/106/108/109/101/180/128...）回包是 **JSON 数组**；
//   * 排行榜 cmd 700 回包是 **JSON 数组** [type,selfRank,selfInfo,insertIdx,orderList]；
//   * GCJsonCmd 的 pb 段统一经过客户端 snappy 解压，故这里所有 pb 都要
//     snappy_compress（与战报 cmd 10 一致）。
//
// 存储：guilds.txt（每行一个公会）+ user_guild.txt（account -> guildId），
// 与 player_state.txt 同目录，避免后台重写 characters.txt 时丢数据。

use std::collections::HashMap;
use std::fs;
use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::pb;

// ---------------------------------------------------------------------------
// 数据结构
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct GuildMember {
    pub uid: u32,
    pub name: String,
    pub position: u32, // 1=会长 2=副会长 3/4/5=官员/指挥官 0=普通
    pub donate: u32,
    pub donate_weekly: u32,
    pub power: u32,
    pub region: u32,
    pub country: String,
}

#[derive(Clone, Debug)]
pub struct Guild {
    pub id: i32,
    pub name: String,
    pub leader_uid: u32,
    pub leader_name: String,
    pub level: u32,
    pub exp: u32,
    pub notice: String,
    pub region: u32,
    pub power: u32,
    pub apply_state: bool,
    pub language: String,
    pub npc_city_count: u32,
    pub members: Vec<GuildMember>,
}

impl Guild {
    fn member_count(&self) -> u32 {
        self.members.len() as u32
    }
}

// 调用方（logic）只需传这几个字段，避免 guild 模块反向依赖 UserCtx。
#[derive(Clone, Debug)]
pub struct UserView {
    pub account: String,
    pub user_id: u32,
    pub name: String,
    pub region: u32,
    pub power: u32,
}

struct GuildStore {
    data_dir: String,
    guilds: Vec<Guild>,
    my_guild: HashMap<String, i32>, // account -> guildId（0/缺 = 未加入）
}

// ---------------------------------------------------------------------------
// 种子数据：让「附近公会」「公会榜」「个人榜」「州榜」首次进入就有内容。
// 公会名/州名沿用原版中文风格（_peek/langcn_sm.dis 里 UNION_* 文案）。
// ---------------------------------------------------------------------------

const SEED_GUILDS: &[(&str, &str, u32, u32, &str, u32, u32)] = &[
    // (name, leader, leader_uid, level, notice, region, power)
    ("荣耀之师", "霸天", 90001, 8, "欢迎活跃玩家，公会战每周开启", 10, 98500),
    ("铁血军团", "战神无双", 90002, 7, "团结·奋进·荣誉", 10, 84200),
    ("星辰大海", "银河领航", 90003, 6, "休闲公会，和谐友爱", 2, 71300),
    ("龙行天下", "龙少", 90004, 5, "招贤纳士，共筑辉煌", 5, 57900),
    ("逐鹿中原", "逐风者", 90005, 4, "志在四方", 7, 43600),
    ("烽火连城", "烈焰", 90006, 3, "新公会欢迎新鲜血液", 11, 29800),
];

const SEED_PLAYERS: &[(&str, u32, u32, u32)] = &[
    // (name, uid, power, region)
    ("霸天", 90001, 46200, 10),
    ("战神无双", 90002, 43800, 10),
    ("银河领航", 90003, 39900, 2),
    ("龙少", 90004, 35200, 5),
    ("逐风者", 90005, 31100, 7),
    ("烈焰", 90006, 27500, 11),
    ("孤影", 90007, 24800, 10),
    ("清风", 90008, 21600, 3),
    ("慕雪", 90009, 18900, 10),
    ("流云", 90010, 15400, 5),
];

const REGION_NAMES: &[&str] = &[
    "司隶", "兖州", "豫州", "徐州", "青州", "凉州", "并州", "冀州", "幽州", "扬州", "荆州", "益州", "交州",
];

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

fn json_string_at(text: &str, idx: usize) -> Option<String> {
    // 只处理请求数组里的字符串元素（公会名/公告），够用即可。
    let arg = text.trim().trim_start_matches('[').trim_end_matches(']');
    let mut chars = arg.char_indices().peekable();
    let mut n = 0usize;
        while let Some((_, c)) = chars.next() {
        if c == '"' {
            let mut s = String::new();
            let mut escaped = false;
            loop {
                let (_, d) = match chars.next() {
                    Some(x) => x,
                    None => break,
                };
                if escaped {
                    s.push(d);
                    escaped = false;
                } else if d == '\\' {
                    escaped = true;
                } else if d == '"' {
                    break;
                } else {
                    s.push(d);
                }
            }
            if n == idx {
                return Some(s);
            }
            n += 1;
        }
    }
    None
}

fn json_int_at(text: &str, idx: usize) -> Option<i64> {
    let arg = text.trim().trim_start_matches('[').trim_end_matches(']');
    let mut n = 0usize;
    let mut cur = String::new();
    let flush = |cur: &mut String, n: &mut usize| -> Option<i64> {
        let t = cur.trim();
        if !t.is_empty() {
            let v = t.parse::<i64>().ok();
            cur.clear();
            *n += 1;
            v
        } else {
            cur.clear();
            None
        }
    };
    for c in arg.chars() {
        if c == '"' {
            // 跳过字符串（连同转义）
            continue;
        }
        if c == ',' {
            if let Some(v) = flush(&mut cur, &mut n) {
                if n - 1 == idx {
                    return Some(v);
                }
            }
        } else {
            cur.push(c);
        }
    }
    flush(&mut cur, &mut n).filter(|_| n - 1 == idx)
}

// ---------------------------------------------------------------------------
// 存储读写
// ---------------------------------------------------------------------------

fn guilds_path(data_dir: &str) -> String {
    format!("{data_dir}/guilds.txt")
}
fn user_guild_path(data_dir: &str) -> String {
    format!("{data_dir}/user_guild.txt")
}

fn seed_guilds() -> Vec<Guild> {
    SEED_GUILDS
        .iter()
        .enumerate()
        .map(|(i, (name, leader, uid, level, notice, region, power))| {
            let members = vec![
                GuildMember {
                    uid: *uid,
                    name: (*leader).to_string(),
                    position: 1,
                    donate: 12000,
                    donate_weekly: 2400,
                    power: *power / 3,
                    region: *region,
                    country: "CN".into(),
                },
                GuildMember {
                    uid: uid + 1000,
                    name: format!("{leader}·副手"),
                    position: 2,
                    donate: 8600,
                    donate_weekly: 1500,
                    power: *power / 5,
                    region: *region,
                    country: "CN".into(),
                },
                GuildMember {
                    uid: uid + 2000,
                    name: format!("{leader}·同伴"),
                    position: 0,
                    donate: 3200,
                    donate_weekly: 600,
                    power: *power / 8,
                    region: *region,
                    country: "CN".into(),
                },
            ];
            Guild {
                id: (i as i32) + 1,
                name: (*name).to_string(),
                leader_uid: *uid,
                leader_name: (*leader).to_string(),
                level: *level,
                exp: (*level as u32).saturating_sub(1) * 300,
                notice: (*notice).to_string(),
                region: *region,
                power: *power,
                apply_state: true,
                language: "zh".into(),
                npc_city_count: (i as u32) % 3,
                members,
            }
        })
        .collect()
}

impl GuildStore {
    fn load(data_dir: &str) -> GuildStore {
        let mut guilds = Vec::new();
        let text = fs::read_to_string(guilds_path(data_dir)).unwrap_or_default();
        for line in text.lines() {
            let l = line.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 11 {
                continue;
            }
            let id = f[0].parse().unwrap_or(0);
            let members = f
                .get(11)
                .unwrap_or(&"")
                .split(';')
                .filter_map(|m| {
                    let p: Vec<&str> = m.split(':').collect();
                    if p.len() < 7 {
                        return None;
                    }
                    Some(GuildMember {
                        uid: p[0].parse().ok()?,
                        name: p[1].to_string(),
                        position: p[2].parse().unwrap_or(0),
                        donate: p[3].parse().unwrap_or(0),
                        donate_weekly: p[4].parse().unwrap_or(0),
                        power: p[5].parse().unwrap_or(0),
                        region: p[6].parse().unwrap_or(1),
                        country: p.get(7).unwrap_or(&"CN").to_string(),
                    })
                })
                .collect();
            guilds.push(Guild {
                id,
                name: f[1].to_string(),
                leader_uid: f[2].parse().unwrap_or(0),
                leader_name: f[3].to_string(),
                level: f[4].parse().unwrap_or(1),
                exp: f[5].parse().unwrap_or(0),
                notice: f[6].to_string(),
                region: f[7].parse().unwrap_or(1),
                power: f[8].parse().unwrap_or(0),
                apply_state: f[9].trim() != "0",
                language: f[10].to_string(),
                npc_city_count: f.get(12).and_then(|v| v.parse().ok()).unwrap_or(0),
                members,
            });
        }
        if guilds.is_empty() {
            guilds = seed_guilds();
        }
        let mut my_guild = HashMap::new();
        for line in fs::read_to_string(user_guild_path(data_dir))
            .unwrap_or_default()
            .lines()
        {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() >= 2 {
                if let Ok(gid) = f[1].parse::<i32>() {
                    my_guild.insert(f[0].to_string(), gid);
                }
            }
        }
        GuildStore { data_dir: data_dir.to_string(), guilds, my_guild }
    }

    fn save(&self) {
        let mut out = String::from(
            "# id\tname\tleader_uid\tleader_name\tlevel\texp\tnotice\tregion\tpower\tapply_state\tlanguage\tmembers\tnpc_city_count\n",
        );
        for g in &self.guilds {
            let members = g
                .members
                .iter()
                .map(|m| {
                    format!(
                        "{}:{}:{}:{}:{}:{}:{}:{}",
                        m.uid, m.name, m.position, m.donate, m.donate_weekly, m.power, m.region, m.country
                    )
                })
                .collect::<Vec<_>>()
                .join(";");
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                g.id,
                g.name,
                g.leader_uid,
                g.leader_name,
                g.level,
                g.exp,
                g.notice,
                g.region,
                g.power,
                if g.apply_state { 1 } else { 0 },
                g.language,
                members,
                g.npc_city_count,
            ));
        }
        let _ = fs::write(guilds_path(&self.data_dir), out);
        let mut ug = String::from("# account\tguild_id\n");
        for (acct, gid) in &self.my_guild {
            if *gid > 0 {
                ug.push_str(&format!("{acct}\t{gid}\n"));
            }
        }
        let _ = fs::write(user_guild_path(&self.data_dir), ug);
    }

    fn my_guild_id(&self, u: &UserView) -> i32 {
        self.my_guild.get(&u.account).copied().unwrap_or(0)
    }

    fn my_guild_ref(&self, u: &UserView) -> Option<&Guild> {
        let gid = self.my_guild_id(u);
        self.guilds.iter().find(|g| g.id == gid)
    }
}

static STORE: OnceLock<Mutex<GuildStore>> = OnceLock::new();

pub fn init(data_dir: &str) {
    STORE.get_or_init(|| Mutex::new(GuildStore::load(data_dir)));
}

/// 按 guildId 取公会名（pb_user 填 AttrUser.guildName）。
pub fn guild_name_of(gid: i32) -> Option<String> {
    store().guilds.iter().find(|g| g.id == gid).map(|g| g.name.clone())
}

/// 读账号所属公会 id（登录时回填 UserCtx.guild_id）。
pub fn guild_id_of(data_dir: &str, account: &str) -> i32 {
    for line in fs::read_to_string(user_guild_path(data_dir))
        .unwrap_or_default()
        .lines()
    {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 2 && f[0] == account {
            return f[1].parse().unwrap_or(0);
        }
    }
    0
}

fn store() -> MutexGuard<'static, GuildStore> {
    STORE
        .get_or_init(|| Mutex::new(GuildStore::load("data")))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------
// PB 编码器（字段号照抄 _peek/Msg.proto）
// ---------------------------------------------------------------------------

fn guild_overview_pb(g: Option<&Guild>) -> Vec<u8> {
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
                g.npc_city_count,
            ),
            None => (
                String::new(), String::new(), 0, String::new(), String::new(),
                0, 0, 0, 0, 0, false, String::new(), 0,
            ),
        };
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

fn member_info_pb(m: &GuildMember) -> Vec<u8> {
    let mut out = Vec::new();
    pb::uint32(&mut out, 1, m.uid);
    pb::string(&mut out, 2, &m.name);
    pb::uint32(&mut out, 3, m.donate);
    pb::uint32(&mut out, 4, m.position);
    pb::bool(&mut out, 5, false); // isDemise
    pb::bool(&mut out, 6, false); // isAffiliated
    pb::uint32(&mut out, 7, 0); // wid
    pb::uint32(&mut out, 8, m.donate_weekly);
    pb::uint32(&mut out, 9, m.power); // valMight
    pb::uint32(&mut out, 10, 0); // officialWid
    pb::uint32(&mut out, 11, 0); // valHonor
    pb::uint32(&mut out, 12, 0); // userGuildGroupId
    pb::string(&mut out, 13, ""); // userGuildGroupName
    pb::string(&mut out, 14, &m.country);
    out
}

fn member_list_pb(members: &[GuildMember]) -> Vec<u8> {
    let mut out = Vec::new();
    for m in members {
        pb::message(&mut out, 1, |b| b.extend_from_slice(&member_info_pb(m)));
    }
    out
}

fn applicant_list_pb() -> Vec<u8> {
    // 假服没有真实申请者：空列表即可，客户端显示「暂无申请」。
    Vec::new()
}

fn nearby_guild_list_pb(guilds: &[Guild], my_gid: i32) -> Vec<u8> {
    let mut out = Vec::new();
    for g in guilds {
        pb::message(&mut out, 1, |b| {
            pb::uint32(b, 1, g.id as u32); // guildId
            pb::string(b, 2, &g.name);
            pb::uint32(b, 3, g.level);
            pb::uint32(b, 4, g.member_count());
            pb::uint32(b, 5, g.region);
            pb::uint32(b, 6, 100); // distance
            pb::bool(b, 7, g.id == my_gid); // applyed（自己公会标记）
            pb::string(b, 8, &g.language);
        });
    }
    out
}

fn nearby_player_list_pb(region: u32) -> Vec<u8> {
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

pub fn pb_reply(cmd: u32, u: &UserView) -> Vec<u8> {
    let s = store();
    let body = match cmd {
        100 => guild_overview_pb(s.my_guild_ref(u)), // UNION_OVERVIEW
        103 => {
            // UNION_MEMBER_LIST
            let members = s
                .my_guild_ref(u)
                .map(|g| g.members.clone())
                .unwrap_or_default();
            member_list_pb(&members)
        }
        121 | 136 | 148 => {
            // 简易/附属/简表成员列表：客户端拿的是同一套 GuildMemberInfo 字段，
            // 直接复用成员列表，避免面板空白。
            let members = s
                .my_guild_ref(u)
                .map(|g| g.members.clone())
                .unwrap_or_default();
            member_list_pb(&members)
        }
        104 => applicant_list_pb(), // UNION_APPLICANT_LIST
        111 => nearby_guild_list_pb(&s.guilds, s.my_guild_id(u)), // UNION_NEARBY_UNION_LIST
        112 => nearby_player_list_pb(u.region), // UNION_NEARBY_PLAYER_LIST
        _ => Vec::new(),
    };
    drop(s);
    pb::snappy_compress(&body)
}

// ---------------------------------------------------------------------------
// 对外：JSON 回包（写类 cmd）
// ---------------------------------------------------------------------------

pub fn json_reply(cmd: u32, text: &str, u: &UserView) -> String {
    let mut s = store();
    let reply = match cmd {
        102 => {
            // UNION_CREATE [guildName, languageCode] -> [guildId]
            let raw = json_string_at(text, 0).unwrap_or_default();
            let name = raw.trim().to_string();
            if name.chars().count() < 3 {
                "[-1]".to_string() // 公会名至少 3 字（langcn: 公会名称不能少于3个字）
            } else {
                let gid = s.guilds.iter().map(|g| g.id).max().unwrap_or(0) + 1;
                let member = GuildMember {
                    uid: u.user_id,
                    name: u.name.clone(),
                    position: 1,
                    donate: 0,
                    donate_weekly: 0,
                    power: u.power,
                    region: u.region,
                    country: "CN".into(),
                };
                s.guilds.push(Guild {
                    id: gid,
                    name: name.clone(),
                    leader_uid: u.user_id,
                    leader_name: u.name.clone(),
                    level: 1,
                    exp: 0,
                    notice: "点击输入公告内容".into(),
                    region: u.region,
                    power: u.power,
                    apply_state: true,
                    language: "zh".into(),
                    npc_city_count: 0,
                    members: vec![member],
                });
                s.my_guild.insert(u.account.clone(), gid);
                s.save();
                format!("[{gid}]")
            }
        }
        106 | 120 => {
            // UNION_APPLY / APPLY_DIRECTLY [guildId] -> [guildId]
            let gid = json_int_at(text, 0).unwrap_or(0) as i32;
            if s.guilds.iter().any(|g| g.id == gid) {
                // 假服直接加入（没有真人审核），并把玩家加成普通成员。
                if let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) {
                    if !g.members.iter().any(|m| m.uid == u.user_id) {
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
                    }
                }
                s.my_guild.insert(u.account.clone(), gid);
                s.save();
                format!("[{gid}]")
            } else {
                "[-1]".to_string()
            }
        }
        108 | 109 => {
            // UNION_DISSOLVE / UNION_QUIT -> [1]
            s.my_guild.remove(&u.account);
            s.save();
            "[1]".to_string()
        }
        101 => {
            // UNION_DONATE [isRebel,wood,stone,iron,food] -> [1]
            let gid = s.my_guild_id(u);
            if let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) {
                g.exp += 100;
                if let Some(m) = g.members.iter_mut().find(|m| m.uid == u.user_id) {
                    m.donate += 100;
                    m.donate_weekly += 100;
                }
                s.save();
            }
            "[1]".to_string()
        }
        128 => {
            // UNION_EDIT_NOTICE [notice] -> [1]
            let notice = json_string_at(text, 0).unwrap_or_default();
            let gid = s.my_guild_id(u);
            if let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) {
                g.notice = notice;
                s.save();
            }
            "[1]".to_string()
        }
        180 => {
            // UNION_LOG_GET [start, count] -> JSON 日志数组
            "[]".to_string()
        }
        114 => "[1]".to_string(), // UNION_SWITCH_APPLY_STATE
        110 => "[]".to_string(),  // UNION_OFFICIAL_LIST（用本地职位表即可）
        632 => "[]".to_string(),  // UNION_RELATIONSHIP_UNION_INFO
        // 其余公会操作：假服没有真实审核/编组/城池，统一回成功让确认框关掉，
        // 不再落进默认 {"result":0} 让客户端弹「操作失败」。
        105 | 107 | 113 | 116 | 117 | 122 | 123 | 124 | 129 | 145 | 146 | 147 => {
            "[1]".to_string() // 处理申请/取消申请/邀请/撤销邀请/踢人/任命撤职/编组改名
        }
        126 => "[0]".to_string(), // UNION_GET_REBEL_VALUE
        125 | 135 | 142 => "[]".to_string(), // 邀请列表 / 公会城池 / 编组列表
        _ => String::new(),
    };
    drop(s);
    reply
}

// ---------------------------------------------------------------------------
// 排行榜 cmd 700 -> JSON
// 请求 [offset, count, type]，type: 0=个人 1=公会 2=州
// 回包 [type, self_rank, self_info, insert_idx, order_list]
// order_list 每项 [rank0based, infoObj]（反汇编 RankingOverview.show_cell_content）
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct RankEntry {
    rank_power: u32,
    info: String, // JSON 对象
}

fn rank_info(
    uid: u32,
    union_id: u32,
    name: &str,
    power: u32,
    region: u32,
    level: u32,
    extra: &str,
) -> String {
    let name = esc(name);
    format!(
        "{{\"user_id\":{uid},\"union_id\":{union_id},\"name\":\"{name}\",\"power\":{power},\"country\":\"CN\",\"language\":\"zh\",\"region\":{region},\"level\":{level}{extra}}}"
    )
}

pub fn rank_reply(text: &str, u: &UserView, chars: &str) -> String {
    let kind = json_int_at(text, 2).unwrap_or(0) as i32;
    let mut entries: Vec<RankEntry> = Vec::new();
    // 全程只锁一次公会库：个人榜要带账号所属公会，公会榜要读公会列表。
    let s = store();
    let my_gid = s.my_guild_id(u);

    if kind == 0 {
        // 个人榜：所有存档账号 + 种子 NPC 玩家。
        for line in chars.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 8 || f[0].starts_with('#') {
                continue;
            }
            let uid = f[1].parse::<u32>().unwrap_or(0);
            let name = f[2];
            let region = f[3].parse::<u32>().unwrap_or(1);
            let level = f[7].parse::<u32>().unwrap_or(1);
            let lands = f.get(8).map(|s| s.split(';').count() as u32).unwrap_or(0);
            let power = if uid == u.user_id {
                u.power
            } else {
                500 + level * 40 + lands * 60
            };
            // 该账号若已入会，带上 union_id，客户端才能显示公会标签。
            let gid = s.my_guild.get(f[0]).copied().unwrap_or(0).max(0) as u32;
            let info = rank_info(
                uid,
                gid,
                name,
                power,
                region,
                level,
                &format!(
                    ",\"branch_city_count\":{},\"fort_count\":{},\"land_count\":{}",
                    lands / 3,
                    lands / 5,
                    lands
                ),
            );
            entries.push(RankEntry { rank_power: power, info });
        }
        for (name, uid, power, region) in SEED_PLAYERS {
            let info = rank_info(
                *uid,
                0,
                name,
                *power,
                *region,
                20,
                &format!(
                    ",\"branch_city_count\":{},\"fort_count\":{},\"land_count\":{}",
                    power / 4000,
                    power / 6000,
                    power / 800
                ),
            );
            entries.push(RankEntry { rank_power: *power, info });
        }
    } else if kind == 1 {
        // 公会榜：种子公会 + 玩家创建的公会。
        for g in s.guilds.iter() {
            let info = rank_info(
                g.leader_uid,
                g.id as u32,
                &g.name,
                g.power,
                g.region,
                g.level,
                &format!(
                    ",\"total_member\":{},\"total_npc_city\":{}",
                    g.member_count(),
                    g.npc_city_count
                ),
            );
            entries.push(RankEntry { rank_power: g.power, info });
        }
    } else {
        // 州榜：按 region 聚合各账号 + 种子玩家势力。
        let mut sums: HashMap<u32, u32> = HashMap::new();
        for line in chars.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 8 || f[0].starts_with('#') {
                continue;
            }
            let region = f[3].parse::<u32>().unwrap_or(1);
            let level = f[7].parse::<u32>().unwrap_or(1);
            let uid = f[1].parse::<u32>().unwrap_or(0);
            let p = if uid == u.user_id { u.power } else { 500 + level * 40 };
            *sums.entry(region).or_insert(0) += p;
        }
        for (_, _, power, region) in SEED_PLAYERS {
            *sums.entry(*region).or_insert(0) += power;
        }
        for (region, power) in sums {
            let name = REGION_NAMES
                .get(region.saturating_sub(1) as usize)
                .copied()
                .unwrap_or("未知州");
            let info = rank_info(0, 0, name, power, region, 1, "");
            entries.push(RankEntry { rank_power: power, info });
        }
    }

    // 按势力值降序，稳定排序（同名次按插入顺序）。
    entries.sort_by(|a, b| b.rank_power.cmp(&a.rank_power));
    let order: Vec<String> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| format!("[{},{}]", i, e.info))
        .collect();

    // 自己的名次：个人榜按 user_id，公会榜按 union_id(=自己公会)，州榜按 region。
    let self_rank = if kind == 0 {
        entries.iter().position(|e| e.info.contains(&format!("\"user_id\":{}", u.user_id)))
    } else if kind == 1 {
        if my_gid > 0 {
            entries.iter().position(|e| e.info.contains(&format!("\"union_id\":{}", my_gid)))
        } else {
            None
        }
    } else {
        None
    };
    let self_rank = self_rank.map(|v| v as i32).unwrap_or(-1);
    let self_info = if kind == 0 {
        Some(rank_info(
            u.user_id,
            my_gid.max(0) as u32,
            &u.name,
            u.power,
            u.region,
            1,
            ",\"branch_city_count\":0,\"fort_count\":0,\"land_count\":0",
        ))
    } else if kind == 1 && my_gid > 0 {
        // 公会榜的「我的排名」：回自己公会的条目，客户端直接复用同一个 cell 渲染。
        s.guilds.iter().find(|g| g.id == my_gid).map(|g| {
            rank_info(
                g.leader_uid,
                g.id as u32,
                &g.name,
                g.power,
                g.region,
                g.level,
                &format!(
                    ",\"total_member\":{},\"total_npc_city\":{}",
                    g.member_count(),
                    g.npc_city_count
                ),
            )
        })
    } else {
        None
    };
    let self_info_s = self_info.unwrap_or_else(|| "null".to_string());
    let insert_idx = entries.len() as i32;

    format!(
        "[{kind},{self_rank},{self_info_s},{insert_idx},[{}]]",
        order.join(",")
    )
}
