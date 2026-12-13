// ---------------------------------------------------------------------------
// 地块定义：每块野地的等级 / 资源类型 / 资源产量 / 守军强度。
//
// 全部与客户端自己的本地配置同源，避免「服务端算一套、客户端显示另一套」：
//   * TerrainResourceData.js  —— 1,565,001 字符的地形等级串，(x,y) 取
//     substring((x-1)*1251+(y-1), +1)，按 a..z A..H 映射到 34 个等级码。
//     已导出为 data/terrain_resource.txt，用 include_str! 编进二进制。
//   * ResourceData.resourceLevel —— 等级码表（91,92,93,94,81..,11,12），
//     取不到时兜底 11。
//   * DB_res_output.js —— [等级码] -> "resType,value;..." 每小时产量。
//     resType 1=木材 2=石料 3=金属 4=食物（langcn land_res_type_name_1..4）。
//   * ConfigData.NPC_RECRUIT_REDIF_MAX = [100]*5 —— 守军/民兵上限（cmd 21
//     下发的 [11] 必须与客户端本地这个常量一致，否则 MapSelect_Top
//     refreshMilitia 的「当前/上限」分母对不上）。
//     注意别把 ConfigData.NPC_FORT_TYPE_RECRUIT = [2000]*5 当成上限：
//     那是「该 param 值算堡垒招兵」的类型判定区间，不是兵力上限。
//
// 等级码十位是土地等级（1..9），个位对应主资源类型。守军兵力、守军武将、
// 战报 defend* 都由同一份 land_def() 派生，因此「点地块看到的守军」与
// 「打完之后的战报守军」永远一致。
//
// data/land_overrides.txt 允许按 wid 显式覆盖等级码：假服下发的地块编号是
// 自造的，客户端地图上那块地显示的种类未必与地形串在此坐标的字符一致。
// 玩家说「这块是 7 级石头地」时，把 wid=72 写进去即可让加成与所见一致。
// ---------------------------------------------------------------------------

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

// 地块覆盖表按数据目录隔离：多区服同进程时，各服读自己的
// data_dir/land_overrides.txt。当前目录用「线程本地」传递：一个游戏连接
// 线程 / 一个 AI tick 线程只服务一个区服，UserCtx::load 时设置即可，
// 不必给每个 land_def() 调用点加参数。
// 全局 DATA_DIR 只作兜底（main 启动参数、单测与隔离实例）。
static DATA_DIR: OnceLock<String> = OnceLock::new();

thread_local! {
    static CUR_DIR: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn set_data_dir(dir: &str) {
    let _ = DATA_DIR.set(dir.to_string());
}

/// 当前线程所属的区服数据目录（未被 UserCtx::load / AI tick 设置时回落到
/// main 的 --data-dir）。
pub fn cur_data_dir() -> String {
    if let Some(d) = CUR_DIR.with(|c| c.borrow().clone()) {
        return d;
    }
    DATA_DIR.get().cloned().unwrap_or_else(|| "data".to_string())
}

/// 由 UserCtx::load / AI tick 在每个动作前调用，保证后续 land_def 读到本服
/// 自己的覆盖表。
pub fn set_cur_data_dir(dir: &str) {
    CUR_DIR.with(|c| *c.borrow_mut() = Some(dir.to_string()));
}

/// wid -> 等级码。文件是运行时读取的，改完重启服务即生效，无需重新编译。
fn overrides() -> &'static HashMap<i32, i32> {
    static OVR: OnceLock<Mutex<HashMap<String, &'static HashMap<i32, i32>>>> = OnceLock::new();
    let dir = cur_data_dir();
    let map = OVR.get_or_init(|| Mutex::new(HashMap::new()));
    let mut m = map.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(h) = m.get(&dir) {
        return h;
    }
    let mut loaded = HashMap::new();
    let path = format!("{dir}/land_overrides.txt");
    if let Ok(txt) = std::fs::read_to_string(&path) {
        for line in txt.lines() {
            let body = line.split('#').next().unwrap_or("").trim();
            if body.is_empty() {
                continue;
            }
            if let Some((a, b)) = body.split_once('=') {
                if let (Ok(w), Ok(c)) = (a.trim().parse::<i32>(), b.trim().parse::<i32>()) {
                    loaded.insert(w, c);
                }
            }
        }
    }
    let leaked: &'static HashMap<i32, i32> = Box::leak(Box::new(loaded));
    m.insert(dir, leaked);
    leaked
}

