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

#[derive(Clone, Debug)]
pub struct Relation {
    pub target: i32,
    pub kind: u8, // 1=友好 2=敌对
    pub set_at: u64,
}

/// 待审批的入会申请（106 UNION_APPLY）。原版是「申请 → 会长/副会长审批
/// （104 列表 + 105 处理）」；旧实现直接塞进公会，导致界面上看不到「申请加入」
/// 状态，也没有申请列表。
#[derive(Clone, Debug)]
pub struct Apply {
    pub guild_id: i32,
    pub account: String,
    pub uid: u32,
    pub name: String,
    pub power: u32,
    pub region: u32,
    pub time: u64,
}

pub(crate) struct GuildStore {
    data_dir: String,
    guilds: Vec<Guild>,
    my_guild: HashMap<String, i32>, // account -> guildId（0/缺 = 未加入）
    relations: HashMap<i32, Vec<Relation>>, // guildId -> 关系列表
    applies: Vec<Apply>,             // 待审批入会申请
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

fn clean_tsv(s: &str) -> String {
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

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 解析 `[1,2,3]` 形式的一维整数数组（105 的 uid 列表/结果列表）。
fn parse_int_list(text: &str) -> Vec<i32> {
    text.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .filter_map(|p| p.trim().parse::<i32>().ok())
        .collect()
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

/// 按顶层逗号切参数（跳过字符串里的逗号、嵌套数组/对象）。
fn split_top_args(text: &str) -> Vec<String> {
    let s = text.trim();
    let s = s.strip_prefix('[').unwrap_or(s);
    let s = s.strip_suffix(']').unwrap_or(s);
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for c in s.chars() {
        if in_str {
            cur.push(c);
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                cur.push(c);
            }
            '[' | '{' => {
                depth += 1;
                cur.push(c);
            }
            ']' | '}' => {
                depth -= 1;
                cur.push(c);
            }
            ',' if depth == 0 => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

/// 第 idx 个参数当数字数组解析（139 的第二参数是勾选的成员列表）。
fn json_array_ints(text: &str, idx: usize) -> Vec<u32> {
    let Some(arg) = split_top_args(text).into_iter().nth(idx) else {
        return Vec::new();
    };
    arg.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .filter_map(|x| {
            x.trim()
                .trim_matches('"')
                .parse::<u32>()
                .ok()
        })
        .collect()
}


// ---------------------------------------------------------------------------
// 子模块（S22 拆分，切点落在原文件的分节注释上）
// ---------------------------------------------------------------------------

mod store;
mod proto;
mod json;
mod rank;
mod relations;
mod members;

pub(crate) use store::*;
pub(crate) use proto::*;
pub(crate) use json::*;
pub(crate) use rank::*;
pub(crate) use relations::*;
pub(crate) use members::*;