// ResourceData.resourceLevel 的 34 个等级码，与 CODE_CHARS 一一对应。
const LEVEL_CODES: [i32; 34] = [
    91, 92, 93, 94, 81, 82, 83, 84, 71, 72, 73, 74, 61, 62, 63, 64, 51, 52,
    53, 54, 41, 42, 43, 44, 31, 32, 33, 34, 22, 23, 24, 25, 11, 12,
];
const CODE_CHARS: &[u8; 34] = b"abcdefghijklmnopqrstuvwxyzABCDEFGH";

// 编译期内置：隔离实例 / 正式服 cwd 不同也不会找不到数据文件。
static TERRAIN: &str = include_str!("../../data/terrain_resource.txt");

// 特殊地形（水面 / 山体）判定数据，同样来自客户端内嵌表：
//   * TerrainAllData.js  —— 1,565,001 字符的地形串，(x,y) 取
//     substring((x-1)*1251+(y-1), +1)。字符按 TerrainConfig.returnTerrain
//     映射（Z→10 [→13 \→59 ]→34 ^→26），isWater = t==3 || t/10==4 || t/10==1。
//   * TerrainDecoData.js —— 同尺寸装饰串，DecoData.decoType 映射（Z→10 [→13
//     \→59 ]→34），isMountain = t/10==1。
// 客户端 MapSelect_Title_Special 用 isWater/isMountain 决定地块标题显示
// 「特殊地形，不可占领」——这些格子不能被玩家或 AI 占领。服务端以前只看
// terrain_resource（资源等级串），没有这一层，导致 AI/玩家能把山水地当普通
// 资源地占下来。已导出为 data/terrain_all.bin / terrain_deco.bin。
static TERRAIN_ALL: &[u8] = include_bytes!("../../data/terrain_all.bin");
static TERRAIN_DECO: &[u8] = include_bytes!("../../data/terrain_deco.bin");

fn terrain_index(x: i32, y: i32) -> Option<usize> {
    if x < 1 || y < 1 {
        return None;
    }
    let idx = (x - 1) as i64 * 1251 + (y - 1) as i64;
    if idx < 0 || idx as usize >= TERRAIN_ALL.len() {
        return None;
    }
    Some(idx as usize)
}

fn terrain_char(v: u8) -> i32 {
    match v {
        90 => 10, // 'Z'
        91 => 13, // '['
        92 => 59, // '\'
        93 => 34, // ']'
        94 => 26, // '^'
        _ => v as i32,
    }
}

fn deco_char(v: u8) -> i32 {
    match v {
        90 => 10,
        91 => 13,
        92 => 59,
        93 => 34,
        _ => v as i32,
    }
}

/// 客户端 TerrainConfig.isWater(x, y)。
pub fn is_water(x: i32, y: i32) -> bool {
    let Some(i) = terrain_index(x, y) else {
        return false;
    };
    let t = terrain_char(TERRAIN_ALL[i]);
    t == 3 || t / 10 == 4 || t / 10 == 1
}

/// 客户端 DecoData.isMountain(x, y)。
pub fn is_mountain(x: i32, y: i32) -> bool {
    let Some(i) = terrain_index(x, y) else {
        return false;
    };
    deco_char(TERRAIN_DECO[i]) / 10 == 1
}

/// 特殊地形（水面 / 山体）：客户端标题写「特殊地形，不可占领」，玩家与 AI
/// 都不应占领。wid <= 0 / 越界一律视为普通地（不误伤）。
pub fn is_special(wid: i32) -> bool {
    if wid <= 0 {
        return false;
    }
    let (x, y) = (wid / 10000, wid % 10000);
    is_water(x, y) || is_mountain(x, y)
}

/// 客户端 ResourceData.resourceLevel(x, y) 的等价实现。
pub fn resource_code(x: i32, y: i32) -> i32 {
    if x < 1 || y < 1 {
        return 11;
    }
    let idx = (x - 1) as i64 * 1251 + (y - 1) as i64;
    let t = TERRAIN.as_bytes();
    if idx < 0 || idx as usize >= t.len() {
        return 11;
    }
    let c = t[idx as usize];
    for (i, ch) in CODE_CHARS.iter().enumerate() {
        if *ch == c {
            return LEVEL_CODES[i];
        }
    }
    11
}

/// wid = x*10000 + y（与 2008 领地行、characters.txt lands 列一致）。
/// land_overrides.txt 里的显式覆盖优先于地形串。
pub fn wid_code(wid: i32) -> i32 {
    if wid <= 0 {
        return 11;
    }
    if let Some(&code) = overrides().get(&wid) {
        return code;
    }
    resource_code(wid / 10000, wid % 10000)
}

/// DB_res_output[code].res_output：[(resType, 每小时产量)]。
/// resType 1=wood 2=stone 3=iron 4=food。
pub fn res_output(code: i32) -> &'static [(i32, i32)] {
    match code {
        11 => &[(1, 45), (3, 45), (2, 45)],
        12 => &[(1, 35), (3, 35), (2, 35)],
        21 => &[(1, 75), (3, 75), (2, 75)],
        22 => &[(1, 90), (4, 115)],
        23 => &[(2, 115), (4, 115)],
        24 => &[(3, 90), (4, 115)],
        25 => &[(4, 270)],
        31 => &[(1, 240)],
        32 => &[(2, 280)],
        33 => &[(3, 240)],
        34 | 35 => &[(4, 350)],
        41 => &[(1, 420)],
        42 => &[(2, 450)],
        43 => &[(3, 420)],
        44 => &[(4, 580)],
        51 => &[(1, 1200)],
        52 => &[(2, 1200)],
        53 => &[(3, 1200)],
        54 => &[(4, 1350)],
        61 => &[(1, 1400)],
        62 => &[(2, 1400)],
        63 => &[(3, 1400)],
        64 => &[(4, 1550)],
        71 => &[(1, 1600)],
        72 => &[(2, 1600)],
        73 => &[(3, 1600)],
        74 => &[(4, 1750)],
        81 => &[(1, 1800)],
        82 => &[(2, 1800)],
        83 => &[(3, 1800)],
        84 => &[(4, 1900)],
        91 => &[(1, 2000)],
        92 => &[(2, 2000)],
        93 => &[(3, 2000)],
        94 => &[(4, 2000)],
        _ => &[],
    }
}

fn res_label(t: i32) -> &'static str {
    match t {
        1 => "木材地",
        2 => "石料地",
        3 => "铁矿地",
        4 => "粮田",
        _ => "荒地",
    }
}

// 守军每卡兵力，按地等级，直接取自原版 DB_team_hero.troops（difficulty=1..9）。
// 每队总兵力 = 该值 × 队伍卡数（1~3）；多军地块（Lv6-9）为 2 支军队之和。
pub const GARRISON_HP_PER_CARD: [i32; 9] =
    [100, 300, 900, 2500, 3000, 5500, 7000, 8500, 10000];

// 每块地的守军军队数，按地等级索引。提取自客户端内嵌 DB_army_count.js
// （_peek/decrypted/b37babebb7d4/11691243…，npc_army_type 1..9 的 count；
// 资源野地按 floor(resourceLevel/10) 取级，NPC 城按 param 走 21+ 分支，
// 本服资源地不涉及）。客户端 LandUtil.getLandCfgDefenderArmyCount 用它
// 拼出地块详情「守军强度 Lv.X xN」的 N —— 服务端每块地部署的军队数必须
// 与之一致，否则面板承诺 x2、开打却只有 1 队。
pub const GARRISON_ARMY_COUNT: [i32; 9] = [1, 1, 1, 1, 1, 2, 2, 2, 2];

/// 城池**主力守军**队数，按城等级（Lv1..10）索引。取自客户端
/// DB_army_count[param].count（param 走城池分支，与野地的 npc_army_type 不同）：
/// Lv1/2 据点 2 队，Lv3..10 = 4/8/12/16/18/20/45/60。面板「守军强度」
/// 显示的就是这个队数（MiniMap 用 count/count，如 Lv9 城 45/45），
/// 不是兵力。城防守军（城墙常驻守军）不在此列，它每波都在、直到耐久拆完。
pub const CITY_MAIN_TEAMS: [i32; 10] = [2, 2, 4, 8, 12, 16, 18, 20, 45, 60];

// 每支守军军队里的英雄卡数，按地等级索引。取自客户端 DB_team(modelid=1)
// 每个 difficulty 队伍的非空槽位数（实测 1,2,2,2,3,3,3,3,3）；配合
// GARRISON_HP_PER_CARD，本级守军总兵力 = 卡数 × 每卡兵力 =
// 100 / 600 / 1800 / 5000 / 9000 / 16500 / 21000 / 25500 / 30000，
// 与 DB_team_hero 的 troops 合计完全一致（Lv2 就是 600，不是 900）。
pub const GARRISON_CARDS_PER_TEAM: [i32; 9] = [1, 2, 2, 2, 3, 3, 3, 3, 3];

// 守军队伍池：原版 DB_army_team（6495X66…）+ DB_hero_index（3206085…）
// 客户端内嵌表，modelid=1 普通野守军。GARRISON_TEAMS[地等级-1] = 该级队伍池，
// 每支队伍 = [前, 中, 后]，槽位 = (heroid, level, star, hero_type)，空槽 (0,0,0,0)。
pub const GARRISON_TEAMS: &[&[[(i32, i32, i32, i32); 3]]] = &[
    // ---- Lv1（8 支队伍）----
    &[
        [(100178,2,0,3), (0,0,0,0), (0,0,0,0)], // teamid 11001
        [(100179,2,0,2), (0,0,0,0), (0,0,0,0)], // teamid 11002
        [(100180,2,0,1), (0,0,0,0), (0,0,0,0)], // teamid 11003
        [(100189,2,0,3), (0,0,0,0), (0,0,0,0)], // teamid 11004
        [(100190,2,0,2), (0,0,0,0), (0,0,0,0)], // teamid 11005
        [(100280,2,1,2), (0,0,0,0), (0,0,0,0)], // teamid 11006
        [(100288,2,1,3), (0,0,0,0), (0,0,0,0)], // teamid 11007
        [(100370,2,1,1), (0,0,0,0), (0,0,0,0)], // teamid 11008
    ],
    // ---- Lv2（7 支队伍）----
    &[
        [(100102,5,2,2), (100288,5,1,3), (0,0,0,0)], // teamid 12001
        [(100269,5,2,1), (100187,5,1,2), (0,0,0,0)], // teamid 12002
        [(100165,5,2,2), (100108,5,1,3), (0,0,0,0)], // teamid 12003
        [(100126,5,2,2), (100213,5,1,3), (0,0,0,0)], // teamid 12004
        [(100160,5,2,2), (100108,5,1,3), (0,0,0,0)], // teamid 12005
        [(100106,5,2,1), (100371,5,1,2), (0,0,0,0)], // teamid 12006
        [(100160,5,2,2), (100108,5,1,3), (0,0,0,0)], // teamid 12007
    ],
    // ---- Lv3（8 支队伍）----
    &[
        [(100124,8,2,2), (100151,8,2,3), (0,0,0,0)], // teamid 13001
        [(100125,8,2,2), (100184,8,2,3), (0,0,0,0)], // teamid 13002
        [(100102,8,2,2), (100184,8,2,3), (0,0,0,0)], // teamid 13003
        [(100209,8,2,1), (100338,8,2,3), (0,0,0,0)], // teamid 13004
        [(100279,8,2,1), (100285,8,2,2), (0,0,0,0)], // teamid 13005
        [(100146,8,2,2), (100143,8,2,3), (0,0,0,0)], // teamid 13006
        [(100106,8,2,1), (100102,8,2,2), (0,0,0,0)], // teamid 13007
        [(100232,8,2,1), (100201,8,2,3), (0,0,0,0)], // teamid 13008
    ],
    // ---- Lv4（7 支队伍）----
    &[
        [(100209,15,2,1), (100056,15,2,1), (0,0,0,0)], // teamid 14001
        [(100287,15,2,1), (100113,15,2,1), (0,0,0,0)], // teamid 14002
        [(100124,15,2,2), (100126,15,2,2), (0,0,0,0)], // teamid 14003
        [(100151,15,2,3), (100143,15,2,3), (0,0,0,0)], // teamid 14004
        [(100121,15,2,1), (100056,15,2,1), (0,0,0,0)], // teamid 14005
        [(100114,15,2,3), (100104,15,2,3), (0,0,0,0)], // teamid 14006
        [(100132,15,2,2), (100138,15,2,2), (0,0,0,0)], // teamid 14007
    ],
    // ---- Lv5（12 支队伍）----
    &[
        [(100269,20,2,1), (100102,20,2,2), (100147,20,2,3)], // teamid 15001
        [(100165,20,2,2), (100127,20,2,3), (100285,20,2,2)], // teamid 15002
        [(100217,20,2,1), (100165,20,2,2), (100166,20,2,3)], // teamid 15003
        [(100127,20,2,3), (100368,20,2,1), (100114,20,2,3)], // teamid 15004
        [(100164,20,2,1), (100136,20,2,3), (100133,20,2,2)], // teamid 15005
        [(100396,20,2,2), (100228,20,2,3), (100143,20,2,3)], // teamid 15006
        [(100122,20,2,1), (100132,20,2,2), (100099,20,2,3)], // teamid 15007
        [(100107,20,2,1), (100106,20,2,1), (100098,20,2,3)], // teamid 15008
        [(100154,20,2,2), (100186,20,2,1), (100132,20,2,2)], // teamid 15009
        [(100127,20,2,3), (100368,20,2,1), (100114,20,2,3)], // teamid 15010
        [(100231,20,2,2), (100114,20,2,3), (100117,20,2,3)], // teamid 15011
        [(100204,20,2,1), (100141,20,2,1), (100255,20,2,3)], // teamid 15012
    ],
    // ---- Lv6（9 支队伍）----
    &[
        [(100051,28,3,2), (100109,28,2,1), (100054,28,2,2)], // teamid 16001
        [(100062,28,3,3), (100146,28,2,2), (100361,28,2,3)], // teamid 16002
        [(100130,28,3,1), (100073,28,2,2), (100111,28,2,2)], // teamid 16003
        [(100059,28,3,2), (100102,28,2,2), (100097,28,2,1)], // teamid 16004
        [(100044,28,3,2), (100138,28,2,2), (100256,28,2,3)], // teamid 16005
        [(100055,28,3,2), (100269,28,2,1), (100338,28,2,3)], // teamid 16006
        [(100123,28,3,2), (100113,28,2,1), (100119,28,2,2)], // teamid 16007
        [(100040,28,3,1), (100114,28,2,3), (100099,28,2,3)], // teamid 16008
        [(100157,28,3,1), (100127,28,2,3), (100152,28,2,2)], // teamid 16009
    ],
    // ---- Lv7（7 支队伍）----
    &[
        [(100064,36,3,1), (100109,36,2,1), (100068,36,3,2)], // teamid 17001
        [(100145,36,3,1), (100146,36,2,2), (100079,36,3,3)], // teamid 17002
        [(100145,36,3,1), (100146,36,2,2), (100079,36,3,3)], // teamid 17003
        [(100047,36,3,3), (100379,36,3,2), (100117,36,2,3)], // teamid 17004
        [(100163,36,3,1), (100150,36,3,2), (100228,36,2,3)], // teamid 17005
        [(100123,36,3,2), (100054,36,2,2), (100066,36,3,2)], // teamid 17006
        [(100148,36,3,3), (100138,36,2,2), (100085,36,3,3)], // teamid 17007
    ],
    // ---- Lv8（3 支队伍）----
    &[
        [(100145,42,3,1), (100358,42,4,1), (100118,42,2,2)], // teamid 18001
        [(100016,42,4,2), (100157,42,3,1), (100246,42,2,2)], // teamid 18002
        [(100095,42,3,1), (100279,42,2,1), (100026,42,4,3)], // teamid 18003
    ],
    // ---- Lv9（8 支队伍）----
    &[
        [(100030,45,4,1), (100139,45,3,3), (100157,45,3,1)], // teamid 19001
        [(100101,45,4,1), (100426,45,3,1), (100067,45,3,3)], // teamid 19002
        [(100134,45,3,1), (100052,45,3,3), (100026,45,4,3)], // teamid 19003
        [(100016,45,4,2), (100040,45,3,1), (100066,45,3,2)], // teamid 19004
        [(100092,45,3,2), (100163,45,3,1), (100007,45,4,3)], // teamid 19005
        [(100092,45,3,2), (100163,45,3,1), (100007,45,4,3)], // teamid 19006
        [(100017,45,4,2), (100046,45,3,3), (100067,45,3,3)], // teamid 19008
        [(100021,45,4,2), (100129,45,3,1), (100021,45,4,2)], // teamid 19009
    ],
];

// 与 GARRISON_TEAMS 逐项对应的原版 DB_team.teamid（modelid=1 普通野守军）。
// 战斗模拟器用它查 DB_team -> DB_team_hero，拿到原版成品攻防/兵力/技能；
// 展示侧的 GARRISON_TEAMS 只保留卡面四元组，二者下标必须严格一一对应。
pub const GARRISON_TEAM_IDS: &[&[i32]] = &[
    &[11001, 11002, 11003, 11004, 11005, 11006, 11007, 11008],
    &[12001, 12002, 12003, 12004, 12005, 12006, 12007],
    &[13001, 13002, 13003, 13004, 13005, 13006, 13007, 13008],
    &[14001, 14002, 14003, 14004, 14005, 14006, 14007],
    &[15001, 15002, 15003, 15004, 15005, 15006, 15007, 15008, 15009, 15010, 15011, 15012],
    &[16001, 16002, 16003, 16004, 16005, 16006, 16007, 16008, 16009],
    &[17001, 17002, 17003, 17004, 17005, 17006, 17007],
    &[18001, 18002, 18003],
    &[19001, 19002, 19003, 19004, 19005, 19006, 19008, 19009],
];

/// 客户端 ConfigData.NPC_RECRUIT_REDIF_MAX[0]：民兵/守军上限 = 100。
/// MapSelect_Top.refreshMilitia 用本地这个常量作 "当前/上限" 的分母，
/// 服务端 cmd21 的守军上限必须跟它一致，否则两处显示对不上。
pub const GARRISON_MAX: i32 = 100;

#[allow(dead_code)] // 表/协议保留字段：解析时填充，当前链路不读；删掉会丢原始数据
#[derive(Clone)]
pub struct LandDef {
    pub code: i32,
    /// 土地等级 1..9（等级码十位）。
    pub level: i32,
    /// 主资源类型 1..4。
    pub res_type: i32,
    /// 该地块每小时各项资源加成，如 "铁矿+1600 粮田+1750"。
    pub res_text: String,
    /// 守军总兵力（每卡兵力 × 全部军队卡数之和）：
    /// Lv1 100 … Lv5 9000；Lv6-9 双军 Lv6 33000 … Lv9 60000。
    pub garrison_hp: i32,
    pub garrison_level: i32,
    pub garrison_hero: i32,
    /// 守军首卡「星级」原始值 = `DB_hero.quality`（0 起始，队伍池第 3 列）。
    /// **不是卡面星位数**：客户端 `HeroCard.resetBaseInfo` 画的是 quality+1
    /// 个星位（封顶 5）。原版守军名不含星级，见 `garrison_name`。战报
    /// defendAdvance 取的是战斗快照 rec.def[].advance（见 defender_cards），
    /// 不用这个字段。
    pub garrison_star: i32,
    /// 守军首卡兵种 1/2/3（队伍池第 4 列），含义同上。
    pub garrison_type: i32,
    /// 首支守军军队的 3 槽 (heroid, level, star, hero_type)，空槽全 0。
    /// 取自 GARRISON_TEAMS 选中队伍；garrison_hero/level/star/type 是首卡
    /// 的快捷方式（列表/地块详情只展示首卡）。多军地块的第二支见
    /// garrison_armies[1]。
    pub garrison_cards: [(i32, i32, i32, i32); 3],
    /// 守军军队数（客户端 DB_army_count[level].count）：Lv1-5 1 支、Lv6-9 2 支。
    pub army_count: i32,
    /// 该地块部署的全部守军军队（army_count 支，每支 = 3 槽卡）。
    /// 从 GARRISON_TEAMS 池按 wid 起始索引连取 army_count 支（确定性，
    /// 同 wid 稳定）；战斗逐波各打一支，见 logic.rs defender_cards(wid, wave)。
    pub garrison_armies: Vec<[(i32, i32, i32, i32); 3]>,
    /// 与 garrison_armies 逐波对应的原版 DB_team.teamid，战斗模拟器据此
    /// 读取 DB_team_hero 的成品攻防/兵力/技能（不是服务端自造数值）。
    pub garrison_team_ids: Vec<i32>,
    /// 当前守军/民兵数，上限 ConfigData.NPC_RECRUIT_REDIF_MAX=100。
    pub garrison_count: i32,
    /// 战报 widName / Tb_world_city.name。
    pub name: String,
    /// 战报 defendName / 地块详情 defend_name：原版本地化文本「守军」。
    pub garrison_name: String,
}

pub fn land_def(wid: i32) -> LandDef {
    let code = wid_code(wid);
    let level = (code / 10).clamp(1, 9);
    let outputs = res_output(code);
    let res_type = outputs.first().map(|(t, _)| *t).unwrap_or((code % 10).clamp(1, 4));
    let res_text = outputs
        .iter()
        .map(|(t, v)| format!("{}+{}", res_label(*t), v))
        .collect::<Vec<_>>()
        .join(" ");
    // 守军军队数 = 客户端 DB_army_count[level].count（Lv1-5 1 支、Lv6-9 2 支，
    // 即面板「守军强度 Lv.X xN」的 N）。从 GARRISON_TEAMS 池按 wid 起始索引
    // 依次取 N 支，**跳过与上一支编成相同的队伍**：池内存在同构队（如 Lv7
    // 17002 与 17003 编成全同），不跳过会让多军地块的两支军队一模一样，
    // 违背「不同类型卡牌」的设计。同 wid 稳定、相邻 wid 错开。
    let idx = ((level - 1) as usize).min(GARRISON_TEAMS.len() - 1);
    let teams = GARRISON_TEAMS[idx];
    let team_ids = GARRISON_TEAM_IDS[idx.min(GARRISON_TEAM_IDS.len() - 1)];
    let n_army = GARRISON_ARMY_COUNT[((level - 1) as usize).min(GARRISON_ARMY_COUNT.len() - 1)]
        .max(1) as usize;
    let start = (wid.unsigned_abs() as usize) % teams.len();
    let mut armies: Vec<[(i32, i32, i32, i32); 3]> = Vec::with_capacity(n_army);
    let mut selected_ids: Vec<i32> = Vec::with_capacity(n_army);
    let mut last: Option<[(i32, i32, i32, i32); 3]> = None;
    for k in 0..n_army * teams.len() {
        let pos = (start + k) % teams.len();
        let t = teams[pos];
        let team = [t[0], t[1], t[2]];
        if last.map_or(true, |l| l != team) {
            armies.push(team);
            selected_ids.push(team_ids.get(pos).copied().unwrap_or(0));
            last = Some(team);
            if armies.len() == n_army {
                break;
            }
        }
    }
    let cards = armies[0];
    let first = cards.iter().find(|c| c.0 > 0).copied().unwrap_or((0, 0, 0, 0));
    let (ghero, gstar, gtype) = (first.0, first.2, first.3);
    // 总兵力 = 每卡兵力 × 全部军队卡数之和（Lv7 2 军 × 3 卡 × 7000 = 42000）。
    // 三处（地块详情 cmd21、战报、Tb_sys_world_res）都读同一份 land_def。
    let per = GARRISON_HP_PER_CARD[((level - 1) as usize).min(GARRISON_HP_PER_CARD.len() - 1)];
    let n = armies
        .iter()
        .map(|a| a.iter().filter(|c| c.0 > 0).count())
        .sum::<usize>() as i32;
    let garrison = per * n;
    LandDef {
        code,
        level,
        res_type,
        res_text,
        garrison_hp: garrison,
        garrison_level: glevel(&cards),
        garrison_hero: ghero,
        garrison_star: gstar,
        garrison_type: gtype,
        garrison_cards: cards,
        army_count: n_army as i32,
        garrison_armies: armies,
        garrison_team_ids: selected_ids,
        garrison_count: garrison,
        name: format!("Lv.{} {}", level, res_label(res_type)),
        // 原版 NPC 守军名就是 Language_cn.js 的 shoujun="守军"（英文
        // "Defender"）：ReportItem 在 npc!=0 且 defendName 为空时也用这个
        // key 兜底。原版不把星级写进名字——星级由 HeroCard 按
        // DB_hero.quality+1 画在卡面上，强度档位靠等级和兵力区分。
        // 之前自造的「N星荒野守军」已还原，星级数值本身仍按原版表。
        garrison_name: "守军".to_string(),
    }
}

/// land_def 的数据目录（main() 里 set_data_dir 注入）。exercise.rs 的静态表
/// 按同一目录定位 data/exercise_db.txt，隔离自测实例夹具自动隔离。
pub fn data_dir() -> String {
    cur_data_dir()
}

/// 训练战报守军名：与 land_def.garrison_name 同源（原版 shoujun="守军"），
/// 但不依赖具体 wid（训练格不是野外 wid）。
pub fn garrison_display_name() -> String {
    "守军".to_string()
}

/// 守军展示等级取首卡等级（缺首卡时退回地等级）。
fn glevel(cards: &[(i32, i32, i32, i32); 3]) -> i32 {
    cards.iter().find(|c| c.0 > 0).map(|c| c.1).unwrap_or(0)
}

/// 所有已占领地块的资源加成汇总，顺序 [wood, stone, iron, food]。
/// 对应 AttrUserRes.<R>FieldAdd（HumanForcesRes 明细面板 label_1「领地产量」）。
pub fn field_add(lands: &[(i32, u32, u32)]) -> [i32; 4] {
    let mut out = [0i32; 4];
    for (wid, _, _) in lands {
        for (t, v) in res_output(wid_code(*wid)) {
            if (1..=4).contains(t) {
                out[(*t - 1) as usize] += *v;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 特殊地形（水面/山体）判定必须与客户端 TerrainConfig.isWater /
    /// DecoData.isMountain 一致：119,921 是山体（用户截图里 AI 占错的那块），
    /// 149,915 是普通资源地。
    #[test]
    fn special_terrain_matches_client_flags() {
        assert!(is_mountain(119, 921));
        assert!(!is_water(119, 921));
        assert!(is_special(1190921));
        assert!(is_special(1190922));
        assert!(is_special(1710944));
        assert!(is_special(1710945));
        assert!(!is_special(1490915));
        assert!(!is_special(0));
    }

    /// 守军：每卡兵力 = GARRISON_HP_PER_CARD[地等级]，总兵力 = 每卡 × 全部
    /// 军队卡数之和，且军队数/卡牌来自该等级队伍池（不再 3 张同卡、不再
    /// 均分碎数）。Lv6-9 按 DB_army_count 部署 2 支军队。
    #[test]
    fn garrison_uses_team_pool_and_per_card_hp() {
        // 覆盖 9 个等级：用 wid 让 wid_code 落在各等级（地形串 x=1..9, y=1）。
        let mut seen_levels = vec![];
        for wid in 10001..10001 + 200000 {
            let d = land_def(wid);
            let per = GARRISON_HP_PER_CARD[((d.level - 1) as usize).min(8)];
            let want_armies =
                GARRISON_ARMY_COUNT[((d.level - 1) as usize).min(8)].max(1) as usize;
            assert_eq!(d.garrison_armies.len(), want_armies, "wid={wid} 军队数");
            let n: i32 = d
                .garrison_armies
                .iter()
                .map(|a| a.iter().filter(|c| c.0 > 0).count() as i32)
                .sum();
            assert!(n >= 1 && n <= 6, "wid={wid} 总卡数 {n} 越界");
            assert_eq!(d.garrison_hp, per * n, "wid={wid} 总兵力应=每卡×全部军队卡数");
            assert_eq!(d.garrison_count, d.garrison_hp);
            // 多军地块（Lv6-9，2 支）两支军队必须编成不同：跳过池内同构队。
            if d.army_count > 1 {
                assert!(
                    d.garrison_armies[0] != d.garrison_armies[1],
                    "wid={wid} 两支守军军队编成相同"
                );
            }
            assert!(d
                .garrison_armies
                .iter()
                .flat_map(|a| a.iter())
                .all(|c| c.0 == 0 || c.1 > 0));
            if !seen_levels.contains(&d.level) {
                seen_levels.push(d.level);
            }
        }
        seen_levels.sort();
        assert_eq!(seen_levels, (1..=9).collect::<Vec<_>>(), "应覆盖 1..9 级");
    }

    /// 同一 wid 结果稳定；同一等级不同 wid 应能选到不同队伍（池非单元素）。
    #[test]
    fn garrison_team_selection_stable_and_varied() {
        let a = land_def(1460919);
        let b = land_def(1460919);
        assert_eq!(a.garrison_cards, b.garrison_cards);
        let mut sigs = std::collections::HashSet::new();
        for wid in 10001..10001 + 5000 {
            let d = land_def(wid);
            if d.level == 5 {
                sigs.insert(d.garrison_cards);
            }
        }
        assert!(sigs.len() > 1, "Lv5 池内应有多支队伍，实际 {}", sigs.len());
    }

    /// 守军期望兵力表（队伍池 / 每队卡数 / 每卡兵力 / 守军等级 / 卡池大小）：
    /// 地等级 -> (队伍池大小, 每队卡数, 每卡兵力, 首卡等级)。
    /// 每卡兵力取自原版 DB_team_hero.troops；满编总兵力见 TOTAL_HP。
    #[test]
    fn per_level_garrison_matches_expected_table() {
        const EXPECT: [(i32, i32, i32, i32); 9] = [
            (8, 1, 100, 2),    // Lv1
            (7, 2, 300, 5),    // Lv2
            (8, 2, 900, 8),    // Lv3
            (7, 2, 2500, 15),  // Lv4
            (12, 3, 3000, 20), // Lv5
            (9, 3, 5500, 28),  // Lv6
            (7, 3, 7000, 36),  // Lv7
            (3, 3, 8500, 42),  // Lv8
            (8, 3, 10000, 45), // Lv9
        ];
        // 卡池大小 = 该等级队伍池中去重武将卡数（同一张卡可复用于多支队伍）。
        const POOL_SIZE: [i32; 9] = [8, 11, 14, 13, 29, 27, 18, 9, 19];
        // 每块地部署的守军军队数（客户端 DB_army_count[level].count）：
        // Lv1-5 1 支、Lv6-9 2 支 —— 地块详情「守军强度 Lv.X xN」的 N。
        const ARMY_N: [i32; 9] = [1, 1, 1, 1, 1, 2, 2, 2, 2];
        // 满编守军总兵力 = 每卡兵力 × 每队卡数 × 军队数。
        const TOTAL_HP: [i32; 9] = [
            100, 600, 1800, 5000, 9000, 33000, 42000, 51000, 60000,
        ];
        for (i, (pool, cards, per, lv)) in EXPECT.iter().enumerate() {
            let level = (i + 1) as i32;
            assert_eq!(GARRISON_TEAMS[i].len() as i32, *pool, "Lv{level} 队伍池大小");
            assert_eq!(GARRISON_HP_PER_CARD[i], *per, "Lv{level} 每卡兵力");
            assert_eq!(GARRISON_ARMY_COUNT[i], ARMY_N[i], "Lv{level} 守军军队数");
            assert_eq!(
                per * cards * ARMY_N[i],
                TOTAL_HP[i],
                "Lv{level} 满编总兵力"
            );
            let mut distinct = std::collections::HashSet::new();
            for team in GARRISON_TEAMS[i] {
                let n = team.iter().filter(|c| c.0 > 0).count() as i32;
                assert_eq!(n, *cards, "Lv{level} 每队卡数");
                let first = team.iter().find(|c| c.0 > 0).unwrap();
                assert_eq!(first.1, *lv, "Lv{level} 守军等级");
                for c in team.iter().filter(|c| c.0 > 0) {
                    distinct.insert(c.0);
                }
            }
            assert_eq!(
                distinct.len() as i32,
                POOL_SIZE[i],
                "Lv{level} 卡池大小(去重卡数)"
            );
        }
    }
}



