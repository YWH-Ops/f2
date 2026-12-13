use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::battle;
use crate::config::Config;
use crate::gamedata::GameData;
use crate::http::log_line;
use crate::pb;
use crate::store;
use crate::wire::{self, JsonCmd, Packet};

const CHARS_FILE: &str = "characters.txt";
// 资源初始存量 / 上限（AttrUserRes.<R>Cur / <R>Max）。征兵按兵种扣资源，
// 所以必须真的持有余额，而不是每帧写死 5000。
const RES_INIT: i32 = 5000;
// 征兵耗时。客户端 ArmyConscriptUtil.getRecruitTime 的公式是
//   ceil(每兵秒数 * 兵数 * (1 - recruit_time/100) * (1 - country_recruit_time_* /100))
// 其中 recruit_time / country_recruit_time_* 都来自 Tb_build_effect_city：
// 字段缺失时整个式子算成 NaN，确认框就成了「耗时 NaN:NaN:NaN」。
// 这里按「募兵所减时 99%」下发，服务端结算用同一公式，
// 预计用时和真正到点的时间就一致（252 兵 ≈ 23 秒）。
const RECRUIT_TIME_PCT: i32 = 99;
// 出征行军时长（秒）：cmd 6 先推 AttrArmy 行军中（客户端画行军路线 + 到达
// 倒计时），sleep 这么久后再推 2008 占领视图 / 战报 / 驻扎 AttrArmy。
const MARCH_SECONDS: u64 = 8;
// 重伤恢复时长（秒）。客户端 ConfigData 里「正常 10 分钟 / 加速后 1 分钟」，
// 假服取 60 秒：部队面板能立刻看到「重伤」（红字），又不至于把出征卡太久。
// 到点由 clear_hurt_if_due 清 hurtEndTime——客户端只判 != 0，不看时间。
const HURT_SECS: u32 = 60;

// ---- 卡牌体力（AttrHero.energy，field 10）--------------------------------
// 客户端按 `Math.floor(energy)/10000` 显示，所以这里的单位是「万分之一体力」：
// 150 点体力 = 1_500_000。上限 1_500_000 与客户端 ConfigData.HERO_ENERGY_MAX
// 一致（客户端那份 200000 已 patch 成 1_500_000，否则面板永远显示 X/20）。
// 客户端的体力恢复公式是
//   getHeroEnergy = floor(energy + (serverTime - energyTime) * energyAdd)
// 假服每次推送都把 energyTime 写成「现在」、energyAdd 保持 10_000，
// 于是 (serverTime - energyTime) 恒为 0 —— 恢复量为 0，体力只减不增，
// 服务端下发的值就是面板上看到的值，两边不会各算一套。
const ENERGY_MAX: i32 = 1_500_000; // 体力上限 150
const ENERGY_COST_NEWBIE: i32 = 100_000; // 新手区出征：每张出战卡 -10
const ENERGY_COST_MOVE: i32 = 200_000; // 新手区过后出征：每张出战卡 -20
const ENERGY_COST_RETREAT: i32 = 100_000; // 中途撤回：每张出战卡 -10
// 新手区时长（秒）。客户端 UserData.getNewBieProtectionTimeLeft =
//   ConfigData.PROTECT_TIME_BORN + AttrUser.regTime - serverTime
// PROTECT_TIME_BORN = 43200（12h）。假服把 AttrUser.regTime 下发为角色出生
// 时间（characters.txt / data/newbie.txt 的 born），两侧判定一致。
const NEWBIE_PROTTECT_SECS: u32 = 43_200;

// 该账号是否还在新手区（与客户端 isInNewBieProtection 同式）。
fn in_newbie(user: &UserCtx, now: u32) -> bool {
    user.born != 0 && now < user.born + NEWBIE_PROTTECT_SECS
}

// 一只部队（team = armyId % 10）里出战的英雄 uid 列表。
// deploys 的 slot 编码是 team*10 + pos（pos 1/2/3 = 后/中/前），
// 所以 slot/10 就是队伍号，与 army_id % 10 对应。
fn army_heroes(user: &UserCtx, army_id: i32) -> Vec<i32> {
    let team = army_id % 10;
    user.deploys
        .iter()
        .filter(|(s, _)| *s / 10 == team)
        .map(|(_, h)| *h)
        .collect()
}

// 按出战卡数扣体力，返回扣掉的总点数（0 = 没有可扣的卡）。
// 单卡体力下限 0，不扣成负数。
fn deduct_energy(user: &mut UserCtx, uids: &[i32], per_card: i32) -> i32 {
    let mut total = 0;
    for uid in uids {
        if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == *uid) {
            let cost = per_card.min(h.energy.max(0));
            h.energy -= cost;
            total += cost;
        }
    }
    total
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// Per-instance runtime counters. The admin UI reads these to tell "listening"
// apart from "actually serving clients": an accept loop that died, a port that
// no longer answers, or zero client connections since boot are all visible.
#[derive(Default)]
pub struct RuntimeStats {
    /// 当前活跃的游戏 TCP 连接数（收到过任一字节的连接才计入）
    pub conn_active: AtomicU64,
    /// 累计游戏连接数（同样只计真正开始收数据的连接）
    pub conn_total: AtomicU64,
    /// 最后一次游戏连接的时间（unix 秒；0 = 从未有客户端连上）
    pub last_conn: AtomicU64,
    /// 累计 HTTP 请求数（login + update 两个端口）
    pub http_reqs: AtomicU64,
    /// 最近若干个客户端来源地址（accept 时记录，含探测连接）
    pub last_peers: Mutex<VecDeque<String>>,
}

impl RuntimeStats {
    fn note_peer(&self, peer: &str) {
        let mut q = self.last_peers.lock().unwrap_or_else(|e| e.into_inner());
        if q.len() >= 16 {
            q.pop_front();
        }
        q.push_back(peer.to_string());
    }
    /// 最近客户端来源（新的在前）；用于判断"客户端到底有没有连上来过"
    pub fn peers(&self) -> Vec<String> {
        self.last_peers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .rev()
            .cloned()
            .collect()
    }
}

// The client logs in on one TCP connection (CL_ASK_LOGIN) and then opens a
// second one (CG_CONNECT) for gameplay; the second connection carries no
// account, so remember the last authenticated account of THIS instance to load
// the character row. Per instance rather than a process global, so two running
// 区服 can never resume each other's characters.
pub struct Shared {
    last_account: Mutex<Option<String>>,
    pub stats: RuntimeStats,
    // 跨线程待推包：HTTP 支付线程发货后把 90005 属性刷新排到这里，
    // 对应账号的游戏连接线程在自己的循环里取走并写回 socket。
    // 连接句柄是每连接私有的，HTTP 线程拿不到，只能走队列。
    pending: Mutex<VecDeque<(String, Vec<u8>)>>,
    // 最近一次支付发货的 account -> unix 秒。渠道原版是「请求订单 ->
    // SDK 支付 -> 回调确认」，mock 直接请求即发货，客户端一次点击会因
    // 充值面板 cell 布局重叠向多个商品各发一次 transaction，连点/扫动
    // 更会重复加钻石；3 秒窗口内同一账号只发一次（任意商品）。
    last_grant: Mutex<HashMap<String, u64>>,
}

impl Default for Shared {
    fn default() -> Self {
        Self::new()
    }
}

impl Shared {
    pub fn new() -> Self {
        Shared {
            last_account: Mutex::new(None),
            stats: RuntimeStats::default(),
            pending: Mutex::new(VecDeque::new()),
            last_grant: Mutex::new(HashMap::new()),
        }
    }

    /// 把一个已编码的游戏包排到指定账号的待推队列。
    pub fn queue_for(&self, account: &str, pkt: Packet) {
        let raw = pkt.encode();
        let mut q = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if q.len() > 64 {
            q.pop_front();
        }
        q.push_back((account.to_string(), raw));
    }

    /// 取走该账号的全部待推包（没有则返回空）。
    pub fn drain_for(&self, account: &str) -> Vec<Vec<u8>> {
        let mut q = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = Vec::new();
        let mut i = 0;
        while i < q.len() {
            if q[i].0 == account {
                out.push(q.remove(i).map(|(_, raw)| raw).unwrap_or_default());
            } else {
                i += 1;
            }
        }
        out
    }

    /// 支付发货防抖：同一账号 3 秒内只允许发货一次（不限商品）。
    /// 客户端一次点击常向多个商品各发一次 transaction，窗口内只认第一笔。
    /// 返回 true = 放行（首次），false = 窗口内重复请求，应忽略。
    pub fn claim_grant(&self, account: &str) -> bool {
        let now = unix_now();
        let mut m = self.last_grant.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = m.get(account) {
            if now.saturating_sub(*t) < 3 {
                return false;
            }
        }
        m.insert(account.to_string(), now);
        if m.len() > 256 {
            m.retain(|_, t| now.saturating_sub(*t) < 60);
        }
        true
    }

    /// 游戏连接开始收发数据（首个字节到达时才调用；空探测连接不计入）。
    pub fn note_conn_open(&self) {
        self.stats.conn_active.fetch_add(1, Ordering::Relaxed);
        self.stats.conn_total.fetch_add(1, Ordering::Relaxed);
        self.stats.last_conn.store(unix_now(), Ordering::Relaxed);
    }
    pub fn note_conn_close(&self) {
        let _ = self.stats.conn_active.fetch_update(
            Ordering::Relaxed,
            Ordering::Relaxed,
            |v| Some(v.saturating_sub(1)),
        );
    }
    pub fn note_http(&self) {
        self.stats.http_reqs.fetch_add(1, Ordering::Relaxed);
    }
    pub fn note_peer(&self, peer: &str) {
        self.stats.note_peer(peer);
    }

    fn remember(&self, account: &str) {
        *self.last_account.lock().unwrap_or_else(|e| e.into_inner()) = Some(account.to_string());
    }

    fn last(&self) -> Option<String> {
        self.last_account
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}
// AttrUser.cityWid is a world id: x * 10000 + y. The client derives the camera
// target from UserData.getMainPosition(), which falls back to this wid, so a
// wid of 1 parks the view on the map corner where nothing is drawn.
const DEFAULT_CITY_X: i32 = 290;
const DEFAULT_CITY_Y: i32 = 290;

// 武将持久化对象。skill 使用客户端 wire 格式 "200001,1;200002,2;"（空串=无技能）。
#[derive(Clone, PartialEq)]
pub struct Hero {
    pub uid: i32,
    pub hero_id: i32,
    pub level: i32,
    pub advance: i32,
    pub hero_type: i32,
    pub skill: String,
    // 配置加点（cmd 80 累加，cmd 81 洗点清零）
    pub attack_add: i32,
    pub defence_add: i32,
    pub destroy_add: i32,
    pub intel_add: i32,
    pub speed_add: i32,
    pub point_left: i32,
    pub awake_state: i32,
    pub lock_state: i32,
    // 征兵状态：0 = 正常，1 = 征兵中（CommonData.cardState.recruit）。
    // 客户端 ArmyUtil.getArmyConscriptState 只在 state==1 时显示「征兵中」，
    // 部队面板的「征兵」按钮能否点则由 hp < 上限决定，两者分工不同。
    pub state: i32,
    // 当前兵力（AttrHero.heroHp）。0 = 还没算过，按上阵/征兵状态派生。
    pub hp_cur: i32,
    // 征兵结束时间（unix 秒，0 = 不在征兵）。
    pub recruit_end: u32,
    // 伤兵数（AttrHero.woundedSoldier）：征兵完成后清零。
    pub wounded: i32,
    // 本次征兵要补的兵数（cmd 37 面板里滑条选的数量）。到期结算时
    // hp_cur += recruit_add 而不是直接补满——玩家可能只选了一部分。
    pub recruit_add: i32,
    // 重伤到期时间（unix 秒，0 = 没受伤）。AttrHero.hurtEndTime。
    // 客户端 HeroUtil.getHeroStateInArmy 的判定是
    //   if (heroInfo.hurtEndTime != 0) return CommonData.heroStateDefine.hurted;
    // **它不比较时间**，所以到点必须由服务端清 0，否则「重伤」会一直挂着。
    pub hurt_end: u32,
    // 卡牌体力（AttrHero.energy，field 10）。单位是「万分之一体力」，
    // 客户端显示 floor(energy)/10000，上限 ENERGY_MAX = 150。
    // 出征（cmd 6）按出战卡数扣 10/20，中途撤回（cmd 62/63/64）扣 10。
    pub energy: i32,
}

// 已研究技能（AttrUserSkillList 行）。uid = skillIdU（客户端行 key）。
#[derive(Clone, PartialEq)]
pub struct UserSkill {
    pub uid: i32,
    pub skill_id: i32,
    pub research_num: i32,
    pub leared_num: i32,
    pub progress: i32,
    pub skill_type: i32,
}

// ---------------------------------------------------------------------------
// 战报快照（BattleRecord）
//
// 每打一仗 append 一条到 data/battles.txt，battleId 全局递增、永不重排。
// 战报列表（Tb_battle_report_attack 行 / BattleReportProfileList）、战报详情
// （cmd 11 原子体）全部从快照生成——不再从 lands 下标现算，所以：
//   * 重复攻打同一地块也会累积出多条独立战报（旧实现 lands 原地更新，
//     battleId 永远只有 1..n，客户端看起来「永远只有一条战报」）；
//   * 战前/战后兵力、伤兵是战斗当刻的真实逐卡数值，不会随后续升级漂移。
// 每卡字段（battles.txt 里 8 段 ':' 分隔）：
//   hero_id:level:advance:awake:hero_type:hp_before:hp_after:wounded:wounded_total
//   wounded       = 本场伤兵（68 原子第 3 参数 this_wounded_soldier）
//   wounded_total = 累计战斗伤兵（6p 原子 wounded_soldier「总伤兵」，
//                   统计面板逐卡列）：从 0 起累加各场损失，与战果成
//                   比例——不是容量缺口 max-hp（那样 1 级武将未打一仗
//                   就先挂 200 伤兵）。
// ---------------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleCard {
    pub hero_id: i32,
    pub level: i32,
    pub advance: i32,
    pub awake: i32,
    pub hero_type: i32,
    pub hp_before: i32,
    pub hp_after: i32,
    pub wounded: i32,
    pub wounded_total: i32,
}

#[derive(Clone)]
pub struct BattleRecord {
    pub battle_id: i32,
    pub wid: i32,
    pub time: u32,
    pub atk: Vec<BattleCard>,
    pub def: Vec<BattleCard>,
    /// 本场胜负（true=攻方胜）。旧快照没有该列时按胜利回放。
    pub won: bool,
    /// 战斗当刻生成的完整战报原子串（回合、普攻、技能、伤害都固定在
    /// 快照里）。旧快照没有该列时 report_body() 会按老的简化规则重建。
    pub report_body: Option<String>,
}

impl BattleRecord {
    pub fn atk_hp(&self) -> i32 {
        self.atk.iter().map(|c| c.hp_before).sum()
    }
    pub fn def_hp(&self) -> i32 {
        self.def.iter().map(|c| c.hp_before).sum()
    }
    pub fn atk_wounded(&self) -> i32 {
        self.atk.iter().map(|c| c.wounded).sum()
    }
    pub fn def_wounded(&self) -> i32 {
        self.def.iter().map(|c| c.wounded).sum()
    }

    fn card_enc(c: &BattleCard) -> String {
        format!(
            "{}:{}:{}:{}:{}:{}:{}:{}:{}",
            c.hero_id, c.level, c.advance, c.awake, c.hero_type,
            c.hp_before, c.hp_after, c.wounded, c.wounded_total
        )
    }

    fn card_dec(s: &str) -> Option<BattleCard> {
        let f: Vec<i32> = s.trim().split(':').filter_map(|p| p.parse().ok()).collect();
        if f.len() < 8 {
            return None;
        }
        Some(BattleCard {
            hero_id: f[0],
            level: f[1],
            advance: f[2],
            awake: f[3],
            hero_type: f[4],
            hp_before: f[5],
            hp_after: f[6],
            wounded: f[7],
            // 旧快照没有第 9 段时退化为本场伤兵
            wounded_total: *f.get(8).unwrap_or(&f[7]),
        })
    }

    fn to_line(&self, account: &str) -> String {
        let atk = self.atk.iter().map(Self::card_enc).collect::<Vec<_>>().join(";");
        let def = self.def.iter().map(Self::card_enc).collect::<Vec<_>>().join(";");
        let body = self.report_body.as_deref().unwrap_or("");
        format!(
            "{account}\t{}\t{}\t{}\t{atk}\t{def}\t{}\t{body}",
            self.battle_id,
            self.wid,
            self.time,
            if self.won { 1 } else { 0 }
        )
    }

    fn from_line(line: &str, account: &str) -> Option<BattleRecord> {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 6 || f[0] != account {
            return None;
        }
        let won = f.get(6).and_then(|v| v.parse::<i32>().ok()).unwrap_or(1) != 0;
        let report_body = f
            .get(7)
            .map(|s| s.trim_end_matches('\r').to_string())
            .filter(|s| !s.is_empty());
        Some(BattleRecord {
            battle_id: f[1].parse().ok()?,
            wid: f[2].parse().ok()?,
            time: f[3].parse().unwrap_or(0),
            atk: f[4].split(';').filter_map(Self::card_dec).collect(),
            def: f[5].split(';').filter_map(Self::card_dec).collect(),
            won,
            report_body,
        })
    }
}

// 一次出征的两阶段状态。曾经用 std::thread::sleep(8s)×2 直接在 dispatch
// 里硬等，把整条连接的读循环堵死 16 秒：期间客户端的 cmd 10 战报轮询
// （每 1.25s 一次）全部超时，界面弹「网络不给力，请检查网络连接」，
// 玩家看到的就是「出征卡死」。现在改为：dispatch 只推阶段 1 并登记 due，
// 由 handle 的主循环到期结算，连接线程始终能响应其他命令。
// 每支在途队伍各存一份（按 slot 区分），见 UserCtx.marches。
#[derive(Clone, Copy)]
pub struct MarchState {
    pub wid: i32,
    pub army_id: i32,
    pub slot: i32,
    // 0 = 去程（chuzhenging）已推，等到达；1 = 战斗 + 返程（returning）已推，等归位
    pub phase: u8,
    pub due: u64,
}

pub struct UserCtx {
    pub account: String,
    pub user_id: u32,
    pub name: String,
    pub region: i32,
    pub city_x: i32,
    pub city_y: i32,
    pub guide: i32,
    pub level: i32,
    pub has_char: bool,
    // occupied lands, each (wid, protect_end, drop_end):
    //   wid        = x*10000+y
    //   protect_end = 免战 end timestamp (rendered as owned_land cityType 2 rows
    //                appended to the 2008 territory array; receiveData reads the
    //                row's 7th field (index 6) as protectEndTime and TerrainData
    //                draws the shield + countdown from buildingData[x][y])
    //   drop_end   = 0 when the land is normal; otherwise the moment the
    //                abandonment finishes. While non-zero the Tb_world_city row
    //                must carry state=2 (cityState.removing) + end_time so the
    //                client's TerrainCountDown draws the countdown over the tile
    //                and TerrainMessageUI.getOpContent offers OP_TYPE_DEGIVEUP
    //                (取消放弃, PacketDefine.PACKET_CANCEL_DROP_LAND=308).
    pub lands: Vec<(i32, u32, u32)>,
    // 角色建立时间（unix 秒）。新手保护期 = born + ConfigData.PROTECT_TIME_BORN
    // (172800 = 48h)，主城 Tb_world_city.protect_end_time 与 2008 第 6 字段都取它，
    // MapSelect_Top 的 truceItem 显示「保护区剩余时间」。
    // 单独存 data/newbie.txt：后台「保存玩家」会把 characters.txt 按固定列重写。
    pub born: u32,
    // (army slot, heroUid) pairs deployed via cmd 30
    pub deploys: Vec<(i32, i32)>,
    // owned heroes; starts empty and grows one per cmd 301 recruit draw
    pub heroes: Vec<Hero>,
    // 技能经验（AttrUserRes.skillValueCur）：强化/学习消耗，遗忘/转换返还
    pub skill_value: i32,
    // 已研究技能列表（AttrUserSkillList）
    pub skills: Vec<UserSkill>,
    // 下一次 90005 推送里需要 AttrRemove 的行（cmd 77 删技能 / 进阶觉醒消耗材料）
    pub remove_heroes: Vec<i32>,
    pub remove_skills: Vec<i32>,
    // col 12 of characters.txt, set from the admin UI; carried through every
    // save so a login no longer wipes the ban flag
    pub banned: bool,
    // 已读战报数量：cmd 10/11/91 推进，心跳重推 90005 时按它生成 read 字段。
    // 客户端 RemindManager.unreadMessageUpdata 见到 read:0 行会每 30s 弹一次
    // “占领土地成功”提示，必须让服务端记住已读状态才能断掉这个循环。
    // 语义是**已读 battleId 高水位**：read = battle_id <= reports_read。
    pub reports_read: usize,
    // 战报快照历史（append-only，battleId 递增）。单独存 data/battles.txt。
    pub battles: Vec<BattleRecord>,
    // 是否已经执行过 cmd 33 征兵。未征兵时上阵英雄只有 100 基础兵，
    // 征兵后补到等级对应的上限；未上阵英雄恒为 0 兵。
    // 这是会话内状态（mock 无需跨重启持久化）。
    pub conscripted: bool,
    // 主城设施等级 (build_id, level)。单独存 data/builds.txt：后台「保存玩家」
    // 会把 characters.txt 按 12 列重写，任何新增列都会被丢掉。
    pub builds: Vec<(i32, i32)>,
    // 当前正在进行的设施建造/升级任务（同时只允许一个队列）。
    pub build_job: Option<BuildJob>,
    // 当前资源存量 [wood, stone, iron, food]（AttrUserRes.<R>Cur）。
    pub res: [i32; 4],
    // 是否已在主城建立势力（NATION_ESTABLISH=641 成功后置 1）。
    // 势力标记会影响主城地块的显示（在野 -> 势力名）与日志提示。
    pub nation: bool,
    // 所属公会 id（0 = 未加入）。公会主数据存 guilds.txt，
    // 这里只缓存本账号的归属，登录时从 user_guild.txt 读回。
    pub guild_id: i32,
    // 进行中的出征（见 MarchState），按队伍槽位并存。原版每支队伍各发一条
    // CONQUER_FIELD_CMD([targetWid, armyId])，AttrArmy 每队一行独立 armyState，
    // 所以允许多队同时出征，也允许多队打同一块地；客户端只拦「同一支部队
    // 处于非待命状态」。同一槽位未归位前不重复受理，空 Vec = 全部待命。
    pub marches: Vec<MarchState>,
    // 训练（演武）状态：Tb_user_exercise / Tb_user_exercise_land /
    // Tb_battle_report_exersice 三张表的数据源。独立存 data/exercise.txt。
    pub exercise: crate::exercise::ExerciseState,
    // 内政-税收状态：Tb_user_revenue 行的数据源（cmd 750/751）。
    // 独立存 data/tax.txt。
    pub tax: crate::tax::TaxState,
    // 钻石（AttrUser.diamondCur，顶栏显示）。充值发货会修改它，
    // 单独存 data/diamond.txt——characters.txt 会被后台按固定列重写。
    pub diamond: i32,
}

// ---------------------------------------------------------------------------
// 主城设施 <-> 队伍解锁
//
// 客户端 ArmyLocManager._checkAddHeroNormal 的解锁判断完全读服务端下发的
// Tb_build_effect_city，不查本地表：
//   队伍号(=armyId%10) > army_max            -> 整队不可用
//   阵位3(front) 且 队伍号 > army_pos_front  -> 前排不可用
//   ArmyUtil.getArmyCost 总和 > army_cost_max/10 -> cost 超限
// 所以设施等级必须由服务端算好并随 90005 推下去，光改 UI 没用。
// DB_build_cost.js 里建筑 10 的 effect 103 从 3 级起为 1..6，这里把它
// 映射为可编队数；前排随已解锁队伍同步开放（本地模拟，官方 effect 表
// 没有 id->属性名映射）。
// ---------------------------------------------------------------------------
pub const ARMY_MAX_CITY: i32 = 5;

pub fn default_builds() -> Vec<(i32, i32)> {
    // 建筑等级是「设施面板显示什么」的唯一来源（PoliticsUtil.getBuildLevel
    // 读 Tb_build[cityId*100+buildId].level），队伍数由兵站 40 的等级决定：
    //   DB_build_cost 4001..4005 -> effect "401,1;".."401,5;"
    // 因此默认兵站 1 级 => army_max=1，主城也只显示 1 支队伍，二者自洽。
    // 想用满 5 队就在游戏里把兵站升到 5 级（cmd 14），或改 builds.txt。
    vec![
        (10, 6), (13, 6), (20, 3), (21, 3), (22, 3), (23, 3), (24, 3),
        (25, 2), (30, 1), (31, 1), (32, 1), (33, 1), (34, 1), (35, 1),
        (36, 1), (37, 1), (40, 1), (42, 1), (43, 1), (44, 1),
        (51, 1), (52, 1), (53, 1), (54, 1), (61, 1),
    ]
}

// DB_build.max_level：兵站/统帅厅 5 级封顶，指挥所 3 级，其余不设硬上限。
pub fn build_max_level(id: i32) -> i32 {
    match id {
        40 | 42 => 5,
        44 => 3,
        _ => 20,
    }
}

#[derive(Clone, Copy)]
pub struct CityEffect {
    pub army_max: i32,
    pub army_pos_front: i32,
    pub army_cost_max: i32,
    pub army_queue_add: i32,
    pub garrison_hero_cost: i32,
    pub redif_max: i32,
}

impl UserCtx {
    /// 开始一个带倒计时的设施任务。等级在 end_time 到期后才真正变化。
    pub fn start_build_job(&mut self, id: i32, from: i32, to: i32, state: i32) {
        let now = unix_now();
        self.build_job = Some(BuildJob {
            build_id: id,
            from_level: from,
            to_level: to,
            start: now,
            end: now + build_duration(from),
            state,
        });
    }

    /// 到期自动结算：改等级 + 按新的兵站等级撤军；返回是否发生变化。
    pub fn finish_build_if_due(&mut self, now: u64) -> bool {
        let Some(job) = self.build_job.clone() else {
            return false;
        };
        if job.end > now {
            return false;
        }
        self.apply_build_job(&job)
    }

    /// cmd 19 立即完成（花钻石）：跳过剩余倒计时直接结算。
    pub fn finish_build_now(&mut self) -> bool {
        let Some(job) = self.build_job.clone() else {
            return false;
        };
        self.apply_build_job(&job)
    }

    fn apply_build_job(&mut self, job: &BuildJob) -> bool {
        self.set_build_level(job.build_id, job.to_level);
        self.build_job = None;
        self.trim_deploys();
        true
    }

    /// cmd 16 取消：不改等级，队列清空。
    pub fn cancel_build_job(&mut self) -> bool {
        self.build_job.take().is_some()
    }

    /// 新手保护期是否还在进行（主城免战 + 放弃更快）。
    pub fn novice_active(&self, now: u32) -> bool {
        self.born > 0 && now < self.born.saturating_add(PROTECT_TIME_BORN)
    }

    /// 主城保护区到期时间：新手期内 = born+48h，过期后为 0（无保护）。
    pub fn city_protect_end(&self, now: u32) -> u32 {
        if self.novice_active(now) {
            self.born.saturating_add(PROTECT_TIME_BORN)
        } else {
            0
        }
    }

    /// cmd 56：开始放弃（进入 cityState.removing + 倒计时），返回是否生效。
    /// 已经处于放弃中时重复点击不重置计时。
    pub fn start_drop(&mut self, wid: i32, now: u32) -> bool {
        if !self.lands.iter().any(|(w, _, _)| *w == wid) {
            return false;
        }
        let secs = drop_duration(self.novice_active(now));
        let l = self.lands.iter_mut().find(|(w, _, _)| *w == wid).unwrap();
        if l.2 != 0 {
            return true;
        }
        l.2 = now.saturating_add(secs);
        true
    }

    /// cmd 308：取消放弃（把地块恢复成 normal）。
    pub fn cancel_drop(&mut self, wid: i32) -> bool {
        let Some(l) = self.lands.iter_mut().find(|(w, _, _)| *w == wid) else {
            return false;
        };
        if l.2 == 0 {
            return false;
        }
        l.2 = 0;
        true
    }

    /// 倒计时到期的地块真正移除。返回 (wid, 旧的 battleId=原顺序 1..n)，
    /// 调用方按它推 2008 + 90005 的 REMOVE 行 + 重建战报列表。
    pub fn finish_drops_if_due(&mut self, now: u64) -> Vec<(i32, i32)> {
        if self.lands.iter().all(|(_, _, d)| *d == 0) {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut i = 0;
        while i < self.lands.len() {
            let (wid, _, del) = self.lands[i];
            if del != 0 && (del as u64) <= now {
                out.push((wid, i as i32 + 1));
                self.lands.remove(i);
            } else {
                i += 1;
            }
        }
        if !out.is_empty() {
            self.reports_read = self.reports_read.min(self.lands.len());
        }
        out
    }

    // -----------------------------------------------------------------
    // 征兵（cmd 33 ARMY_RECRUIT / 35 CANCEL / 37 BATCH）
    //
    // 客户端规则（HeroUtil / HeroCfgUtil）：
    //   * 部队面板出现「征兵」按钮的条件 = 武将 hp < 上限
    //     (getArmyNeedConscript -> !ifFullHp)；
    //   * 点击后 Hero.state 置 1（CommonData.cardState.recruit），
    //     面板变成「征兵中 + 倒计时」(getArmyConscriptState)；
    //   * 消耗按兵种走 DB_hero_type 的 recruit_res_type，
    //     假服在 conscript_unit_cost 里用等价的两资源组合表达。
    // 服务端必须真的扣资源、置 state、到期补满，否则界面一直「不能征兵」。
    // -----------------------------------------------------------------

    /// 每个士兵的资源消耗，顺序 [木材, 石料, 铁, 粮]。
    /// 客户端算的是 DB_hero_type[兵种].recruit_{wood,stone,iron}_cost × 品质/阵营/COST
    /// 系数，全队共用一份（面板两行滑条拖满都显示同一组数）。
    /// 实测（弓兵 type=3，裂颅当大营，252 兵）：木 3024 / 石 1260 / 铁 3276
    /// → 每兵 12/5/13，与客户端面板完全一致。
    /// 注意 DB_hero.recruit_cost 不是这张表（100003 那行是 5/13/20，对不上），
    /// 所以这里按兵种写死，骑/枪两行尚未实测，先与弓兵同值兜底。
    fn conscript_unit_cost(h: &Hero) -> [i32; 4] {
        match h.hero_type {
            2 => [7, 10, 13, 0], // 枪兵（未实测，取 DB_hero 同类样本值）
            _ => [12, 5, 13, 0], // 弓兵(3，已实测) / 骑兵(1) / 其他
        }
    }

    /// 主城九宫格（3x3，含主城自身）是否全部由本玩家占领。
    /// 「建立势力」的前置条件就是它：客户端把主城周围的 8 块地都拿到手之后，
    /// 主城地块会从「在野」恢复成完整的主城样式并提示创建势力成功。
    pub fn nine_grid_owned(&self) -> usize {
        let mut owned = 1; // 主城自身
        for dx in -1..=1 {
            for dy in -1..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let wid = (self.city_x + dx) * 10000 + (self.city_y + dy);
                if self
                    .lands
                    .iter()
                    .any(|(w, _, drop_end)| *w == wid && *drop_end == 0)
                {
                    owned += 1;
                }
            }
        }
        owned
    }

    pub fn nine_grid_complete(&self) -> bool {
        self.nine_grid_owned() >= 9
    }

    /// 本次征兵的秒数（与客户端 ArmyConscriptUtil.getRecruitTime 同式）。
    fn conscript_secs(h: &Hero, num: i32) -> u32 {
        let per = crate::gamedata::GameData::get()
            .recruit(h.hero_id)
            .map(|v| v[4])
            .filter(|v| *v > 0)
            .unwrap_or(9);
        let t = (per as f64) * (num as f64) * (100 - RECRUIT_TIME_PCT) as f64 / 100.0;
        (t.ceil() as u32).max(1)
    }

    /// 征兵中可以点击「征兵」的武将（已上阵且不满兵）。
    /// 返回 (heroUid, 还差多少兵, 单位消耗)。
    ///
    /// 单位消耗取「该部队大营武将(baseHeroUid)」的兵种价：客户端面板
    /// ArmyConscriptManager.getBasicConscriptResList 只调一次
    /// HeroUtil.getHeroConscriptResForUid(baseHeroUid)，两个滑条共用同一份单价。
    /// 实测：裂颅(100005) 与 迷雾女士(100004) 拖满 252 都显示木3024/石1260/铁3276。
    fn conscript_targets(&self) -> Vec<(i32, i32, [i32; 4])> {
        let bing = self.build_level(30);
        let base_uid = self
            .deploys
            .iter()
            .filter(|(slot, _)| slot % 10 == 1)
            .min_by_key(|(slot, _)| *slot)
            .map(|(_, uid)| *uid)
            .or_else(|| self.deploys.iter().min_by_key(|(slot, _)| *slot).map(|(_, uid)| *uid));
        let unit = base_uid
            .and_then(|u| self.heroes.iter().find(|h| h.uid == u))
            .map(UserCtx::conscript_unit_cost)
            .unwrap_or([6, 6, 6, 0]);
        let mut out = Vec::new();
        for h in &self.heroes {
            if h.state != 0 {
                continue;
            }
            if !self.deploys.iter().any(|(_, hu)| *hu == h.uid) {
                continue;
            }
            let max = hero_max_hp(h, bing);
            let cur = hero_eff_hp(h, max);
            let need = max - cur;
            if need <= 0 {
                continue;
            }
            out.push((h.uid, need, unit));
        }
        out
    }

    /// 征兵占用中的队列数（每支正在征兵的部队占 1 格）。
    fn conscript_queue_used(&self) -> i32 {
        if self.heroes.iter().any(|h| h.state == 1) {
            1
        } else {
            0
        }
    }

    /// 空闲征兵队列数。客户端 UserCityUtil.getLeaveConscriptQueueInCity 直接读
    /// Tb_user_city.army_queue_cur，而 ArmyConscriptManager.dealWithSliderClickChange
    /// 在它等于 0 时会把滑条强制归零并弹 errorTable[219]「征兵队列已满，
    /// 只能使用预备兵进行征兵」——这就是当初滑条怎么拖都不动的原因。
    pub fn conscript_queue_free(&self) -> i32 {
        (1 + self.city_effect().army_queue_add - self.conscript_queue_used()).max(0)
    }

    /// cmd 33/37：开始征兵。
    /// `reqs` 是面板里滑条选出来的 (heroUid, 兵数) 列表；空表示「按需补满」
    /// （旧单兵种入口 33 不带数量）。
    pub fn start_conscript(&mut self, now: u32, reqs: &[(i32, i32)]) -> (bool, String) {
        let targets = self.conscript_targets();
        if targets.is_empty() {
            // 全都满兵：让客户端把面板切回正常态即可（不算失败）。
            return (true, "no hero needs conscription".to_string());
        }
        // 面板显式给了数量就按数量算，否则按「差多少补多少」。
        let plan: Vec<(i32, i32, [i32; 4])> = if reqs.is_empty() {
            targets
                .iter()
                .map(|(uid, need, unit)| {
                    (
                        *uid,
                        *need,
                        [
                            unit[0] * need,
                            unit[1] * need,
                            unit[2] * need,
                            unit[3] * need,
                        ],
                    )
                })
                .collect()
        } else {
            reqs.iter()
                .filter_map(|(uid, num)| {
                    let (_, need, unit) = targets.iter().find(|(u, _, _)| u == uid)?;
                    let num = (*num).clamp(0, *need);
                    if num <= 0 {
                        return None;
                    }
                    Some((
                        *uid,
                        num,
                        [
                            unit[0] * num,
                            unit[1] * num,
                            unit[2] * num,
                            unit[3] * num,
                        ],
                    ))
                })
                .collect()
        };
        if plan.is_empty() {
            return (true, "conscript request empty (num=0)".to_string());
        }
        let mut total = [0i32; 4];
        for (_, _, c) in &plan {
            for i in 0..4 {
                total[i] += c[i];
            }
        }
        // 资源不足时整批拒绝，客户端会弹「资源不足」，比静默不动更好定位。
        if (0..4).any(|i| self.res[i] < total[i]) {
            return (
                false,
                format!(
                    "not enough res need={:?} have={:?}",
                    total, self.res
                ),
            );
        }
        for i in 0..4 {
            self.res[i] -= total[i];
        }
        // 到点时间与客户端「预计用时」同公式：取本批里最慢的那个武将。
        let secs = plan
            .iter()
            .filter_map(|(uid, num, _)| {
                self.heroes
                    .iter()
                    .find(|h| h.uid == *uid)
                    .map(|h| UserCtx::conscript_secs(h, *num))
            })
            .max()
            .unwrap_or(1);
        let end = now.saturating_add(secs);
        let bing = self.build_level(30);
        let mut need_total = 0;
        for (uid, num, _) in &plan {
            need_total += *num;
            if let Some(h) = self.heroes.iter_mut().find(|h| h.uid == *uid) {
                h.state = 1;
                h.recruit_end = end;
                h.recruit_add = *num;
                let max = hero_max_hp(h, bing);
                if h.hp_cur <= 0 {
                    // 没打过仗的武将按「基础兵力」起步（1 级 = 100），
                    // 不再用 上限*2/5（1 级上限 100 时是 40）。
                    h.hp_cur = hero_base_hp(h);
                }
                h.hp_cur = hero_eff_hp(h, max);
                h.wounded = (max - h.hp_cur).max(0);
            }
        }
        (
            true,
            format!(
                "conscript {} heroes +{} soldiers cost={:?} end={end} res={:?}",
                plan.len(),
                need_total,
                total,
                self.res
            ),
        )
    }

    /// cmd 35：取消征兵（已扣的资源不返还，兵力保持现状）。
    pub fn cancel_conscript(&mut self) -> bool {
        let mut any = false;
        for h in self.heroes.iter_mut() {
            if h.state == 1 {
                h.state = 0;
                h.recruit_end = 0;
                h.recruit_add = 0;
                any = true;
            }
        }
        any
    }

    /// 征兵到期结算：按 recruit_add 补兵、清伤兵、state 归 0。
    /// 返回是否有武将完成。
    pub fn finish_conscript_if_due(&mut self, now: u32) -> bool {
        let bing = self.build_level(30);
        let mut any = false;
        for h in self.heroes.iter_mut() {
            if h.state == 1 && h.recruit_end > 0 && h.recruit_end <= now {
                let max = hero_max_hp(h, bing);
                let floor = hero_base_hp(h).min(max);
                let cur = hero_eff_hp(h, max);
                let add = if h.recruit_add > 0 { h.recruit_add } else { max - cur };
                h.hp_cur = (cur + add).clamp(floor, max);
                h.wounded = (max - h.hp_cur).max(0);
                h.state = 0;
                h.recruit_end = 0;
                h.recruit_add = 0;
                any = true;
            }
        }
        any
    }

    /// 战斗结算：按原版表驱动 8 回合模拟器逐卡结算，返回战报快照。
    /// 多军地块（Lv6-9 两支守军军队）逐波各调一次：wave 选第几支守军军队；
    /// 攻方上一波的战后兵力经写回自然带入下一波（attacker_cards 读实时
    /// hp_cur），伤兵滚雪球、与「连打两支军队」的体感一致。
    ///
    /// 输入全部来自客户端内嵌表：攻方 DB_hero 五维 base/grow + 玩家加点 +
    /// 已学技能；守方 DB_team → DB_team_hero 的成品攻防/兵力/技能（按地块
    /// 对应 teamid 取）；技能触发率来自 DB_skill、效果强度来自
    /// DB_skill_detail、兵种克制来自 DB_hero_type_restrict。客户端不存在
    /// 战斗计算器，普攻主体/胜负阈值属服务端权威，按原版字段合理近似。
    /// 生成的 report 原子串随快照固化：回合、普攻、技能名、技能伤害、
    /// 治疗、逐卡战损、胜负在战斗当刻写死，不会随后续升级漂移。
    pub fn settle_battle(&mut self, now: u32, team: i32, wid: i32, wave: usize) -> BattleRecord {
        let (mut atk, uids, _floors) = attacker_cards(self, team);
        let mut def = defender_cards(wid, wave);
        let gd = GameData::get();

        // 累计伤兵（6p 总伤兵）从上一场同英雄的快照继承，避免每次打完都清零。
        let mut prev_wounded: HashMap<i32, i32> = HashMap::new();
        for rec in self.battles.iter().rev() {
            for c in &rec.atk {
                prev_wounded.entry(c.hero_id).or_insert(c.wounded_total);
            }
        }
        let bing = self.build_level(30);
        let mut fighters: Vec<battle::Fighter> = Vec::with_capacity(6);
        for (i, c) in atk.iter().enumerate() {
            let h = uids
                .get(i)
                .and_then(|uid| self.heroes.iter().find(|hero| hero.uid == *uid));
            let (attack, defense, intel, speed) = h
                .and_then(|h| gd.battle_hero(h.hero_id).map(|b| (h, b)))
                .map(|(h, b)| {
                    let lv = (h.level - 1).max(0);
                    (
                        (b.attack_base + b.attack_grow * lv) / 100 + h.attack_add,
                        (b.defence_base + b.defence_grow * lv) / 100 + h.defence_add,
                        (b.intel_base + b.intel_grow * lv) / 100 + h.intel_add,
                        (b.speed_base + b.speed_grow * lv) / 100 + h.speed_add,
                    )
                })
                .unwrap_or((40, 40, 40, 40));
            let skills = h.map(|h| parse_hero_skills(&h.skill)).unwrap_or_default();
            fighters.push(battle::Fighter {
                slot: i as i32 + 1,
                hero_id: c.hero_id,
                level: c.level,
                hero_type: c.hero_type,
                hp: c.hp_before,
                wounded_total: prev_wounded.get(&c.hero_id).copied().unwrap_or(0),
                attack,
                defense,
                intellect: intel,
                speed,
                skills,
            });
        }

        let land = crate::land::land_def(wid);
        let team_id = land.garrison_team_ids.get(wave).copied().unwrap_or(0);
        let indexes: Vec<i32> = gd
            .team(team_id)
            .map(|t| t.indexes.iter().copied().filter(|ix| *ix > 0).collect())
            .unwrap_or_default();
        for (j, c) in def.iter().enumerate() {
            let th = indexes.get(j).and_then(|ix| gd.team_hero(*ix));
            let (attack, defense, intel, speed) = th
                .map(|t| (t.attack / 100, t.defense / 100, t.intelligence / 100, t.speed / 100))
                .unwrap_or((40, 40, 40, 40));
            let skills = th
                .map(|t| t.skills.iter().copied().filter(|(id, _)| *id > 0).collect())
                .unwrap_or_default();
            fighters.push(battle::Fighter {
                slot: j as i32 + 4,
                hero_id: c.hero_id,
                level: c.level,
                hero_type: c.hero_type,
                hp: c.hp_before,
                wounded_total: c.wounded_total,
                attack,
                defense,
                intellect: intel,
                speed,
                skills,
            });
        }
        let n_atk = fighters.len() - def.len();
        let seed = (now as u64)
            ^ ((wid as u64) << 17)
            ^ ((team as u64) << 40)
            ^ ((wave as u64) << 3);
        let out = battle::simulate(&fighters[..n_atk], &fighters[n_atk..], seed);

        for (i, c) in atk.iter_mut().enumerate() {
            c.hp_after = out.hp_after[i];
            c.wounded = out.wounded[i];
            c.wounded_total = out.wounded_total[i];
        }
        for (j, c) in def.iter_mut().enumerate() {
            let k = n_atk + j;
            c.hp_after = out.hp_after[k];
            c.wounded = out.wounded[k];
            c.wounded_total = out.wounded_total[k];
        }
        // 写回武将状态：兵力、伤兵、重伤标记（只要参战就重伤）。
        // 客户端卡牌保底 level*100 兵（hero_base_hp），战报里则是真实战损。
        for (i, uid) in uids.iter().enumerate() {
            if let Some(h) = self.heroes.iter_mut().find(|h| h.uid == *uid) {
                let max = hero_max_hp(h, bing);
                h.hp_cur = atk[i].hp_after.clamp(hero_base_hp(h).min(max), max);
                h.wounded = (max - h.hp_cur).max(0);
                h.hurt_end = now.saturating_add(HURT_SECS);
            }
        }
        BattleRecord {
            battle_id: 0,
            wid,
            time: now,
            atk,
            def,
            won: out.won,
            report_body: Some(out.body),
        }
    }

    /// 重伤到期：清 hurtEndTime（客户端只判 != 0，不判时间）。
    pub fn clear_hurt_if_due(&mut self, now: u32) -> bool {
        let mut any = false;
        for h in self.heroes.iter_mut() {
            if h.hurt_end > 0 && h.hurt_end <= now {
                h.hurt_end = 0;
                any = true;
            }
        }
        any
    }

    pub fn build_level(&self, id: i32) -> i32 {
        self.builds
            .iter()
            .find(|(b, _)| *b == id)
            .map(|(_, l)| *l)
            .unwrap_or(0)
    }

    pub fn set_build_level(&mut self, id: i32, lv: i32) {
        let lv = lv.clamp(0, 20);
        if let Some(e) = self.builds.iter_mut().find(|(b, _)| *b == id) {
            e.1 = lv;
        } else if id > 0 {
            self.builds.push((id, lv));
            self.builds.sort_by_key(|(b, _)| *b);
        }
    }

    pub fn city_effect(&self) -> CityEffect {
        // 客户端从不自己算 army_max：ArmyListInCityManager / ArmyLocManager /
        // ArmyDragManager 直接读 Tb_build_effect_city 的成品列，服务端必须按
        // 设施等级汇总好。换算规则来自 DB_build_cost（反汇编已确认）：
        //   兵站 40: 4001..4005 -> "401,1;".."401,5;"   => army_max
        //            4003 -> "402,1;"、4005 -> "402,2;"  => 征兵队列加成
        //   统帅厅 42: 4201..4205 -> "421,1;".."421,5;" => army_pos_front
        //   指挥所 44: 4401..4403 -> "442,5/10/15;"     => 额外 COST
        //   市政厅 10: 1001..1004 -> "441,50/55/60/65;" => 基础 COST
        // 旧实现错把市政厅 10 的等级当成队伍数（10:6 -> 5 队），于是出现
        // 「兵站 1 级、主城 5 支队伍」的自相矛盾。
        let barracks = self.build_level(40).clamp(0, build_max_level(40));
        let command = self.build_level(42).clamp(0, build_max_level(42));
        let hall = self.build_level(10).max(1);
        let hq = self.build_level(44).clamp(0, build_max_level(44));
        let army_max = barracks.clamp(1, ARMY_MAX_CITY);
        let army_pos_front = command.min(army_max);
        // UserCityUtil.getCityCostNums = (ARMY_COST_MAX_INIT + army_cost_max)/10，
        // ARMY_COST_MAX_INIT=0，所以这里以「十分之一 COST」为单位下发。
        let hall_cost = 50 + 5 * (hall - 1).max(0);
        let army_cost_max = (hall_cost + 5 * hq) * 10;
        let army_queue_add = if barracks >= 5 { 2 } else if barracks >= 3 { 1 } else { 0 };
        CityEffect {
            army_max,
            army_pos_front,
            army_cost_max,
            army_queue_add,
            // SJ(守军) 编队由 garrison_hero_cost!=0 开启，本服尚未实现该面板。
            garrison_hero_cost: 0,
            redif_max: 500,
        }
    }

    // 设施降级 / 统帅厅降级后，超出解锁范围的队伍与阵位自动撤军，
    // 卡片回到卡库（不删除武将），避免客户端残留幽灵队伍。
    pub fn trim_deploys(&mut self) -> usize {
        let eff = self.city_effect();
        let before = self.deploys.len();
        self.deploys.retain(|(slot, _)| {
            let team = slot / 10;
            let pos = slot % 10;
            (1..=eff.army_max).contains(&team)
                && (1..=3).contains(&pos)
                && (pos != 3 || team <= eff.army_pos_front)
        });
        before - self.deploys.len()
    }
}

// ---------------------------------------------------------------------------
// 主城设施升级队列
//
// 客户端 TechUpgradeDialog.setBuildState 读 Tb_build.state：
//   0=normal / 1=upgrade / 2=demolition，state=1 才显示 panel_upgrading；
// 倒计时与「立即完成」钻石花费都用 Tb_build.end_time - UserData.getServerTime()
// （unix 秒）。Tb_user_city.state 用 CommonData.cityState.building = 1。
// 所以服务端必须真的维护带起止时间的队列，收到 cmd 14 立刻改等级 = 秒升级。
// ---------------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildJob {
    pub build_id: i32,
    pub from_level: i32,
    pub to_level: i32,
    pub start: u64,
    pub end: u64,
    pub state: i32, // 1=升级中 / 2=拆除(降级)中
}

/// 升级耗时（秒）。默认 30 秒起、每级 +10 秒，能看清倒计时又不用久等；
/// STARDUST_BUILD_SECS 可整体覆盖（协议自测设 3 秒）。
pub fn build_duration(level: i32) -> u64 {
    if let Ok(v) = std::env::var("STARDUST_BUILD_SECS") {
        if let Ok(secs) = v.parse::<u64>() {
            return secs.max(1);
        }
    }
    30 + 10 * level.max(0) as u64
}

// ---------------------------------------------------------------------------
// 新手保护期 / 放弃土地倒计时
//
// 客户端没有「放弃耗时」的权威值：TerrainCountDown 用
// ConfigData.FIELD_DEL_TIME(=1800) 只画进度，真正的到期时间来自服务端下发的
// Tb_world_city.end_time。新手保护期同理：ConfigData.PROTECT_TIME_BORN
// (=172800) 只是客户端的说明文案用的常量，保护是否生效看
// Tb_world_city.protect_end_time / 2008 第 6 字段。
// ---------------------------------------------------------------------------
pub const PROTECT_TIME_BORN: u32 = 172800; // 48h 新手保护（主城保护区）
pub const FIELD_DEL_TIME: u32 = 1800; // 平时放弃资源地 30 分钟
pub const NEWBIE_FIELD_DEL_TIME: u32 = 300; // 新手期放弃更快：5 分钟

/// 放弃一块资源地需要的秒数。STARDUST_DROP_SECS 可整体覆盖（协议自测设 2 秒）。
pub fn drop_duration(novice: bool) -> u32 {
    if let Ok(v) = std::env::var("STARDUST_DROP_SECS") {
        if let Ok(secs) = v.parse::<u32>() {
            return secs.max(1);
        }
    }
    if novice {
        NEWBIE_FIELD_DEL_TIME
    } else {
        FIELD_DEL_TIME
    }
}

/// 兵营（CommonData.cityBuildDefine.bingying = 30）每级提供的兵力上限加成。
/// 客户端 HeroUtil.getHeroMaxHpInCommonArmy 的算法是
///   level * 100 + getHeroHpMaxAddByTechJinJie(advance, quality)   // 本版本恒 0
///   + DB_build_cost[3000 + 兵营等级].effect[0][1]
/// 1 级兵营时客户端面板显示「当前兵力 40/300」、可征 260，即 effect=200，
/// 服务端必须用同一套数字，否则征完兵客户端仍显示 100/300（差 200）。
pub fn bingying_hp_add(level: i32) -> i32 {
    match level {
        l if l <= 0 => 0,
        1 => 200,
        2 => 300,
        3 => 400,
        4 => 500,
        _ => 600,
    }
}

/// 武将「基础兵力」= 等级 * 100（1 级 100、升一级 +100）。
///
/// 这是**当前兵力的下限**，也是「这个武将本来该有多少人」：
/// 打输了、重伤了，兵力最多掉到基础值，绝不会掉成 40 这种碎数
/// （旧实现用 `上限 * 2 / 5`，1 级 100 上限算出来正好 40）。
/// 同时它还给征兵面板当「还差多少」的基准，所以必须和客户端一致。
pub fn hero_base_hp(h: &Hero) -> i32 {
    (h.level * 100).max(100)
}

/// 武将兵力上限（客户端 HeroUtil.getHeroMaxHpInCommonArmy）。
pub fn hero_max_hp(h: &Hero, bingying_level: i32) -> i32 {
    (hero_base_hp(h) + bingying_hp_add(bingying_level)).max(100)
}

/// 派生「客户端该看到的当前兵力」：夹在 [基础兵力, 上限] 之间。
///
/// h.hp_cur 为 0 只代表「还没算过」（老存档/刚招募），按基础兵力补齐；
/// 一旦有值就夹下限——这就是用户要的「无论伤得多重都保持 100 兵，
/// 不能突破成 40」：40 来自旧公式 `上限*2/5`，1 级上限 100 时正好 40。
pub fn hero_eff_hp(h: &Hero, max_hp: i32) -> i32 {
    let base = hero_base_hp(h).min(max_hp);
    let cur = if h.hp_cur > 0 { h.hp_cur } else { base };
    cur.clamp(base, max_hp)
}

fn builds_path(data_dir: &str) -> String {
    format!("{data_dir}/builds.txt")
}

// ---------------------------------------------------------------------------
// 出生时间（新手保护期起点）
//
// 客户端 ConfigData.PROTECT_TIME_BORN = 172800（48 小时），主城保护区的到期
// 时间由服务端算好下发（Tb_world_city.protect_end_time + 2008 第 6 字段）。
// 单独一个文件，避免后台「保存玩家」重写 characters.txt 时把新列丢掉。
// ---------------------------------------------------------------------------
fn newbie_path(data_dir: &str) -> String {
    format!("{data_dir}/newbie.txt")
}

fn read_born(data_dir: &str, account: &str) -> Option<u32> {
    for line in store::read_chars(&newbie_path(data_dir)).lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let mut it = l.split('\t');
        if it.next() != Some(account) {
            continue;
        }
        return it.next().and_then(|v| v.trim().parse().ok());
    }
    None
}

fn write_born(data_dir: &str, account: &str, born: u32) {
    let path = newbie_path(data_dir);
    let acct = account.to_string();
    let _ = store::update_chars(&path, move |cur| {
        let mut lines: Vec<String> = Vec::new();
        let mut touched = false;
        for l in cur.lines() {
            let l = l.trim_end();
            if l.trim().is_empty() || l.starts_with('#') {
                lines.push(l.to_string());
            } else if l.split('\t').next() == Some(acct.as_str()) {
                lines.push(format!("{acct}\t{born}"));
                touched = true;
            } else {
                lines.push(l.to_string());
            }
        }
        if !touched {
            lines.push(format!("{acct}\t{born}"));
        }
        lines.join("\n") + "\n"
    });
}

// ---------------------------------------------------------------------------
// 资源存量 / 势力状态（征兵消耗、捐献、建国标记）
//
// 与 newbie.txt 同样的思路：单独一个文件，后台「保存玩家」重写 characters.txt
// 时不会把这些运行时状态丢掉。
//   account \t wood \t stone \t iron \t food \t nation
// nation = 1 表示已在主城建立势力（NATION_ESTABLISH 成功）。
// ---------------------------------------------------------------------------
fn player_state_path(data_dir: &str) -> String {
    format!("{data_dir}/player_state.txt")
}

pub fn read_player_state(data_dir: &str, account: &str) -> Option<([i32; 4], bool)> {
    for line in store::read_chars(&player_state_path(data_dir)).lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        if f.first() != Some(&account) {
            continue;
        }
        let mut res = [RES_INIT; 4];
        for i in 0..4 {
            if let Some(v) = f.get(i + 1).and_then(|v| v.trim().parse::<i32>().ok()) {
                res[i] = v;
            }
        }
        let nation = f.get(5).map(|v| v.trim() == "1").unwrap_or(false);
        return Some((res, nation));
    }
    None
}

pub fn write_player_state(data_dir: &str, account: &str, res: &[i32; 4], nation: bool) {
    if account.is_empty() {
        return;
    }
    let path = player_state_path(data_dir);
    let acct = account.to_string();
    let line = format!(
        "{acct}\t{}\t{}\t{}\t{}\t{}",
        res[0], res[1], res[2], res[3], if nation { 1 } else { 0 }
    );
    let _ = store::update_chars(&path, move |cur| {
        let mut lines: Vec<String> = Vec::new();
        let mut touched = false;
        for l in cur.lines() {
            let t = l.trim_end();
            if t.trim().is_empty() || t.starts_with('#') {
                lines.push(t.to_string());
            } else if t.split('\t').next() == Some(acct.as_str()) {
                lines.push(line.clone());
                touched = true;
            } else {
                lines.push(t.to_string());
            }
        }
        if !touched {
            lines.push(line.clone());
        }
        lines.join("\n") + "\n"
    });
}

// 钻石余额（AttrUser.diamondCur）：data/diamond.txt，一行 account \t value。
// 单独文件的原因和 player_state.txt 一样——后台「保存玩家」按固定列重写
// characters.txt，新增列会被丢掉。
fn diamond_path(data_dir: &str) -> String {
    format!("{data_dir}/diamond.txt")
}

fn read_diamond(data_dir: &str, account: &str) -> Option<i32> {
    for line in store::read_chars(&diamond_path(data_dir)).lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        if f.first() != Some(&account) {
            continue;
        }
        return f.get(1).and_then(|v| v.trim().parse::<i32>().ok());
    }
    None
}

fn write_diamond(data_dir: &str, account: &str, value: i32) {
    if account.is_empty() {
        return;
    }
    let path = diamond_path(data_dir);
    let acct = account.to_string();
    let line = format!("{acct}\t{value}");
    let _ = store::update_chars(&path, move |cur| {
        let mut lines: Vec<String> = Vec::new();
        let mut touched = false;
        for l in cur.lines() {
            let t = l.trim_end();
            if t.trim().is_empty() || t.starts_with('#') {
                lines.push(t.to_string());
            } else if t.split('\t').next() == Some(acct.as_str()) {
                lines.push(line.clone());
                touched = true;
            } else {
                lines.push(t.to_string());
            }
        }
        if !touched {
            lines.push(line.clone());
        }
        lines.join("\n") + "\n"
    });
}

// ---------------------------------------------------------------------------
// 战报快照持久化（data/battles.txt）：append-only 历史，battleId 永不重排。
//   account \t battleId \t wid \t time \t atkCards \t defCards
// 独立文件的原因和 newbie.txt / player_state.txt 一样：后台「保存玩家」
// 会把 characters.txt 按固定列重写，任何新增列都会被丢掉。
// ---------------------------------------------------------------------------
fn battles_path(data_dir: &str) -> String {
    format!("{data_dir}/battles.txt")
}

fn read_battles(data_dir: &str, account: &str) -> Vec<BattleRecord> {
let mut v: Vec<BattleRecord> = store::read_chars(&battles_path(data_dir))
.lines()
.filter_map(|l| BattleRecord::from_line(l.trim(), account))
.collect();
// 旧档迁移：早期战报把守军写成「3 张相同卡 + 兵力均分」，连 Lv1 地也是
// 3 张 200 兵的变异者（正确的 Lv1 是 1 张 120 兵）。守军卡与每卡兵力都
// 由 land_def() 按地等级派生，旧快照与之不符时直接重建，否则战报守军
// 会和地图 tooltip / 地块详情完全对不上——这就是「地块兵力完全是乱的」。
// 判据：3 张卡 hero_id 全同。GARRISON_TEAMS 里没有任何一支队伍有 3 张
// 同卡（Lv9 teamid 19009 最多 2 张同卡），所以只会命中旧快照。
for rec in v.iter_mut() {
if rec.def.len() == 3 && rec.def.iter().all(|c| c.hero_id == rec.def[0].hero_id) {
rec.def = defender_cards(rec.wid, 0);
}
}
v.sort_by_key(|b| b.battle_id);
v
}

pub(crate) fn append_battle(data_dir: &str, account: &str, rec: &BattleRecord) {
    let path = battles_path(data_dir);
    let line = rec.to_line(account);
    let _ = store::update_chars(&path, move |cur| {
        let mut s = cur.to_string();
        if !s.is_empty() && !s.ends_with('\n') {
            s.push('\n');
        }
        s.push_str(&line);
        s.push('\n');
        s
    });
}

/// 客户端 wire 技能串 "200001,1;200002,2;" → (skillId, level)。
pub(crate) fn parse_hero_skills(raw: &str) -> Vec<(i32, i32)> {
    raw.split(';')
        .filter_map(|part| {
            let mut f = part.split(',');
            let id = f.next()?.trim().parse::<i32>().ok()?;
            let lv = f.next().and_then(|x| x.trim().parse::<i32>().ok()).unwrap_or(1);
            if id > 0 { Some((id, lv)) } else { None }
        })
        .collect()
}

// 攻方出征队伍按阵位排卡（最多 3 张）。返回 (cards, uids, floors)：
// uids/floors 只覆盖真实武将（前段），补位卡没有对应武将。
// 详情面板固定读 3 个阵位（m_arrHeroName[1..3]），缺卡补 0 兵空卡，
// 否则客户端读 undefined 直接 TypeError，战报面板打不开。
pub(crate) fn attacker_cards(user: &UserCtx, team: i32) -> (Vec<BattleCard>, Vec<i32>, Vec<i32>) {
    let bing = user.build_level(30);
    let mut slots: Vec<(i32, i32)> = user
        .deploys
        .iter()
        .filter(|(s, _)| s / 10 == team)
        .copied()
        .collect();
    slots.sort_by_key(|(s, _)| *s);
    slots.truncate(3);
    let mut cards = Vec::new();
    let mut uids = Vec::new();
    let mut floors = Vec::new();
    for (_, uid) in &slots {
        if let Some(h) = user.heroes.iter().find(|h| h.uid == *uid) {
            let max = hero_max_hp(h, bing);
            let hp = hero_eff_hp(h, max);
            cards.push(BattleCard {
                hero_id: h.hero_id,
                level: h.level,
                advance: h.advance,
                awake: h.awake_state,
                hero_type: h.hero_type,
                hp_before: hp,
                hp_after: 0,
                wounded: 0,
                // 累计战斗伤兵（6p wounded_soldier「总伤兵」）：从 0 起累加
                // 各场损失。用户红线「总伤兵要与战果成比例」——不能用
                // 容量缺口 max-hp（兵营加成后 1 级将是 200，未打一仗先挂
                // 200 伤兵，又是「兵力是纸糊的吗」）。征兵补员池是
                // Hero.wounded（max-hp_cur，另一套语义），不进战报。
                wounded_total: 0,
            });
            uids.push(*uid);
            floors.push(hero_base_hp(h).min(max));
        }
    }
    while cards.len() < 3 {
        cards.push(BattleCard {
            hero_id: 100003,
            level: 0,
            advance: 0,
            awake: 0,
            hero_type: 1,
            hp_before: 0,
            hp_after: 0,
            wounded: 0,
            wounded_total: 0,
        });
        floors.push(0);
    }
    (cards, uids, floors)
}

// 某一波守军军队的战斗快照卡（wave 从 0 起）。多军地块（Lv6-9 按客户端
// DB_army_count 部署 2 支，即面板「守军强度 Lv.X x2」）逐波各打一支；
// 每卡兵力 = GARRISON_HP_PER_CARD[地等级]。
// 旧实现把同一张卡复制 3 份、总兵力均分成 66/68 这种碎数，且与原版
// DB_army_team 的队伍池完全不符——玩家反馈「卡牌兵力不对劲」正是此因。
fn defender_cards(wid: i32, wave: usize) -> Vec<BattleCard> {
    let def = crate::land::land_def(wid);
    let per = crate::land::GARRISON_HP_PER_CARD[((def.level - 1) as usize).min(8)];
    let army = def
        .garrison_armies
        .get(wave)
        .or_else(|| def.garrison_armies.last())
        .copied()
        .unwrap_or([(0, 0, 0, 0); 3]);
    army
        .iter()
        .filter(|c| c.0 > 0)
        .map(|c| BattleCard {
            hero_id: c.0,
            level: c.1,
            advance: c.2,
            awake: 0,
            hero_type: c.3,
            hp_before: per,
            hp_after: 0,
            wounded: per,
            wounded_total: per,
        })
        .collect()
}

// 旧档迁移：没有 battles.txt 时按已占土地合成历史快照（只保战报列表不丢，
// 不动当前兵力/伤兵），battleId = 占地下标 + 1，与旧版表行对齐。
// 攻方取实际出征最多的那支队伍；战后 = 战前、伤兵 0（历史细节不可考）。
fn synth_battle_record(user: &UserCtx, battle_id: i32, wid: i32, time: u32) -> BattleRecord {
    let mut best: (Vec<BattleCard>, Vec<i32>, Vec<i32>) = (Vec::new(), Vec::new(), Vec::new());
    for t in 1..=5 {
        let c = attacker_cards(user, t);
        if c.1.len() > best.1.len() {
            best = c;
        }
    }
    let mut atk = best.0;
    for c in atk.iter_mut() {
        c.hp_after = c.hp_before;
        c.wounded = 0;
        c.wounded_total = 0;
    }
    // 守军保持 defender_cards 的击溃预置：战后 0、伤兵=全部（迁移记录取
    // 第 1 波军队；多军地块的历史细节不可考）。
    // 旧迁移写成「战后=战前、伤兵 0」，用户看到「胜利掠夺成功」的战报
    // 里守军毫发无损，正是「战后兵力不对」的来源。
    let def = defender_cards(wid, 0);
    BattleRecord { battle_id, wid, time, atk, def, won: true, report_body: None }
}

fn build_queue_path(data_dir: &str) -> String {
    format!("{data_dir}/build_queue.txt")}

// account \t buildId:from:to:start:end:state
fn read_build_queue(data_dir: &str, account: &str) -> Option<BuildJob> {
    for line in store::read_chars(&build_queue_path(data_dir)).lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let mut it = l.split('\t');
        if it.next() != Some(account) {
            continue;
        }
        let f: Vec<i64> = it
            .next()
            .unwrap_or("")
            .split(':')
            .filter_map(|p| p.trim().parse().ok())
            .collect();
        if f.len() == 6 {
            return Some(BuildJob {
                build_id: f[0] as i32,
                from_level: f[1] as i32,
                to_level: f[2] as i32,
                start: f[3].max(0) as u64,
                end: f[4].max(0) as u64,
                state: f[5] as i32,
            });
        }
    }
    None
}

fn write_build_queue(data_dir: &str, account: &str, job: Option<&BuildJob>) {
    let path = build_queue_path(data_dir);
    let body = job
        .map(|j| {
            format!(
                "{}:{}:{}:{}:{}:{}",
                j.build_id, j.from_level, j.to_level, j.start, j.end, j.state
            )
        })
        .unwrap_or_default();
    let acct = account.to_string();
    let _ = store::update_chars(&path, move |cur| {
        let mut lines: Vec<String> = Vec::new();
        let mut touched = false;
        for l in cur.lines() {
            let l = l.trim_end();
            if l.trim().is_empty() || l.starts_with('#') {
                lines.push(l.to_string());
            } else if l.split('\t').next() == Some(acct.as_str()) {
                if !body.is_empty() {
                    lines.push(format!("{acct}\t{body}"));
                }
                touched = true;
            } else {
                lines.push(l.to_string());
            }
        }
        if !touched && !body.is_empty() {
            lines.push(format!("{acct}\t{body}"));
        }
        lines.join("\n") + "\n"
    });
}

fn read_builds(data_dir: &str, account: &str) -> Vec<(i32, i32)> {
    for line in store::read_chars(&builds_path(data_dir)).lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let mut it = l.split('\t');
        if it.next() != Some(account) {
            continue;
        }
        let rows: Vec<(i32, i32)> = it
            .next()
            .unwrap_or("")
            .split(';')
            .filter_map(|p| {
                let mut q = p.trim().split(':');
                Some((q.next()?.parse().ok()?, q.next()?.parse().ok()?))
            })
            .collect();
        if !rows.is_empty() {
            return rows;
        }
    }
    default_builds()
}

/// 训练状态落盘（exercise_cmd 各分支调用；UserCtx::save 也会带上它）。
pub(crate) fn save_exercise(user: &UserCtx, data_dir: &str) {
    crate::exercise::write_state(data_dir, &user.account, &user.exercise);
}

fn write_builds(data_dir: &str, account: &str, builds: &[(i32, i32)]) {
    let path = builds_path(data_dir);    let body = builds
        .iter()
        .map(|(b, l)| format!("{b}:{l}"))
        .collect::<Vec<_>>()
        .join(";");
    let acct = account.to_string();
    let _ = store::update_chars(&path, move |cur| {
        let mut lines: Vec<String> = Vec::new();
        let mut touched = false;
        for l in cur.lines() {
            let l = l.trim_end();
            if l.trim().is_empty() || l.starts_with('#') {
                lines.push(l.to_string());
            } else if l.split('\t').next() == Some(acct.as_str()) {
                lines.push(format!("{acct}\t{body}"));
                touched = true;
            } else {
                lines.push(l.to_string());
            }
        }
        if !touched {
            lines.push(format!("{acct}\t{body}"));
        }
        lines.join("\n") + "\n"
    });
}

impl UserCtx {
    pub fn new() -> Self {
        UserCtx {
            account: String::new(),
            user_id: 10001,
            // 主界面势力名、战报 attackName 都直接渲染这个字段，默认值要保持中文
            name: "本地领主".into(),
            region: 1,
            city_x: DEFAULT_CITY_X,
            city_y: DEFAULT_CITY_Y,
            guide: 0,
            level: 1,
            has_char: false,
            lands: Vec::new(),
            born: 0,
            deploys: Vec::new(),
            heroes: Vec::new(),
            skill_value: 1200,
            skills: Vec::new(),
            remove_heroes: Vec::new(),
            remove_skills: Vec::new(),
            banned: false,
            reports_read: 0,
            battles: Vec::new(),
            conscripted: false,
            builds: default_builds(),
            build_job: None,
            res: [RES_INIT; 4],
            nation: false,
            guild_id: 0,
            marches: Vec::new(),
            exercise: crate::exercise::ExerciseState::default(),
            tax: crate::tax::TaxState::default(),
            diamond: 1000,
        }
    }

    pub fn city_wid(&self) -> i32 {
        self.city_x * 10000 + self.city_y
    }

    // <data_dir>/characters.txt:
    // account \t user_id \t name \t region \t x \t y \t guide \t level \t lands \t deploys \t heroes \t banned \t reports_read
    fn load(&mut self, account: &str, data_dir: &str, cfg: &Config) {
        self.account = account.to_string();
        self.diamond = read_diamond(data_dir, account).unwrap_or(1000);
        let text = store::read_chars(&format!("{data_dir}/{CHARS_FILE}"));
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 7 || f[0] != account {
                continue;
            }
            self.user_id = f[1].parse().unwrap_or(self.user_id);
            self.name = f[2].to_string();
            self.region = f[3].parse().unwrap_or(self.region);
            self.city_x = f[4].parse().unwrap_or(self.city_x);
            self.city_y = f[5].parse().unwrap_or(self.city_y);
            self.guide = f[6].parse().unwrap_or(0);
            self.level = f.get(7).and_then(|v| v.parse().ok()).unwrap_or(1);
            self.banned = f.get(11).map(|v| v.trim() == "1").unwrap_or(false);
            // col 13: 已读战报数（cmd 10/11/91 推进；旧档没有该列时默认 0）
            self.reports_read = f.get(12).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
            // col 9: occupied land wids "wid" / "wid:protect_end" /
            // "wid:protect_end:drop_end", ';' separated. 第三段是放弃倒计时的
            // 到期时间（0/缺省 = 正常状态），旧档没有该段时按 0 处理。
            self.lands = f
                .get(8)
                .unwrap_or(&"")
                .split(';')
                .filter_map(|s| {
                    let mut it = s.trim().split(':');
                    let wid: i32 = it.next()?.parse().ok()?;
                    let prot: u32 = it.next().and_then(|p| p.parse().ok()).unwrap_or(0);
                    let del: u32 = it.next().and_then(|p| p.parse().ok()).unwrap_or(0);
                    Some((wid, prot, del))
                })
                .collect();
            self.deploys = f
                .get(9)
                .unwrap_or(&"")
                .split(';')
                .filter_map(|s| {
                    let mut it = s.trim().split(':');
                    let a = it.next()?.parse().ok()?;
                    let b = it.next()?.parse().ok()?;
                    Some((a, b))
                })
                .collect();
            // 旧档把 slot 当成「部队编号 1..3」，新模型是 team*10+pos
            // (1=后排 base / 2=中排 middle / 3=前排 front)。迁移到后排位。
            self.deploys = self
                .deploys
                .iter()
                .map(|(s, h)| if *s > 0 && *s < 10 { (s * 10 + 1, *h) } else { (*s, *h) })
                .collect();
            self.builds = read_builds(data_dir, account);
            self.build_job = read_build_queue(data_dir, account);
            // 出生时间：新手保护期的起点。旧账号没有记录时按「本次登录」补写，
            // 这样老存档也能立刻拿到 48h 主城保护（否则主城永远没有保护区）。
            self.born = match read_born(data_dir, account) {
                Some(t) => t,
                None => {
                    let now = now_u32();
                    write_born(data_dir, account, now);
                    now
                }
            };
            // 资源存量 / 势力标记：单独文件，登录时读回；没有记录就按初始值
            // 建一份（老存档也能立刻征兵）。
            match read_player_state(data_dir, account) {
                Some((res, nation)) => {
                    self.res = res;
                    self.nation = nation;
                }
                None => {
                    self.res = [RES_INIT; 4];
                    self.nation = false;
                    write_player_state(data_dir, account, &self.res, self.nation);
                }
            }
            // 所属公会：从 user_guild.txt 读回（guild 模块管理的独立文件）。
            crate::guild::init(data_dir);
            self.guild_id = crate::guild::guild_id_of(data_dir, account);
            // 训练状态：data/exercise.txt（无记录时保持 default，首次访问
            // 训练功能时按 EX_INIT_ID 初始化）。
            self.exercise = crate::exercise::read_state(data_dir, account);
            // 税收状态：data/tax.txt（无记录时保持 default）。每日次数/条目
            // 按 GMT0:00 归零，登录时先重置一次。
            self.tax = crate::tax::read_state(data_dir, account);
            self.tax.daily_reset(now_u32());
            // col 11: owned heroes; entries ';' separated. Old saves carry
            // "uid:heroId:level:advance:type"; new ones append
            // ":skill:pointLeft:awake:lock:attackAdd:defenceAdd:destroyAdd:intelAdd:speedAdd"
            // （skill_raw 内部用 '|' 分隔技能条目，避免与行分隔符 ';' 冲突）
            let mut dirtied = false;
            // 离线/重启期间到期的设施任务：登录时补结算，否则客户端会一直
            // 停在「升级中 0 秒」而等级永不变化。
            if self.finish_build_if_due(unix_now()) {
                dirtied = true;
            }
            self.heroes = f
                .get(10)
                .unwrap_or(&"")
                .split(';')
                .filter_map(|s| {
                    let parts: Vec<&str> = s.trim().split(':').collect();
                    if parts.len() < 5 {
                        return None;
                    }
                    let nums: Vec<i32> = parts.iter().take(5).map(|p| p.parse().unwrap_or(0)).collect();
                    // 持久化层用 '|' 分隔技能条目（避开行分隔符 ';'），
                    // 还原为客户端 wire 格式 ";" 结尾。
                    let skill = if parts.len() > 5 {
                        let raw = parts[5].replace('|', ";");
                        if raw.ends_with(';') || raw.is_empty() {
                            raw
                        } else {
                            format!("{raw};")
                        }
                    } else {
                        String::new()
                    };
                    // 旧档空技能：客户端进阶面板/材料列表对 heroSkillList[0]
                    // 直接取值，空列表 → TypeError，升阶界面打不开。
                    // 按招募规则补 skill_init 1 级。
                    let skill = if skill.is_empty() {
                        match GameData::get().hero(nums[1]) {
                            Some(b) => format!("{},1;", b.skill_init),
                            None => skill,
                        }
                    } else {
                        skill
                    };
                    Some(Hero {
                        uid: nums[0],
                        hero_id: nums[1],
                        level: nums[2],
                        advance: nums[3],
                        hero_type: nums[4],
                        skill,
                        point_left: parts.get(6).and_then(|p| p.parse().ok()).unwrap_or(0),
                        awake_state: parts.get(7).and_then(|p| p.parse().ok()).unwrap_or(0),
                        lock_state: parts.get(8).and_then(|p| p.parse().ok()).unwrap_or(0),
                        attack_add: parts.get(9).and_then(|p| p.parse().ok()).unwrap_or(0),
                        defence_add: parts.get(10).and_then(|p| p.parse().ok()).unwrap_or(0),
                        destroy_add: parts.get(11).and_then(|p| p.parse().ok()).unwrap_or(0),
                        intel_add: parts.get(12).and_then(|p| p.parse().ok()).unwrap_or(0),
                        speed_add: parts.get(13).and_then(|p| p.parse().ok()).unwrap_or(0),
                        state: parts.get(14).and_then(|p| p.parse().ok()).unwrap_or(0),
                        hp_cur: parts.get(15).and_then(|p| p.parse().ok()).unwrap_or(0),
                        recruit_end: parts.get(16).and_then(|p| p.parse().ok()).unwrap_or(0),
                        wounded: parts.get(17).and_then(|p| p.parse().ok()).unwrap_or(0),
                        recruit_add: parts.get(18).and_then(|p| p.parse().ok()).unwrap_or(0),
                        hurt_end: parts.get(19).and_then(|p| p.parse().ok()).unwrap_or(0),
                        // 体力：旧档没有这一列时按满体力补（老存档里英雄本来就是
                        // 永远满体力，直接沿用比按 0 开始更贴近原体验）。
                        energy: parts
                            .get(20)
                            .and_then(|p| p.parse().ok())
                            .filter(|e| *e >= 0)
                            .unwrap_or(ENERGY_MAX),
                    })
                })
                .collect();
            // col 14: 技能经验（旧档缺省 1200）
            self.skill_value = f.get(13).and_then(|v| v.trim().parse().ok()).unwrap_or(1200);
            // col 15: 已研究技能 "uid:skillId:researchNum:learedNum:progress:type;..."
            let skill_col = f.get(14).unwrap_or(&"");
            self.skills = skill_col
                .split(';')
                .filter_map(|s| {
                    let it: Vec<i32> = s.trim().split(':').filter_map(|p| p.parse().ok()).collect();
                    if it.len() == 6 {
                        Some(UserSkill {
                            uid: it[0],
                            skill_id: it[1],
                            research_num: it[2],
                            leared_num: it[3],
                            progress: it[4],
                            skill_type: it[5],
                        })
                    } else {
                        None
                    }
                })
                .collect();
            // 旧档（无技能列）补一套基础技能：六个 base skill，researchNum=1，
            // progress=100（可直接研习/学习）。
            if self.skills.is_empty() && skill_col.trim().is_empty() {
                self.seed_base_skills();
                dirtied = true;
            }
            self.has_char = true;
            // 跳过新手指导：login 携带的 newbieGuide >= PHASE_FINISH(15) 后
            // 客户端 NewGuideManager 不再进入（UserData.isNewbieTaskFinished）。
            if skip_guide(cfg) && self.guide < 15 {
                self.guide = 15;
                dirtied = true;
                log_line(&format!(
                    "[skip-guide] account {} guide forced to 15",
                    self.account
                ));
            }
            // 设施等级决定可编队数：旧档里可能存在兵站降级后越界的队伍，
            // 登录时按当前兵站/统帅厅等级撤军，卡片回到卡库（不删除）。
            if self.trim_deploys() > 0 {
                dirtied = true;
            }
            // 战报快照：单独存 data/battles.txt。旧档没有快照时按已占土地
            // 合成迁移记录（battleId=占地下标+1，与旧版表行对齐），升级后
            // 战报列表不丢历史；之后每场战斗 append 新记录，battleId 递增。
            self.battles = read_battles(data_dir, account);
            if self.battles.is_empty() && !self.lands.is_empty() {
                let lands = self.lands.clone();
                for (i, (wid, _, _)) in lands.iter().enumerate() {
                    // 合成记录的时间用当前时间：旧档的 protect_end 已不再是
                    // 「占领时刻 + 3600」（占领不再赠免战），不能再反推。
                    let rec = synth_battle_record(self, i as i32 + 1, *wid, now_u32());
                    append_battle(data_dir, &self.account, &rec);
                    self.battles.push(rec);
                }
                log_line(&format!(
                    "[migrate] account {} synthesized {} battle snapshot(s)",
                    account,
                    self.battles.len()
                ));
            }
            // 旧版占领会写 protect_end = 占领时刻 + 3600，客户端扫荡分支
            // （MapSelect_Round，OP_TYPE 4）只看 protect_end_time 是否大于
            // serverTime 就弹 errorTable_218，已占地块永远扫不了。该规则
            // 已删除，这里把旧档残留的时间戳一次性清零；migrations.txt 做
            // 幂等标记，将来若有真实保护来源（坚守/放弃保护等）不会被误清。
            let mig_path = format!("{data_dir}/migrations.txt");
            let migrated = store::read_chars(&mig_path)
                .lines()
                .any(|l| l.trim() == "no_conquer_protect");
            if !migrated {
                let cleared = self.lands.iter().filter(|(_, p, _)| *p > 0).count();
                for l in self.lands.iter_mut() {
                    l.1 = 0;
                }
                let _ = store::update_chars(&mig_path, |cur| {
                    let mut s = cur.to_string();
                    if !s.is_empty() && !s.ends_with('\n') {
                        s.push('\n');
                    }
                    s.push_str("no_conquer_protect\n");
                    s
                });
                if cleared > 0 {
                    dirtied = true;
                    log_line(&format!(
                        "[migrate] account {} cleared {} stale land protect_end (conquer no longer grants truce)",
                        account, cleared
                    ));
                }
            }
            if dirtied {
                self.save(data_dir);
            }
            return;
        }
    }

    // 新账号/新角色的默认技能：六个 base skill（200001-200006，DB_skill 中
    // skill_type=3），researchNum=1，progress=100（视为已完成研究）。
    fn seed_base_skills(&mut self) {
        for (i, id) in [200001, 200002, 200003, 200004, 200005, 200006].iter().enumerate() {
            self.skills.push(UserSkill {
                uid: (i + 1) as i32,
                skill_id: *id,
                research_num: 1,
                leared_num: 0,
                progress: 100,
                skill_type: 3,
            });
        }
    }

    pub(crate) fn save(&self, data_dir: &str) {
        let path = format!("{data_dir}/{CHARS_FILE}");
        store::ensure_chars(&path);
        let row = self.row();
        let account = self.account.clone();
        if !self.account.is_empty() {
            write_builds(data_dir, &self.account, &self.builds);
            write_build_queue(data_dir, &self.account, self.build_job.as_ref());
            crate::exercise::write_state(data_dir, &self.account, &self.exercise);
            write_diamond(data_dir, &self.account, self.diamond);
        }
        // One locked read-modify-write: the admin UI rewrites the same file
        // from another thread, so a separate read then write would drop
        // whichever side persisted last.
        if let Err(e) = store::update_chars(&path, move |cur| {
            let mut lines: Vec<String> = Vec::new();
            let mut replaced = false;
            for line in cur.lines() {
                let line = line.trim_end();
                let acc = line.split('\t').next().unwrap_or("");
                if !line.trim().is_empty() && !line.starts_with('#') && acc == account {
                    lines.push(row.clone());
                    replaced = true;
                } else {
                    lines.push(line.to_string());
                }
            }
            if !replaced {
                lines.push(row.clone());
            }
            lines.join("\n") + "\n"
        }) {
            log_line(&format!("save FAILED {path}: {e}"));
        }
    }

    fn row(&self) -> String {
        let name = self.name.replace(['\t', '\n', '\r'], " ");
        let lands = self
            .lands
            .iter()
            .map(|(w, p, d)| {
                // 只在有值时补段：wid / wid:protect / wid:protect:drop_end
                if *d > 0 {
                    format!("{w}:{p}:{d}")
                } else if *p > 0 {
                    format!("{w}:{p}")
                } else {
                    w.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(";");
        let deploys = self
            .deploys
            .iter()
            .map(|(s, h)| format!("{s}:{h}"))
            .collect::<Vec<_>>()
            .join(";");
        let heroes = self
            .heroes
            .iter()
            .map(|h| {
                // 技能条目持久化时改用 '|' 分隔，避免与条目的 ';' 冲突。
                let skill_raw = h.skill.replace(';', "|");
                format!(
                    "{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}",
                    h.uid, h.hero_id, h.level, h.advance, h.hero_type, skill_raw, h.point_left, h.awake_state,
                    h.lock_state, h.attack_add, h.defence_add, h.destroy_add, h.intel_add, h.speed_add,
                    h.state, h.hp_cur, h.recruit_end, h.wounded, h.recruit_add, h.hurt_end, h.energy
                )
            })
            .collect::<Vec<_>>()
            .join(";");
        let skills = self
            .skills
            .iter()
            .map(|s| format!("{}:{}:{}:{}:{}:{}", s.uid, s.skill_id, s.research_num, s.leared_num, s.progress, s.skill_type))
            .collect::<Vec<_>>()
            .join(";");
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.account, self.user_id, name, self.region, self.city_x, self.city_y, self.guide, self.level, lands, deploys, heroes,
            if self.banned { "1" } else { "0" },
            self.reports_read,
            self.skill_value,
            skills
        )
    }
}

pub fn bind_game(cfg: &Config) -> std::io::Result<TcpListener> {
    let addr = format!("{}:{}", cfg.bind, cfg.game_port);
    let l = TcpListener::bind(&addr)?;
    l.set_nonblocking(true)?;
    log_line(&format!(
        "[srv#{}] game TCP listening on {addr}, advertising {}:{}",
        cfg.instance_id, cfg.advertise_host, cfg.advertise_port
    ));
    Ok(l)
}

/// Accept loop for one bound game listener. Returns when `stop` is set, which
/// is how the admin UI shuts a single 区服 down without touching the others.
pub fn serve(l: TcpListener, cfg: Arc<Config>, shared: Arc<Shared>, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::Relaxed) {
        match l.accept() {
            Ok((s, _)) => {
                let cfg = cfg.clone();
                let shared = shared.clone();
                let stop = stop.clone();
                std::thread::spawn(move || {
                    let peer = s
                        .peer_addr()
                        .unwrap_or_else(|_| "0.0.0.0:0".parse().unwrap());
                    // Ok(true) = 该连接真正收发过数据；Ok(false) = 连接建立后立刻断开
                    // （多数是后台的健康探测），不写日志、不累计连接数、不记 peer。
                    match handle(s, peer, cfg, shared, stop) {
                        Ok(true) => log_line(&format!("[{peer}] client closed connection")),
                        Ok(false) => {}
                        Err(e) => log_line(&format!("[{peer}] connection error: {e}")),
                    }
                });
            }
            Err(ref e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            Err(e) => {
                log_line(&format!("[srv#{}] game accept failed: {e}", cfg.instance_id));
                break;
            }
        }
    }
    log_line(&format!(
        "[srv#{}] game TCP {}:{} stopped",
        cfg.instance_id, cfg.bind, cfg.game_port
    ));
}

/// 一条游戏 TCP 连接的统计守卫：只有收到过数据（首个字节）才计入
/// conn_active/conn_total；连接结束时配对递减。空连接（后台健康探测）不计数。
struct ConnStat {
    shared: Arc<Shared>,
    opened: bool,
}

impl ConnStat {
    fn mark_open(&mut self) {
        if !self.opened {
            self.opened = true;
            self.shared.note_conn_open();
        }
    }
}

impl Drop for ConnStat {
    fn drop(&mut self) {
        if self.opened {
            self.shared.note_conn_close();
        }
    }
}

/// 出征的到期结算。由 handle 主循环每轮调用，取代原先在 dispatch 里
/// `std::thread::sleep(8s)` ×2 的阻塞写法：那时整条连接的读循环停摆 16 秒，
/// 客户端 1.25s 一次的 cmd 10 战报轮询全部超时，界面弹「网络不给力」，
/// 玩家感知就是「队伍出征卡死」。
///   phase 0 到期：逐卡战斗结算 + 推 2008 占领视图 / 战报行 / 返程 AttrArmy
///   phase 1 到期：军队标消失、部队回城待命
/// 多支队伍按 slot 并存，同一 tick 内所有到期项一起结算，最后统一推一次带
/// 全部在途队伍 occ 的 attr 刷新；若逐队各推一次，后一次会把前一支队伍的
/// AttrArmy 行清成 state=0，行军路线就画不出来。
fn march_tick(s: &mut TcpStream, peer: &SocketAddr, cfg: &Config, user: &mut UserCtx) {
    let now = unix_now();
    // 倒序收集到期下标：phase 1 会 remove，倒序保证前面的下标不失效。
    let due: Vec<usize> = user
        .marches
        .iter()
        .enumerate()
        .filter(|(_, m)| now >= m.due)
        .map(|(i, _)| i)
        .collect();
    if due.is_empty() {
        return;
    }
    let home = user.city_wid();
    for idx in due.into_iter().rev() {
        let m = user.marches[idx];
        if m.phase != 0 {
            // 返程倒计时结束：该槽位 state=0、resideWid=主城，军队标消失。
            user.marches.remove(idx);
            log_line(&format!("[{peer}] army slot={} back home", m.slot));
            continue;
        }
        let (wid, army_id, slot) = (m.wid, m.army_id, m.slot);
        // 到达 → 打完仗：真实逐卡结算并落战斗快照（data/battles.txt）。
        // 多军地块（Lv6-9 按客户端 DB_army_count 部署 2 支守军军队，即地块
        // 详情「守军强度 Lv.X x2」承诺的军数）逐波各打一场、各出一条战报；
        // 攻方带伤进入下一波。战报列表/详情全部从快照生成：battleId 递增
        // （重复攻打同一地块也新增战报）、每卡兵力是本卡真实带兵量（不是
        // 全军总兵）、伤兵与战果成比例；武将按快照写回兵力/伤兵，参战一律
        // 标重伤（hurt_end），兵力保底 level*100。
        let waves = crate::land::land_def(wid).garrison_armies.len().max(1);
        let mut next_id = user.battles.iter().map(|b| b.battle_id).max().unwrap_or(0) + 1;
        for wave in 0..waves {
            let mut rec = user.settle_battle(now as u32, slot, wid, wave);
            rec.battle_id = next_id;
            next_id += 1;
            append_battle(&cfg.data_dir, &user.account, &rec);
            log_line(&format!(
                "[{peer}] battle at wid={wid} wave={}/{waves} battleId={} atk {}/{} wounded {} def {}/{} wounded {} (hurt {HURT_SECS}s)",
                wave + 1,
                rec.battle_id,
                rec.atk_hp(),
                rec.atk.iter().map(|c| c.hp_after).sum::<i32>(),
                rec.atk_wounded(),
                rec.def_hp(),
                rec.def.iter().map(|c| c.hp_after).sum::<i32>(),
                rec.def_wounded(),
            ));
            user.battles.push(rec);
        }
        user.save(&cfg.data_dir);
        for (push_cmd, push_json) in pushes_for(6, cfg) {
            let push_json =
                substitute_with(&push_json, user, cfg, &conquer_extra(user, wid, army_id));
            let gp = JsonCmd {
                cmd_id: push_cmd,
                json: push_json.clone().into_bytes(),
                pb: Vec::new(),
            };
            log_line(&format!("[{peer}] -> push GCJsonCmd cmd={push_cmd} json={push_json}"));
            let _ = send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)));
        }
        // 占领刚结束时把「每块领地一行 Tb_world_city + Tb_sys_world_res」重推
        // 一遍。此前只有登录 / 建筑命令 / 心跳会推 build_packet，新占的那块地
        // 要等重登才有明细行，资源面板虽然已经刷新，领地明细却还是旧的，
        // 看起来像「占了地加成没生效」。
        let packet = build_packet(user);
        let gp = JsonCmd { cmd_id: 90005, json: packet.clone().into_bytes(), pb: Vec::new() };
        log_line(&format!("[{peer}] -> push GCJsonCmd cmd=90005 json={packet}"));
        let _ = send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)));
        // 转入返程。resideWid=所属主城、targetWid=目标地块，两个阶段取值相同；
        // 客户端对 returning(4) 自行交换两者画回程（ArmySign: sign.from=
        // targetWid, sign.to=resideWid）。服务端若也交换，回程箭头会画反。
        user.marches[idx] = MarchState {
            wid,
            army_id,
            slot,
            phase: 1,
            due: now + MARCH_SECONDS,
        };
        log_line(&format!(
            "[{peer}] army slot={slot} returning to city {home} arrive={} (~{MARCH_SECONDS}s)",
            now + MARCH_SECONDS
        ));
    }
    // 统一刷新：send_attr_refresh 会按 user.marches 生成所有在途队伍的 occ，
    // 刚归位的槽位自然落成 state=0，未到期的其它队伍保持自己的行军状态。
    let _ = send_attr_refresh(s, peer, user);
}

fn handle(
    mut s: TcpStream,
    peer: SocketAddr,
    cfg: Arc<Config>,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
) -> std::io::Result<bool> {
    // 延迟到首个数据到达时再打日志：裸 TCP 健康探测连上后马上断开，不该产生噪声。
    // Accepted sockets are blocking; the short read timeout is what lets this
    // loop notice `stop` (the client's 30 s heartbeat still fits easily).
    let _ = s.set_nonblocking(false);
    let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(500)));
    let _ = s.set_nodelay(true);
    let mut user = UserCtx::new();
    let mut buf: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 8192];
    let mut stat = ConnStat {
        shared: shared.clone(),
        opened: false,
    };
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(stat.opened);
        }
        // 跨线程投递（HTTP 支付发货）：先按磁盘重载，避免内存里的旧钻石
        // 被后续心跳推送覆盖掉刚入账的数值。
        let queued = shared.drain_for(&user.account);
        if !queued.is_empty() {
            reload_from_disk(&mut user, &cfg);
            for raw in queued {
                log_line(&format!("[{peer}] <- TX queued {} bytes", raw.len()));
                if s.write_all(&raw).is_err() || s.flush().is_err() {
                    return Ok(stat.opened);
                }
            }
        }
        // 出征到期结算（行军 8s / 返程 8s）。放在 read 之前，保证即使客户端
        // 一直有包发来（read 不超时）也能按时结算。
        march_tick(&mut s, &peer, &cfg, &mut user);
        let n = match s.read(&mut tmp) {
            Ok(0) => return Ok(stat.opened),
            Ok(n) => n,
            Err(ref e) if e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::TimedOut => {
                // read 超时每 500ms 触发：即使客户端一个请求都不发，设施倒计时
                // 到期也要立刻结算并主动推 90005，否则界面会一直停在 0 秒。
                if user.finish_build_if_due(unix_now()) {
                    user.save(&cfg.data_dir);
                    let packet = build_packet(&user);
                    let gp = JsonCmd {
                        cmd_id: 90005,
                        json: packet.into_bytes(),
                        pb: Vec::new(),
                    };
                    let _ = send(&mut s, &peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)));
                    let _ = send_attr_refresh(&mut s, &peer, &mut user);
                    log_line(&format!("[{peer}] build queue finished (timer push)"));
                }
                continue
            }
            Err(e) => return Err(e),
        };
        if !stat.opened {
            log_line(&format!("[srv#{}] [{peer}] connected", cfg.instance_id));
            shared.note_peer(&peer.to_string());
        }
        stat.mark_open();
        buf.extend_from_slice(&tmp[..n]);
        loop {
            let h = match wire::peek_header(&buf) {
                Some(h) => h,
                None => break,
            };
            if h.body_len > wire::MAX_BODY {
                log_line(&format!("[{peer}] bad body_len {}", h.body_len));
                return Ok(stat.opened);
            }
            let total = wire::HEADER + h.body_len;
            if buf.len() < total {
                break;
            }
            let mut raw = buf[..total].to_vec();
            buf.drain(..total);
            wire::mask(&mut raw);
            let pkt = Packet { id: h.id, flags: h.flags, body: raw[wire::HEADER..].to_vec() };
            log_packet(&peer, &pkt);
            dispatch(&mut s, &peer, &cfg, &shared, &mut user, pkt)?;
        }
    }
}

fn dispatch(
    s: &mut TcpStream,
    peer: &SocketAddr,
    cfg: &Config,
    shared: &Shared,
    user: &mut UserCtx,
    pkt: Packet,
) -> std::io::Result<()> {
    match pkt.id {
        wire::CL_ASK_LOGIN => {
            let info = match pkt.body.split_first() {
                Some((len, rest)) => {
                    let n = *len as usize;
                    String::from_utf8_lossy(&rest[..n.min(rest.len())]).to_string()
                }
                None => String::new(),
            };
            let account = parse_account(&info);
            if !account.is_empty() {
                shared.remember(&account);
            }
            user.load(&account, &cfg.data_dir, cfg);
            log_line(&format!(
                "[{peer}] CLAskLogin login_info={info:?} account={} has_char={} name={:?} region={} guide={}",
                user.account, user.has_char, user.name, user.region, user.guide
            ));
            send(s, peer, lc_ret_char_login(cfg, user))?;
        }
        wire::CG_CONNECT => {
            let hex: String = pkt.body.iter().map(|b| format!("{b:02x}")).collect();
            log_line(&format!("[{peer}] CGConnect body={hex}"));
            if user.account.is_empty() {
                if let Some(acc) = shared.last() {
                    user.load(&acc, &cfg.data_dir, cfg);
                    log_line(&format!(
                        "[{peer}] CGConnect resumed account={} has_char={} name={:?} region={} city={},{} guide={}",
                        user.account, user.has_char, user.name, user.region, user.city_x, user.city_y, user.guide
                    ));
                }
            }
            for id in login_cmd_ids(cfg) {
                log_line(&format!("[{peer}] sending login cmd id {id}"));
                send(s, peer, login_json_cmd(id, cfg, user))?;
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
            // 登录后立即补推一次世界视图(2008) + 表行(90005)。
            // TerrainMessageUI.getOpContent 判定「放弃」按钮时要同时读
            //   buildingData[x][y].relation（来自 2008）
            //   getWorldCityInfo(wid)（来自 Tb_world_city 表行）
            // 而登录流程只发 cmd 1（Msg.Login），这两个数据源全靠 30 秒
            // 心跳补，重登后第一次点地块时两边都还是空的，放弃分支
            // (loc_00531/loc_00630) 整块被跳过 —— 表现为「有按钮但没有放弃」。
            if user.has_char {
                for (push_cmd, push_json) in pushes_for(90003, cfg) {
                    let push_json = substitute(&push_json, user, cfg);
                    let gp = JsonCmd {
                        cmd_id: push_cmd,
                        json: push_json.clone().into_bytes(),
                        pb: Vec::new(),
                    };
                    log_line(&format!("[{peer}] -> login push GCJsonCmd cmd={push_cmd}"));
                    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
                // 战报行在心跳里是单独一个 90005 包，登录路径同样要补，
                // 否则刚进游戏打开战报列表是空的。
                if !user.battles.is_empty() {
                    let rows = battle_report_rows_json(user);
                    let gp = JsonCmd {
                        cmd_id: 90005,
                        json: rows.clone().into_bytes(),
                        pb: Vec::new(),
                    };
                    log_line(&format!("[{peer}] -> login push GCJsonCmd cmd=90005 (reports)"));
                    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                }
                // 训练（演武）：登录补推 user_exercise + 16 条 land 行 +
                // 训练战报行。菜单里的「训练」入口不依赖心跳就有数据。
                if user.has_char {
                    if user.exercise.cur_id == 0 {
                        user.exercise.init_fresh();
                        crate::exercise::write_state(&cfg.data_dir, &user.account, &user.exercise);
                    }
                    let rows = crate::exercise::rows_json(user, &user.exercise);
                    let gp = JsonCmd {
                        cmd_id: 90005,
                        json: rows.clone().into_bytes(),
                        pb: Vec::new(),
                    };
                    log_line(&format!("[{peer}] -> login push GCJsonCmd cmd=90005 (exercise)"));
                    log_line(&format!("[{peer}] EXROWS {}", &rows[..rows.len().min(500)]));
                    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                    if let Some(rep) = crate::exercise::exercise_report_push(user) {
                        send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&rep)))?;
                    }
                }
            }
        }
        wire::CG_JSON_CMD => {
            let cmd = wire::decode_cg_json(&pkt.body)
                .unwrap_or(JsonCmd { cmd_id: 0, json: Vec::new(), pb: Vec::new() });
            let text = String::from_utf8_lossy(&cmd.json).to_string();
            log_line(&format!("[{peer}] CGJsonCmd cmd={} json={text}", cmd.cmd_id));
            // 设施倒计时到期：先结算等级，后续回包/推送全部使用新等级。
            let build_finished = user.finish_build_if_due(unix_now());
            if build_finished {
                user.save(&cfg.data_dir);
                log_line(&format!("[{peer}] build queue finished -> level applied"));
            }
            let mut conquer: Option<(i32, i32)> = None;
            // 本次命令刚达成「建立势力」（九宫格占满）：reply 后要推 2008 +
            // Tb_world_city(union_id) + 日志行，客户端才会把主城从「在野」
            // 刷成势力样式并弹「创建势力成功」。
            let mut nation_new = false;
            // 放弃倒计时：Some(wid) = cmd 56 开始 / cmd 308 取消，reply 后要
            // 重推 2008 + Tb_world_city 行（state/end_time 变了）。
            let mut drop_started: Option<i32> = None;
            // 本次命令前到期、已经真正移除的地块 (wid, 旧 battleId)。
            let dropped_due = user.finish_drops_if_due(unix_now());
            if !dropped_due.is_empty() {
                user.save(&cfg.data_dir);
                log_line(&format!(
                    "[{peer}] drop land DONE {:?} -> lands={}",
                    dropped_due,
                    user.lands.len()
                ));
            }
            // 征兵到期结算：完成时补满兵力并立刻推 AttrHero，否则客户端
            // 会一直停在「征兵中 0 秒」（它自己不结算，只认服务端下发）。
            let mut conscript_done = false;
            if user.finish_conscript_if_due(now_u32()) {
                conscript_done = true;
                user.save(&cfg.data_dir);
                log_line(&format!("[{peer}] conscription finished -> heroes refilled"));
            }
            // reply 后是否再推一次 cmd 90005 attr 刷新（cmd 6 走两阶段分支
            // 自行处理，不使用这个）。刷新里的行军覆盖由 user.marches 自动
            // 生成，这里只需要一个布尔标志。
            let mut refresh_attr = conscript_done;
            // 重伤到期：客户端 getHeroStateInArmy 只判 hurtEndTime != 0，
            // 不比较时间，所以到点必须由服务端清零，否则卡片永远红着「重伤」。
            if user.clear_hurt_if_due(now_u32()) {
                user.save(&cfg.data_dir);
                if !refresh_attr {
                    refresh_attr = true;
                }
                log_line(&format!("[{peer}] hero hurt ended -> state back to normal"));
            }
            let reply = match cmd.cmd_id {
                3 => {
                    if let Some(name) = json_string_at(&text, 0) {
                        if !name.trim().is_empty() {
                            user.name = name;
                        }
                    }
                    replies_for(cmd.cmd_id, cfg)
                }
                2 => {
                    user.region = json_int_at(&text, 0).unwrap_or(1) as i32;
                    if let Some((x, y)) = spawn_for_region(user.region, cfg) {
                        user.city_x = x;
                        user.city_y = y;
                    }
                    user.has_char = true;
                    // skip_guide=1 时新角色直接 post-guide（15 = PHASE_FINISH），
                    // NewGuideManager 就不会进入新手引导。
                    user.guide = if skip_guide(cfg) { 15 } else { 0 };
                    // Fresh-character semantics: the account row may carry a
                    // previous test/manual run's lands/heroes/deploys. Unless
                    // they are cleared, the first cmd 6 lands.len() > 1 and the
                    // guide jumps straight to phase 8, skipping whole segments.
                    user.lands.clear();
                    user.deploys.clear();
                    user.heroes.clear();
                    user.reports_read = 0;
                    user.skill_value = 1200;
                    user.skills.clear();
                    user.seed_base_skills();
                    // 新建角色 = 新的出生时间：新手保护期（主城 48h 保护区 +
                    // 放弃土地更快）从这一刻开始算。
                    user.born = now_u32();
                    write_born(&cfg.data_dir, &user.account, user.born);
                    // NOTE: do NOT clear user.name here. cmd 3
                    // (CREATE_ROLE_NAME) already carries the chosen nickname
                    // before the create request arrives, so wiping it would
                    // drop the player's freshly entered name (visible in the
                    // world-view push and battle reports).
                    user.save(&cfg.data_dir);
                    log_line(&format!(
                        "[srv#{}] created character user_id={} name={:?} region={} city={},{} -> {}/{CHARS_FILE}",
                        cfg.instance_id, user.user_id, user.name, user.region, user.city_x, user.city_y, cfg.data_dir
                    ));
                    format!("[1,{}]", game_info_json(user))
                }
                301 => {
                    // CARD_RECRUIT json=[cfgId, packId, type, ...]; type 1/3 is
                    // the ten-draw. Each draw adds ONE hero to the roster
                    // (advance=0, level 1) which then reaches the client via
                    // the 90005 attr push below — the reply itself stays in the
                    // proven [0,heroId,0] shape (heroUid 0 = no owned-card lookup).
let kind = json_int_at(&text, 2).unwrap_or(0);
let draws = if kind == 1 || kind == 3 { 5 } else { 1 };
let mut pairs = Vec::new();
let gd = GameData::get();
for _ in 0..draws {
let uid = user.heroes.iter().map(|h| h.uid).max().unwrap_or(0) + 1;
let (hero_id, hero_type) = HERO_POOL[((uid - 1).rem_euclid(HERO_POOL.len() as i32)) as usize];
let skill = gd
.hero(hero_id)
.map(|b| format!("{},1;", b.skill_init))
.unwrap_or_default();
user.heroes.push(Hero {
uid,
hero_id,
level: 1,
advance: 0,
hero_type,
skill,
attack_add: 0,
defence_add: 0,
destroy_add: 0,
intel_add: 0,
speed_add: 0,
// 加点点数 = DB_hero_level 表在 10/20/30/40/50 级发放（男10/女15），
// 1级0进阶 → 0 点（原型的字面量 10 是错的，界面也会正确隐藏加点按钮）
point_left: 0,
awake_state: 0,
lock_state: 0,
state: 0,
hp_cur: 0,
recruit_end: 0,
wounded: 0,
recruit_add: 0,
hurt_end: 0,
energy: ENERGY_MAX,
});
pairs.push(format!("[0,{hero_id},0]"));
log_line(&format!("[{peer}] recruit -> hero uid={uid} id={hero_id}"));
}
                    // NewbiePhases: GET_FIRST_HERO(2) / GET_SECOND_HERO(6) /
                    // GET_MONEY_HEROES(12) — the recruit round the client is in
                    // follows from the current phase.
                    user.guide = user.guide.max(if user.guide < 2 {
                        2
                    } else if user.guide < 6 {
                        6
                    } else if user.guide < 12 {
                        12
                    } else {
                        user.guide
                    });
                    user.save(&cfg.data_dir);
                    refresh_attr = true;
                    format!("[700101,[{}],0]", pairs.join(","))
                }
                204 => mail_detail_reply(&text),
                // GET_ALL_BATTLE_REPORT_PROFILE_CMD: the pb half carries
                // BattleReportProfileList (RemindManager.dealWithFirstDefeated
                // -> ReportData.receiveProfileReport); json is ignored.
                // 打开战报列表即视为已读：客户端 RemindManager.unreadMessageUpdata
                // 收到 read:0 会拉一次 cmd 10，标记后下次心跳重推 read:1，
                // 不再每 30 秒循环弹“占领土地成功”。
                10 => {
                    // 客户端每 30 秒会连发 6 次战报心跳。旧实现每次都全量重写
                    // characters.txt（全局锁），既卡又会把本连接的旧内存状态写回，
                    // 覆盖其它连接刚做的下阵/升级 —— 这也是「时灵时不灵」的来源。
                    // 只在已读数真的变化时才落盘。已读语义 = battleId 高水位。
                    let n = user.battles.last().map(|b| b.battle_id).unwrap_or(0) as usize;
                    if user.reports_read != n {
                        user.reports_read = n;
                        user.save(&cfg.data_dir);
                    }
                    "{}".to_string()
                }
                // GET_THE_BATTLE_REPORT_CMD: json=[battleId], pb reply
                // BattleReportDetailInfo -> ReportData.receiveOneReport.
                11 => {
                    let battle_id = json_int_at(&text, 0).unwrap_or(1).max(1) as usize;
                    user.reports_read = user.reports_read.max(battle_id);
                    user.save(&cfg.data_dir);
                    "{}".to_string()
                }
                504 => {
                    let phase = json_int_at(&text, 0).unwrap_or(0) as i32;
                    // Client checkpoints: 1 = saw city, 5 = read first report,
                    // 9 = read second report (PHASE_READ_*_REPORT). Store as-is
                    // so login enterInterruptGuide(phase) resumes at the right
                    // segment; PHASE_FINISH(15) is reached via the 5th conquer.
                    if phase > user.guide {
                        user.guide = phase;
                        user.save(&cfg.data_dir);
                    }
                    log_line(&format!("[{peer}] guide record raw={phase} -> stored {}", user.guide));
                    "{\"result\":0}".to_string()
                }
                // GET_FIELD_INFO_CMD json=[x, y] —— 点开地块详情面板。
                // 回包必须是长度 13 的位置数组：LandDetailInfo.reloadData1 /
                // MapSelect_Title.setUI / MapSelect_Top.setUI 按 [1]..[12] 取
                // 归属名、耐久、守军恢复时间、守军当前/上限。旧实现走 default
                // {"result":0}，全是 undefined，面板只能 fallback 成本地缺省值。
                21 => {
                    let x = json_int_at(&text, 0).unwrap_or(0) as i32;
                    let y = json_int_at(&text, 1).unwrap_or(0) as i32;
                    let wid = x * 10000 + y;
                    let def = crate::land::land_def(wid);
                    let owned = user.lands.iter().any(|(w, _, _)| *w == wid);
                    let owner = if owned { escape_json(&user.name) } else { String::new() };
                    // 已占领 = 守军被击溃；未占领 = 满编守军。
                    let cur = if owned { 0 } else { def.garrison_count };
                    // [10]/[11] = 当前/上限，只有 MapSelect_Top 的 isNpcCity
                    // 分支会读（local8/local9）。上限取「满编守军」与
                    // ConfigData.NPC_RECRUIT_REDIF_MAX(=100) 的较大者——守军
                    // 每卡兵力最高 10000（Lv9 两军 6 卡 60000），用 100 当上限
                    // 会显示「60000/100」。别把 NPC_FORT_TYPE_RECRUIT 的 2000
                    // 当成兵力上限。资源地的守军强度展示走客户端本地
                    // DB_army_count（「Lv.X xN」），不读这两个字段。
                    let max = def.garrison_count.max(crate::land::GARRISON_MAX);
                    // 原版地块耐久（LandUtil.getDurabilityInfo）：普通资源地
                    // 不在静态 DB_world_city 里，未占领时走 fallback [1,1]；
                    // 玩家占领后按 city_type=2 的耐久上限显示 100/100。
                    // 旧实现写死 1000/1000，与任何原版地块都对不上。
                    let (dur_cur, dur_max) = if owned { (100, 100) } else { (1, 1) };
                    log_line(&format!(
                        "[{peer}] field info ({x},{y}) wid={wid} code={} lv={} res={} garrison={cur}/{max} owned={owned} dur={dur_cur}/{dur_max}",
                        def.code, def.level, def.res_text
                    ));
                    // [1]owner [2]alliance [3]superAlliance [4/5]耐久
                    // [6]守军恢复时间 [7]耐久缓存 [10/11]当前/上限 [12]数量恢复时间
                    format!("[0,\"{owner}\",\"\",\"\",{dur_cur},{dur_max},0,{dur_cur},0,0,{cur},{max},0]")
                }
                // GET_NPC_RECRUIT_INFO_CMD json=[landId] —— 守军/民兵当前数。
                // MapSelect_Top.refreshMilitia 取 arg[0][0]，上限由本地
                // ConfigData.NPC_RECRUIT_REDIF_MAX(=100) 决定，显示 "当前/100"。
                22 => {
                    let wid = json_int_at(&text, 0).unwrap_or(0) as i32;
                    let is_city = wid > 0 && wid == user.city_wid();
                    let owned = user.lands.iter().any(|(w, _, _)| *w == wid);
                    let def = crate::land::land_def(wid);
                    let cur = if is_city || owned { 0 } else { def.garrison_count };
                    log_line(&format!(
                        "[{peer}] npc recruit info wid={wid} lv={} -> [{cur}]",
                        def.level
                    ));
                    format!("[{cur}]")
                }
                // 放弃领地。客户端链路：
                //   MapSelect_Down.btnDrop(OP_TYPE_GIVEUP=53)
                //     -> TerrainOpUtils.requestDropLand -> 确认框
                //     -> dealWithDropLand -> dealWithDropConfirm
                //     -> Network.send(NetworkdCmd.WORLD_DESERT_FIELD=56, [wid])
                //   取消放弃按钮发 PacketDefine.PACKET_CANCEL_DROP_LAND=308。
                //   旧假服两条都没处理，按钮要么不显示、要么点了没反应。
                56 | 307 => {
                    // 放弃不再是「立刻删地块」：客户端的放弃是有倒计时的——
                    // TerrainCountDown 遍历 Tb_world_city，遇到
                    //   end_time != 0 && userid == 自己 && state == removing(2)
                    // 就在地块上画倒计时；TerrainMessageUI.setGiveUpType 同样靠
                    // state==removing 把按钮从 OP_TYPE_GIVEUP 换成
                    // OP_TYPE_DEGIVEUP（取消放弃 -> cmd 308）。
                    // 所以这里只把地块标记成「放弃中」，到期由
                    // finish_drops_if_due 真正移除。
                    let wid = json_int_at(&text, 0).unwrap_or(0) as i32;
                    let now = now_u32();
                    let ok = user.start_drop(wid, now);
                    if ok {
                        user.save(&cfg.data_dir);
                    }
                    // 资源加成要在真正移除后才变，这里先不重算 FieldAdd。
                    let del = user
                        .lands
                        .iter()
                        .find(|(w, _, _)| *w == wid)
                        .map(|(_, _, d)| *d)
                        .unwrap_or(0);
                    log_line(&format!(
                        "[{peer}] drop land START wid={wid} ({},{}) ok={ok} drop_end={del} in={}s novice={}",
                        wid / 10000,
                        wid % 10000,
                        del.saturating_sub(now),
                        user.novice_active(now)
                    ));
                    if ok {
                        drop_started = Some(wid);
                    }
                    if ok { "{\"result\":1}".to_string() } else { "{\"result\":0}".to_string() }
                }
                // 取消放弃（PACKET_CANCEL_DROP_LAND=308）：把 state 改回 normal，
                // 地块保留，倒计时消失。
                308 => {
                    let wid = json_int_at(&text, 0).unwrap_or(0) as i32;
                    let ok = user.cancel_drop(wid);
                    if ok {
                        user.save(&cfg.data_dir);
                    }
                    log_line(&format!(
                        "[{peer}] drop land CANCEL wid={wid} ({},{}) ok={ok}",
                        wid / 10000,
                        wid % 10000
                    ));
                    if ok { drop_started = Some(wid); }
                    "{\"result\":1}".to_string()
                }
                30 => {
                    // ARMY_ADD_HERO_TO_ARMY json=[cityWid, heroUid, armyId, pos]
                    // 客户端 ArmyOperationUtil.requestAddHero 的第 2 参是
                    // heroUid、第 3 参是 armyId(cityWid*10+队伍号)、
                    // 第 4 参是阵位 1=base(后排) 2=middle(中排) 3=front(前排)。
                    // 旧实现把第 2 参当部队编号、第 4 参当 heroUid，字段全错位：
                    // 抓包里的 20/24/28 其实是英雄 uid，>3 就被静默忽略，
                    // 客户端却收到 result:1，刷新后卡片弹回。
                    let hero_uid = json_int_at(&text, 1).unwrap_or(0) as i32;
                    let army_id = json_int_at(&text, 2).unwrap_or(0) as i32;
                    let pos = json_int_at(&text, 3).unwrap_or(0) as i32;
                    let team = army_id % 10;
                    let eff = user.city_effect();
                    let valid = team >= 1
                        && team <= eff.army_max
                        && (1..=3).contains(&pos)
                        && (pos != 3 || team <= eff.army_pos_front)
                        && hero_uid > 0
                        && user.heroes.iter().any(|h| h.uid == hero_uid);
                    if valid {
                        let slot = team * 10 + pos;
                        user.deploys.retain(|(s, h)| *s != slot && *h != hero_uid);
                        user.deploys.push((slot, hero_uid));
                        // NewbiePhases: SET_FIRST_HERO_TO_ARMY(3) /
                        // SET_SECOND_HERO_TO_ARMY(7) / SET_SECOND_ARMY(13)
                        user.guide = user.guide.max(if user.guide < 3 {
                            3
                        } else if user.guide == 6 {
                            7
                        } else if user.guide == 12 {
                            13
                        } else {
                            user.guide
                        });
                        user.save(&cfg.data_dir);
                        refresh_attr = true;
                        log_line(&format!(
                            "[{peer}] deploy hero uid={hero_uid} -> army {team} pos={pos} (slot={slot})"
                        ));
                        "{\"result\":1}".to_string()
                    } else {
                        log_line(&format!(
                            "[{peer}] deploy rejected hero={hero_uid} army_id={army_id} pos={pos} army_max={} pos_front={}",
                            eff.army_max, eff.army_pos_front
                        ));
                        "{\"result\":0}".to_string()
                    }
                }
                // ARMY_REMOVE_HERO_FROM_ARMY json=[cityWid, X, Y]。客户端不同
                // 入口传 armyId 或 heroUid/阵位，做容错：优先按英雄 uid 摘除，
                // 其次按 (队伍, 阵位)，最后按整队清空。
                31 => {
                    // ARMY_REMOVE_HERO_FROM_ARMY json=[cityWid, armyId, pos]
                    // ArmyOperationUtil.requestRemoveHero 固定 3 个参数；armyId =
                    // cityWid*10+队伍号，pos = 1 后排 / 2 中排 / 3 前排。
                    // 旧实现拿 pos 去匹配英雄 uid，玩家只要有 uid=1/2/3 的武将
                    // 就会撤错卡，这正是「下阵时灵时不灵」的根因。
                    let a = json_int_at(&text, 1).unwrap_or(0) as i32;
                    let b = json_int_at(&text, 2).unwrap_or(0) as i32;
                    let before = user.deploys.len();
                    if a > 100000 {
                        let team = a % 10;
                        if team >= 1 && (1..=3).contains(&b) {
                            let slot = team * 10 + b;
                            user.deploys.retain(|(s, _)| *s != slot);
                        } else if team >= 1 {
                            // 没给阵位时按整队下阵
                            user.deploys.retain(|(s, _)| *s / 10 != team);
                        }
                    } else if a > 0 {
                        // 兼容 [cityWid, heroUid, 0]：按英雄 uid 撤下其所有阵位
                        user.deploys.retain(|(_, h)| *h != a);
                    }
                    let ok = user.deploys.len() != before;
                    if ok {
                        user.save(&cfg.data_dir);
                        refresh_attr = true;
                        log_line(&format!(
                            "[{peer}] remove hero armyId={a} pos={b} removed={}",
                            before - user.deploys.len()
                        ));
                    } else {
                        log_line(&format!("[{peer}] remove hero no-op armyId={a} pos={b}"));
                    }
                    if ok { "{\"result\":1}".to_string() } else { "{\"result\":0}".to_string() }
                }
                // ARMY_SWITCH_HERO —— 拖拽卡片调整位置 / 跨队换位。
                //
                // 客户端 ArmyOperationUtil.requestSwitchHero 固定发 5 个参数：
                //   [cityWid, armyIdB, posB, armyIdA, posA]
                // SwapAssistManager.dealWithSwitchHeroUpdate 里 armyId 是
                //   mCityId*10+队伍号（不是队伍号本身！），且先放落点 B 再放起点 A。
                // 真实抓包：cmd=32 json=[1480917,14809172,2,14809171,2]
                // 旧实现把 14809172 当队伍号去 1..army_max 校验，必然失败，
                // 于是每一次拖拽都回 result:0，卡片弹回原位。
                // pos: 1=base(后排) / 2=middle(中排) / 3=front(前排)，
                // 与 ArmyUtil.getHeroUidInArmyIdAndIndex 一致。
                32 => {
                    let v: Vec<i32> = (1..=4)
                        .map(|i| json_int_at(&text, i).unwrap_or(0) as i32)
                        .collect();
                    // 兼容两种 armyId 写法：真实客户端的完整 armyId，以及
                    // 早期自测脚本直接给队伍号 1..5。
                    let team_of = |x: i32| -> i32 {
                        if x > 100_000 { x - (x / 10) * 10 } else { x }
                    };
                    let (tb, pb, ta, pa) = (team_of(v[0]), v[1], team_of(v[2]), v[3]);
                    let eff = user.city_effect();
                    let team_ok = |t: i32| (1..=eff.army_max).contains(&t);
                    let pos_ok = |t: i32, p: i32| {
                        (1..=3).contains(&p) && (p != 3 || t <= eff.army_pos_front)
                    };
                    let valid = team_ok(ta) && team_ok(tb) && pos_ok(ta, pa) && pos_ok(tb, pb)
                        && ta * 10 + pa != tb * 10 + pb;
                    if valid {
                        let (sa, sb) = (ta * 10 + pa, tb * 10 + pb);
                        let ha = user.deploys.iter().find(|(s, _)| *s == sa).map(|(_, h)| *h);
                        let hb = user.deploys.iter().find(|(s, _)| *s == sb).map(|(_, h)| *h);
                        user.deploys.retain(|(s, _)| *s != sa && *s != sb);
                        // 目标空位 = 移动，目标有将 = 互换；两种情况同一段逻辑。
                        if let Some(h) = ha { user.deploys.push((sb, h)); }
                        if let Some(h) = hb { user.deploys.push((sa, h)); }
                        user.deploys.sort_by_key(|(s, _)| *s);
                        user.save(&cfg.data_dir);
                        refresh_attr = true;
                        log_line(&format!(
                            "[{peer}] switch heroes army {ta} pos {pa} <-> army {tb} pos {pb} (slot {sa}<->{sb}) heroes {:?}<->{:?}",
                            ha, hb
                        ));
                        "{\"result\":1}".to_string()
                    } else {
                        log_line(&format!(
                            "[{peer}] switch rejected raw={:?} teams=({ta},{tb}) pos=({pa},{pb}) army_max={} pos_front={}",
                            v, eff.army_max, eff.army_pos_front
                        ));
                        "{\"result\":0}".to_string()
                    }
                }
                6 => {
                    // CONQUER_FIELD_CMD json=[targetWid, armyId]。三阶段结算：
                    // 阶段1（reply 之后）先推 AttrArmy 行军中（armyState=1
                    // chuzhenging + begin/end），客户端 ArmySign 画出行军路线与
                    // 到达倒计时；阶段2 行军时长过后推 2008 占领视图 + 战报 +
                    // AttrArmy 返程（armyState=4 returning，from=地块 to=主城），
                    // 客户端画回程路线 + 返回倒计时；阶段3 返程倒计时结束推不带
                    // occ 的 AttrArmy（state=0），军队标消失、部队回城待命。
                    let wid = json_int_at(&text, 0).unwrap_or(0) as i32;
                    let army_id = json_int_at(&text, 1).unwrap_or(0) as i32;
                    let slot = army_id % 10;
                    // 原版按「当前部队处于非待命状态」拦单支队伍，不按目标地块
                    // 互斥：ArmyOpRequest.requestBattle 每支队伍各发一条
                    // [targetWid, armyId]，AttrArmy 每队一行独立 armyState。
                    // 因此多支不同队伍可同时出征，也可同时打同一块地；这里只
                    // 拒绝同一槽位尚未归位的重复出征。
                    if let Some(m) = user.marches.iter().find(|m| m.slot == slot) {
                        log_line(&format!(
                            "[{peer}] conquer rejected: slot {} still in flight until {}",
                            m.slot, m.due
                        ));
                    }
                    conquer = if wid > 0 && !user.marches.iter().any(|m| m.slot == slot) {
                        // 占领不再附带免战。客户端 MapSelect_Round 的扫荡分支
                        // （Convert_OpType[4] = rake）只看
                        // TerrainData.getProtectEndTimeData(x,y) > serverTime
                        // 就弹 errorTable_218「免战期间不能扫荡土地」，**没有归属
                        // 判断**；已占地块若带 protect，玩家就永远没法扫荡自己的地
                        // （2008 第 6 字段 / Tb_world_city.protect_end_time 都会
                        // 渲染成盾牌+倒计时）。免战只应来自坚守、新手保护等真实来源。
                        if let Some(l) = user.lands.iter_mut().find(|(w, _, _)| *w == wid) {
                            l.1 = 0;
                        } else {
                            user.lands.push((wid, 0, 0));
                        }
                        // NewbiePhases: OCCUPIED_FIRST/SECOND/THIRD/FORTH_TILE = 4/8/11/14;
                        // the 5th guided march (second army) completes the tutorial (15).
                        user.guide = user.guide.max(match user.lands.len() {
                            1 => 4,
                            2 => 8,
                            3 => 11,
                            4 => 14,
                            n if n >= 5 => 15,
                            _ => 0,
                        });
                        // 主城九宫格占满 -> 建立势力。这一步必须放在地块
                        // 落地之后：nine_grid_owned 直接数 lands。
                        if !user.nation && user.nine_grid_complete() {
                            user.nation = true;
                            nation_new = true;
                            write_player_state(
                                &cfg.data_dir,
                                &user.account,
                                &user.res,
                                user.nation,
                            );
                            log_line(&format!(
                                "[{peer}] NINE GRID complete -> NATION established (grid {}/9)",
                                user.nine_grid_owned()
                            ));
                        }
                        // 出征消耗卡牌体力：新手区每张出战卡 -10，过了新手区 -20。
                        // 按这只部队里实际出战的卡算（没上阵的队伍不扣）。
                        // 客户端 OpArmyMoveConfirm.getArmyMoveEnergyCost() 显示的
                        // 正是同一个数（20，新手保护期 floor(20/2)=10）。
                        let heroes = army_heroes(user, army_id);
                        let per_card = if in_newbie(user, now_u32()) {
                            ENERGY_COST_NEWBIE
                        } else {
                            ENERGY_COST_MOVE
                        };
                        let cost = deduct_energy(user, &heroes, per_card);
                        user.save(&cfg.data_dir);
                        log_line(&format!(
                            "[{peer}] conquer field wid={wid} ({},{}) armyId={army_id} slot={} cards={} energy_cost={cost} ({})",
                            wid / 10000,
                            wid % 10000,
                            army_id % 10,
                            heroes.len(),
                            if per_card == ENERGY_COST_NEWBIE { "newbie" } else { "normal" },
                        ));
                        Some((wid, army_id))
                    } else {
                        None
                    };
                    "{\"result\":1}".to_string()
                }
            // Tutorial-path commands that used to fall through to default_reply
            // ({"result":0}) and leave the guide's step un-finished.
            //
            // 33 ARMY_RECRUIT (征兵), 14 BUILDING_UPGRADE (兵营升级),
            // 552 RESEARCH_TECH_USER (科技升级), 87 HERO_EXCHANGE /
            // 610 HERO_TYPE_TRANSFORM_EXP (技能经验转换), 91 SET_BATTLE_REPORT_ALL_READ.
            // None of them carries data the mock tracks: the panels they open read
            // their content from the Tb_* rows the client already holds, so a plain
            // success is enough to let the confirm dialog close and the guide hit
            // the next step. result 1 is the code cmd 30 (deploy) already returns.
            // ARMY_RECRUIT (33) / ARMY_RECRUIT_BATCH (37)：开始征兵。
            // 面板（ArmyConscriptManager.dealWithAddSoldierEvent）下发的
            // json = [recruitType, [[heroUid, num], ...]]，num 是滑条选的兵数；
            // 旧入口可能带空数组，此时按「差多少补多少」结算。
            // 服务端按兵种扣资源 -> state=1(征兵中) -> recruit_add 记下本次兵数，
            // 到期再加进 hp_cur。只回 {"result":1} 而不动兵力/资源的话，
            // 部队面板会一直是「不能征兵」。
            33 | 37 => {
                // The client never reports phase 10 (RECRUIT_SOLDIER) through
                // cmd 504 — it only sends 1/5/9 — so without this nudge an
                // interrupted guide resumes at the 1071 segment as phase 9.
                if user.guide >= 9 && user.guide < 11 {
                    user.guide = 10;
                    user.save(&cfg.data_dir);
                    log_line(&format!("[{peer}] conscript -> guide={}", user.guide));
                }
                let reqs = json_conscript_reqs(&text);
                let (ok, why) = user.start_conscript(now_u32(), &reqs);
                if ok {
                    user.conscripted = true;
                }
                write_player_state(&cfg.data_dir, &user.account, &user.res, user.nation);
                user.save(&cfg.data_dir);
                refresh_attr = true;
                log_line(&format!("[{peer}] ARMY_RECRUIT ok={ok} {why}"));
                if ok { "{\"result\":1}".to_string() } else { "{\"result\":0}".to_string() }
            }
            // ARMY_RECRUIT_CANCEL (35)：取消征兵（资源不返还，兵力保持）。
            35 => {
                let ok = user.cancel_conscript();
                if ok {
                    user.save(&cfg.data_dir);
                    refresh_attr = true;
                }
                log_line(&format!("[{peer}] ARMY_RECRUIT_CANCEL ok={ok}"));
                if ok { "{\"result\":1}".to_string() } else { "{\"result\":0}".to_string() }
            }
            // NATION_ESTABLISH (641)：建立势力。客户端在「筑城/建立势力」面板
            // 里点确认后发出。前置条件是主城九宫格全部占领；占满时主城地块会
            // 恢复成完整的主城样式，并提示「创建势力成功」。
            641 => {
                let grid = user.nine_grid_owned();
                let complete = grid >= 9;
                if complete && !user.nation {
                    user.nation = true;
                    nation_new = true;
                    log_line(&format!(
                        "[{peer}] NATION_ESTABLISH grid={grid}/9 -> established"
                    ));
                } else {
                    log_line(&format!(
                        "[{peer}] NATION_ESTABLISH grid={grid}/9 nation={} rejected={}",
                        user.nation,
                        !complete
                    ));
                }
                write_player_state(&cfg.data_dir, &user.account, &user.res, user.nation);
                user.save(&cfg.data_dir);
                if complete { "{\"result\":1}".to_string() } else { "{\"result\":0}".to_string() }
            }
            // SET_BATTLE_REPORT_ALL_READ（一键已读）：已读高水位推到最大 battleId。
            91 => {
                user.reports_read = user.battles.last().map(|b| b.battle_id).unwrap_or(0) as usize;
                user.save(&cfg.data_dir);
                log_line(&format!(
                    "[{peer}] mark all battle reports read ({})",
                    user.reports_read
                ));
                "{\"result\":1}".to_string()
            }
            // EXERCISE 命令族：训练（演武）系统。
            //   824 EXERCISE_NEXT [nextId]      下一轮训练（重置 16 格地图）
            //   825 EXERCISE_NEXT_ARMY [landId] 记录目标格（客户端随后 826 拉阵容）
            //   826 EXERCISE_GET_ARMY_INFO [armyId, mode] 敌军/回放英雄列表
            //   827 EXERCISE_FIGHT []           开战（复用 battle::simulate，
            //                                   战报走 Tb_battle_report_exersice）
            //   821/822/823 ADD/REMOVE/SWITCH_HERO 训练布阵三排
            //     （写 Tb_user_exercise 的 base/middle/front_heroid_u），
            //     必须回 90005 user_exercise 行才能刷新槽位。
            // 状态变化全靠 90005 表行推送（exercise_cmd 返回 push_json）。
            821..=827 => {
                let (reply, push_json) = match crate::exercise::exercise_cmd(
                    user,
                    cfg,
                    cmd.cmd_id,
                    &text,
                ) {
                    Some(x) => x,
                    None => ("{\"result\":0}".to_string(), None),
                };
                log_line(&format!(
                    "[{peer}] exercise cmd={} reply={reply} push={}",
                    cmd.cmd_id,
                    push_json.is_some()
                ));
                if let Some(rows) = push_json {
                    let gp = JsonCmd { cmd_id: 90005, json: rows.clone().into_bytes(), pb: Vec::new() };
                    log_line(&format!("[{peer}] -> push GCJsonCmd cmd=90005 (exercise rows)"));
                    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                    // 打赢会生成训练战报行，紧跟推一份让记录面板立即可见。
                    if let Some(rep) = crate::exercise::exercise_report_push(user) {
                        log_line(&format!(
                            "[{peer}] -> push GCJsonCmd cmd=90005 (exercise reports)"
                        ));
                        send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&rep)))?;
                    }
                }
                reply
            }
            // REVENUE / REVENUE_CLEAR_CD：内政-税收。
            // 客户端 InternalAffairTaxation：
            //   btnTax.onClick     -> REVENUE [0]        免费征税（每日 3 次）
            //   btnForce.onClick   -> REVENUE [1]        强征（20 钻石，每日 3 次）
            //   btnClearCD.onClick -> REVENUE_CLEAR_CD [] 清 CD（20 钻石）
            // 规则常量取自客户端 ConfigData：CD=7200s、免费 3 次/日、
            // 强征 3 次/日、清 CD/强征各 20 钻石。
            // 界面刷新全靠 taxChange 读 Tb_user_revenue 行，改完必须推 90005。
            750 | 751 => {
                let now = now_u32();
                user.tax.daily_reset(now);
                let ok = if cmd.cmd_id == 751 {
                    // 清 CD：上次征税时间归零（客户端 CD 判断
                    // now - revenue_time <= REVENUE_CD 即失效），已征条目保留。
                    user.tax.revenue_time = 0;
                    user.tax.next_refresh_time = 0;
                    true
                } else {
                    let force = json_int_at(&text, 0).unwrap_or(0) == 1;
                    // CD 中（已有条目且未到 7200s）-> 拒绝；客户端此时也不显示
                    // 征税按钮，这是防御性校验。
                    let in_cd = !user.tax.revenue_info.is_empty()
                        && now.saturating_sub(user.tax.revenue_time) <= crate::tax::TAX_CD;
                    if in_cd {
                        false
                    } else if force {
                        if user.tax.force_count >= crate::tax::TAX_FORCE_DAILY {
                            false
                        } else {
                            user.tax.force_count += 1;
                            user.tax
                                .revenue_info
                                .push((now, crate::tax::tax_amount(user.level)));
                            user.tax.revenue_time = now;
                            user.tax.next_refresh_time = now + crate::tax::TAX_CD;
                            true
                        }
                    } else if user.tax.revenue_info.len() as i32 >= crate::tax::TAX_FREE_DAILY {
                        false
                    } else {
                        user.tax
                            .revenue_info
                            .push((now, crate::tax::tax_amount(user.level)));
                        user.tax.revenue_time = now;
                        user.tax.next_refresh_time = now + crate::tax::TAX_CD;
                        true
                    }
                };
                if ok {
                    crate::tax::write_state(&cfg.data_dir, &user.account, &user.tax);
                }
                log_line(&format!(
                    "[{peer}] tax cmd={} ok={ok} entries={} force={} rev_time={}",
                    cmd.cmd_id,
                    user.tax.revenue_info.len(),
                    user.tax.force_count,
                    user.tax.revenue_time,
                ));
                // 推 90005 更新行，客户端 DbDataChange.changeData ->
                // UIUpdateManager UPDATE -> taxChange 刷新槽位/按钮。
                let row = format!("[[2,\"Tb_user_revenue\",{}]]", user.tax.row_json(user.user_id));
                let gp = JsonCmd { cmd_id: 90005, json: row.clone().into_bytes(), pb: Vec::new() };
                log_line(&format!("[{peer}] -> push GCJsonCmd cmd=90005 json={row}"));
                send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                if ok { "{\"result\":1}".to_string() } else { "{\"result\":0}".to_string() }
            }
            // BUILDING_BUILD / UPGRADE / DEGRADE。
            // 客户端真实抓包是单参数 json=[build_id_u]，其中
            //   build_id_u = cityWid*100 + buildId（PoliticsUtil.getBuildInfo）
            // 例：cmd=14 json=[148091710] = 升级市政厅 10。
            // 旧实现取 json_int_at(text,1) 当 buildId，单参数时会 fallback 到
            // 148091710 整个数，升级按钮因此一直空转。这里同时兼容自测脚本用的
            // 两参数格式 [cityWid, buildId]。
            // 客户端 receiveMegAfterBuildingChange 不解析回包，只看随后 90005
            // 推下来的 Tb_build / Tb_user_city / Tb_build_effect_city，所以必须
            // 真改等级并推 {build_packet}。
            13 | 14 | 15 => {
                let first = json_int_at(&text, 0).unwrap_or(0) as i32;
                let second = json_int_at(&text, 1).unwrap_or(0) as i32;
                let build_id = if (1..=99).contains(&second) {
                    second // [cityWid, buildId]
                } else if first > 99 {
                    first % 100 // [build_id_u]
                } else {
                    first // 直接给 buildId
                };
                let cur = user.build_level(build_id);
                let max_lv = build_max_level(build_id);
                let next = match cmd.cmd_id {
                    13 => cur.max(1).min(max_lv),
                    14 => (cur + 1).min(max_lv),
                    _ => (cur - 1).max(0),
                };
                // 不再瞬间改等级：入队并下发 state=1 + end_time，
                // 客户端 TechUpgradeDialog 才会显示「升级中 + 倒计时」。
                let ok = build_id > 0 && next != cur && user.build_job.is_none();
                if ok {
                    let state = if cmd.cmd_id == 15 { 2 } else { 1 };
                    user.start_build_job(build_id, cur, next, state);
                    user.save(&cfg.data_dir);
                    refresh_attr = true;
                    let j = user.build_job.as_ref().unwrap();
                    log_line(&format!(
                        "[{peer}] build {build_id} queued {cur} -> {next} state={} start={} end={} ({}s)",
                        j.state, j.start, j.end, j.end - j.start
                    ));
                    "{\"result\":1}".to_string()
                } else {
                    log_line(&format!(
                        "[{peer}] build {build_id} rejected cur={cur} next={next} busy={}",
                        user.build_job.is_some()
                    ));
                    "{\"result\":0}".to_string()
                }
            }
            // 取消建造：清空队列、等级不变，靠 90005 里 state=0 关掉升级中面板。
            16 => {
                let ok = user.cancel_build_job();
                if ok {
                    user.save(&cfg.data_dir);
                    refresh_attr = true;
                }
                if ok { "{\"result\":1}".to_string() } else { "{\"result\":0}".to_string() }
            }
            // 立即完成（花钻石）：跳过剩余倒计时，直接结算等级。
            19 => {
                let ok = user.finish_build_now();
                if ok {
                    user.save(&cfg.data_dir);
                    refresh_attr = true;
                }
                if ok { "{\"result\":1}".to_string() } else { "{\"result\":0}".to_string() }
            }
            // 出征中途撤回：ARMY_MOVE_CANCEL(62) / ARMY_CALL_BACK(63) /
            // ARMY_BACK_IMMEDIATELY(64)，json=[armyId]。
            // 原版按 armyId 指定队伍，只撤这一支：该队扣体力（每张出战卡 -10）
            // 并从在途列表移除，其它队伍继续行军。没在途就只回成功让确认框
            // 关掉，不做扣除。移除后 refresh_attr 推一次 AttrArmy（该槽 state=0
            // 归位、其它槽保留各自 armyState）和 AttrHero（新体力）。
            62 | 63 | 64 => {
                let army_id = json_int_at(&text, 0).unwrap_or(0) as i32;
                let slot = army_id % 10;
                if let Some(pos) = user.marches.iter().position(|m| m.slot == slot) {
                    let m = user.marches[pos];
                    let heroes = army_heroes(user, m.army_id);
                    let cost = deduct_energy(user, &heroes, ENERGY_COST_RETREAT);
                    user.marches.remove(pos);
                    user.save(&cfg.data_dir);
                    refresh_attr = true;
                    log_line(&format!(
                        "[{peer}] retreat armyId={} slot={} cards={} energy_cost={cost} in_flight={}",
                        m.army_id,
                        m.slot,
                        heroes.len(),
                        user.marches.len()
                    ));
                } else {
                    log_line(&format!(
                        "[{peer}] retreat armyId={army_id} slot={slot} ignored (that army not in flight)"
                    ));
                }
                "{\"result\":1}".to_string()
            }
            // 科技树、扩建等面板目前仍只需关闭确认框（16/19 已在上面处理）。
            552 | 85 | 87 | 610 => "{\"result\":1}".to_string(),
            // 公会（UNION_*）写类 cmd：JSON 数组回包；PB 部分由 reply_pb 生成。
            // 读类（100/103/104/111/112）json 保持 "{}"（非空，避免客户端重发），
            // 数据全在 pb 段。
            100 | 103 | 104 | 111 | 112 | 121 | 136 | 148 => "{}".to_string(),
            102 | 101 | 106 | 108 | 109 | 128 | 180 | 114 | 120 | 110 | 632 | 105 | 107
            | 113 | 116 | 117 | 122 | 123 | 124 | 125 | 126 | 129 | 135 | 142 | 145 | 146 | 147 => {
                let uv = crate::guild::UserView {
                    account: user.account.clone(),
                    user_id: user.user_id,
                    name: user.name.clone(),
                    region: user.region as u32,
                    power: user.forces_power() as u32,
                };
                let reply = crate::guild::json_reply(cmd.cmd_id, &text, &uv);
                // 建会/入会/退会之后立刻同步 AttrUser.guildId/guildName 并推属性，
                // 否则主界面公会名要等重新登录才出现。
                if matches!(cmd.cmd_id, 102 | 106 | 120 | 108 | 109) {
                    user.guild_id = crate::guild::guild_id_of(&cfg.data_dir, &user.account);
                    refresh_attr = true;
                }
                reply
            }
            // 排行榜 RANK_LIST [offset,count,type] -> [type,selfRank,...]
            700 => {
                let chars = store::read_chars(&format!("{}/{CHARS_FILE}", cfg.data_dir));
                let uv = crate::guild::UserView {
                    account: user.account.clone(),
                    user_id: user.user_id,
                    name: user.name.clone(),
                    region: user.region as u32,
                    power: user.forces_power() as u32,
                };
                crate::guild::rank_reply(&text, &uv, &chars)
            }
            _ => {
                // 武将/技能系统指令（70-77, 80-83, 611/612）集中在 cmds 模块。
                if let Some((reply, refresh)) =
                    crate::cmds::hero_skill_cmd(user, cmd.cmd_id, &text, cfg)
                {
                    if refresh {
                        refresh_attr = true;
                    }
                    reply
                } else {
                    replies_for(cmd.cmd_id, cfg)
                }
            }
            };
            let reply = substitute(&reply, user, cfg);
            let pb = reply_pb(cmd.cmd_id, user, &text);
            let gc = JsonCmd { cmd_id: cmd.cmd_id, json: reply.into_bytes(), pb };
            log_line(&format!(
                "[{peer}] -> GCJsonCmd cmd={} json={} pb={} bytes",
                gc.cmd_id,
                String::from_utf8_lossy(&gc.json),
                gc.pb.len()
            ));
            // cmd 10/11 的 json 段保持 reply 原值（"{}"，**非空**），pb 段照常带
            // BattleReportProfileList。C++ GCJsonCmdHandler 把 json 交 onCallback、
            // pb 交 onPbCallback，两条都会清 m_bNeedResendCmd；战报列表由
            // ReportData.receiveProfileReport 用 pb 填充（实机卡牌正常显示）。
            //
            // 坑：曾把 cmd 10 的 json 改成真正空串（json_len=0）想强推 pb 通道，
            // 结果 onCallback 收到空 json 会 console.log(error)+return，不清
            // m_bNeedResendCmd -> 客户端反复重发 -> 弹出「网络不给力」。
            // "{}"（2 字节）与空串是两回事：前者合法、后者触发该 bug。
            send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gc)))?;
            if let Some((push_cmd, push_json)) = chat_echo(cmd.cmd_id, &text, user) {
                let gp = JsonCmd {
                    cmd_id: push_cmd,
                    json: push_json.into_bytes(),
                    pb: Vec::new(),
                };
                log_line(&format!("[{peer}] -> push GCJsonCmd cmd={push_cmd} json={}", String::from_utf8_lossy(&gp.json)));
                send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
            }
            // 刚建立势力：重推大地图 + 主城行（union_id 从 0 变成势力 id，
            // 地块面板的「在野」随之消失、主城恢复完整样式），再补一条
            // log_type=17（langcn「成功建立势力」）的日志行，日志 tab 里就能
            // 看到「创建势力成功」。
            if nation_new {
                push_world_view(s, peer, user, cfg)?;
                let uid = user.user_id;
                let now = now_u32();
                let name = escape_json(&user.name);
                let wid = user.city_wid();
                let row = format!(
                    "[[2,\"Tb_world_city\",{{\"wid\":{wid},\"city_type\":1,\"state\":0,\"building\":0,\"end_time\":0,\"build_time\":0,\"userid\":{uid},\"union_id\":{uid},\"name\":\"{name}的势力\",\"belong_city\":0,\"param\":0,\"durability_cur\":100,\"durability_max\":100,\"protect_end_time\":{protect},\"guard_end_time\":0,\"region\":{region},\"facade\":\"\",\"durability_time\":0}}],[1,\"Tb_game_log\",{{\"log_id\":{log_id},\"log_type\":17,\"param\":\"[]\",\"log_time\":{now}}}]]",
                    protect = user.city_protect_end(now),
                    region = user.region,
                    log_id = now,
                );
                let gp = JsonCmd {
                    cmd_id: 90005,
                    json: row.clone().into_bytes(),
                    pb: Vec::new(),
                };
                log_line(&format!("[{peer}] -> push GCJsonCmd cmd=90005 json={row}"));
                send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                log_line(&format!(
                    "[{peer}] nation established -> city wid={wid} union_id={uid} log=17"
                ));
            }
            // 占领（cmd 6）走三阶段：reply 之后先推行军中的 AttrArmy（客户端
            // ArmySign 画行军路线 + 到达倒计时），行军时长过后再推 2008 占领
            // 视图 / 90005 行 / 返程 AttrArmy（returning，画回程路线 + 返回倒
            // 计时），返程结束再推一次归位刷新让部队回城。两个阶段的
            // resideWid/targetWid 取值相同（主城 / 地块），方向由客户端按 state
            // 自行翻转。阶段 2/3 由 handle 主循环的 march_tick 到期结算，
            // 不在 dispatch 里 sleep。其余命令维持 reply 后的即时推送。
            if let Some((wid, army_id)) = conquer {
                let slot = army_id % 10;
                let begin = now_u32();
                // 先登记再刷新：send_attr_refresh 按 user.marches 生成全部在途
                // 队伍的 occ，新队伍与已在途的其它队伍各占一行 AttrArmy，
                // 互不覆盖。只登记不等待，阶段 2/3 由 march_tick 到期结算，
                // 连接线程在行军期间仍能回 cmd 10（否则轮询超时弹「网络不给力」）。
                user.marches.push(MarchState {
                    wid,
                    army_id,
                    slot,
                    phase: 0,
                    due: begin as u64 + MARCH_SECONDS,
                });
                send_attr_refresh(s, peer, user)?;
                log_line(&format!(
                    "[{peer}] army slot={slot} marching to {wid} begin={begin} arrive={} in_flight={} (~{MARCH_SECONDS}s)",
                    begin + MARCH_SECONDS as u32,
                    user.marches.len()
                ));
            } else {
                // 放弃/取消放弃只是改 Tb_world_city 的 state/end_time，夹具里的
                // 2008 + {build_packet} 就能表达，不再需要 {drop_wid} 之类的占位符。
                let drop_extra: Vec<(&str, String)> = Vec::new();
                for (push_cmd, push_json) in pushes_for(cmd.cmd_id, cfg) {
                    let push_json = substitute_with(&push_json, user, cfg, &drop_extra);
                    let gp = JsonCmd {
                        cmd_id: push_cmd,
                        json: push_json.clone().into_bytes(),
                        pb: Vec::new(),
                    };
                    log_line(&format!("[{peer}] -> push GCJsonCmd cmd={push_cmd} json={push_json}"));
                    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                }
                // 放弃倒计时到期：地块真正消失。先重推 2008 让地块从大地图
                // 移除，再用 DataChangeType.REMOVE(=3) 删掉 Tb_world_city /
                // Tb_sys_world_res 行，最后把剩余领地行拼进同一个 90005 重推。
                // 战报行**不删不重排**：battleId 是战斗快照的递增 id，战报是
                // 历史记录（旧实现在这里把全部战报 REMOVE 后按剩余地块重建，
                // battleId 重排，看起来永远只有一条战报）。
                if !dropped_due.is_empty() {
                    push_world_view(s, peer, user, cfg)?;
                    let mut body = String::new();
                    for (w, _) in &dropped_due {
                        body.push_str(&format!(
                            "[3,\"Tb_world_city\",{w}],[3,\"Tb_sys_world_res\",{w}],"
                        ));
                    }
                    let rest = build_packet(user);
                    // build_packet 形如 `[[2,...],[2,...]]`：只剥最外层一对方括号
                    // （trim_start_matches 会把 `[[` 全吃掉，JSON 就坏了）。
                    let inner = rest.strip_prefix('[').and_then(|x| x.strip_suffix(']')).unwrap_or("");
                    body.push_str(inner);
                    let json = format!("[{body}]");
                    let gp = JsonCmd { cmd_id: 90005, json: json.clone().into_bytes(), pb: Vec::new() };
                    log_line(&format!("[{peer}] -> push GCJsonCmd cmd=90005 json={json}"));
                    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                    // 领地加成变了（FieldAdd），属性面板要立刻刷新。
                    if !refresh_attr {
                        refresh_attr = true;
                    }
                }
                // 开始/取消放弃：地块还在，但 Tb_world_city 的 state(removing)
                // 与 end_time 变了。2008 重推一次让视野不残留旧状态，再用
                // build_packet 把每块地的 state/end_time 刷成最新值
                // （客户端据此画/清地块上的倒计时，并切换「放弃/取消放弃」按钮）。
                if drop_started.is_some() {
                    push_world_view(s, peer, user, cfg)?;
                    let packet = build_packet(user);
                    let gp = JsonCmd { cmd_id: 90005, json: packet.clone().into_bytes(), pb: Vec::new() };
                    log_line(&format!("[{peer}] -> push GCJsonCmd cmd=90005 json={packet}"));
                    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                }
                // The heartbeat (cmd 90003) re-pushes table rows because scene
                // transitions wipe client tables. Battle reports must ride along
                // too, otherwise the report list is empty after a relogin and the
                // guide stalls at the report steps.
                if cmd.cmd_id == 90003 {
                    if !user.battles.is_empty() {
                        let rows = battle_report_rows_json(user);
                        let gp = JsonCmd { cmd_id: 90005, json: rows.clone().into_bytes(), pb: Vec::new() };
                        log_line(&format!("[{peer}] -> push GCJsonCmd cmd=90005 json={rows}"));
                        send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                    }
                    // 训练表行随心跳重推：场景切换会清客户端本地表，
                    // 没有它重进训练面板就是空地图。
                    {
                        let rows = crate::exercise::rows_json(user, &user.exercise);
                        let gp = JsonCmd { cmd_id: 90005, json: rows.clone().into_bytes(), pb: Vec::new() };
                        send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                        if let Some(rep) = crate::exercise::exercise_report_push(user) {
                            send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&rep)))?;
                        }
                    }
                    // Back-office edits: characters.txt is the only source of truth,
                    // so a change written by the admin UI is picked up on the next
                    // heartbeat and republished as a player-attr refresh. Without
                    // this the client keeps whatever it got at login, and an edit
                    // would only show up after a relogin.
                    if !user.account.is_empty() && reload_from_disk(user, &cfg) {
                        log_line(&format!(
                            "[{peer}] characters.txt changed for {} -> pushing attr refresh",
                            user.account
                        ));
                        send_attr_refresh(s, peer, user)?;
                    }
                }
                // 到期结算要主动推一次设施表行，否则客户端仍显示「升级中」
                // 且 state=1，直到下一次 30 秒心跳才恢复。
                if build_finished {
                    let packet = build_packet(user);
                    let gp = JsonCmd {
                        cmd_id: 90005,
                        json: packet.clone().into_bytes(),
                        pb: Vec::new(),
                    };
                    log_line(&format!("[{peer}] -> push GCJsonCmd cmd=90005 json={packet}"));
                    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                    if !refresh_attr {
                        refresh_attr = true;
                    }
                }
                if refresh_attr {
                    send_attr_refresh(s, peer, user)?;
                }
            }
        }
        wire::LC_RET_CHAR_LOGIN | wire::GC_JSON_CMD => {
            log_line(&format!("[{peer}] ignoring server-side packet id {}", pkt.id));
        }
        other => {
            log_line(&format!("[{peer}] unhandled packet id {other} ({} bytes)", pkt.body.len()));
        }
    }
    Ok(())
}

// 90005 table rows for every conquered land's battle report. Both snake_case
// (ReportData.reportAddHelper reads battle_id) and camelCase (DbDataChange
// changeData keys by battleId per DbTableDesList) spellings are sent, because
// different client modules read different field spellings.
//
// armyid/join_id 必须显式给 0：ReportData.reportDataInit 不读行里的 relax，
// 而是 armyid!=0 && join_id!=0 时把 relax 置成 ""+armyid+join_id（连战分组键）。
// 字段缺失时 undefined!=0 为真，全部战报共用同一个假 relax，sortReport 会把
// 其余战报全塞进 m_reportLianxuData 子列表——列表永远只剩 1 行（最新一条），
// 新战报全部成为不可见的连战子条目。显式 0 使 relax=undefined，逐条独立显示。
fn battle_report_rows_json(user: &UserCtx) -> String {
let name = &user.name;
    let uid = user.user_id;
    let mut rows = Vec::new();
    // 战报行逐条来自战斗快照（battleId 递增、永不重排）：重复攻打同一
    // 地块也会新增一条，不再和 lands 下标绑死。
    // 训练（演武）战报 battleId >= EX_BATTLE_BASE，走 Tb_battle_report_exersice
    // 行（exercise::report_rows_json），绝不混进普通占领战报列表。
    for rec in user.battles.iter().filter(|b| b.battle_id < crate::exercise::EX_BATTLE_BASE) {
        let battle_id = rec.battle_id;
        let time = rec.time;
        let wid = rec.wid;
        // 服务端记录的已读战报：read = battle_id <= reports_read（高水位），
        // 心跳重推时带上 read:1，客户端未读提示断循环。
        let read = if (battle_id as usize) <= user.reports_read { 1 } else { 0 };
        // 守军展示字段按地块派生，与 cmd 21/22 地块详情、cmd 10 的
        // BattleReportProfileList 三处同源；兵力取战斗快照逐卡之和。
        // 多军地块（Lv6-9）每波各有一条战报：首卡按快照定位到该波军队，
        // 第 2 波战报显示第 2 支军队的首卡，而不是永远第一支。
        let def = crate::land::land_def(rec.wid);
        let (dh, dl) = match rec.def.first() {
            Some(c) if c.hero_id > 0 => (c.hero_id, c.level),
            _ => (def.garrison_hero, def.garrison_level),
        };
        // 原版守军名是本地化文本「守军」，不带星级；统一取 land_def 的
        // garrison_name，避免这里再拼一份和地块详情/详情 pb 不一致的名字。
        let dn = escape_json(&def.garrison_name);
        let wn = escape_json(&def.name);
        let dp = rec.def_hp();
        let ap = rec.atk_hp();
        // DetailReportUI.initContent 的守军卡读的是 BattleReportInfo
        // .defendAdvance / .defendHeroType（即这些表行），不是 cmd 11 的
        // report 原子串。星级/觉醒/兵种取战斗快照，与详情 5p 原子同源，
        // 详情里守军卡星级/兵种才不会与列表、地块详情对不上。
        let enc = |cards: &[BattleCard]| -> (String, String) {
            let mut adv = vec!["0,0".to_string()];
            let mut typ = vec!["0".to_string()];
            for c in cards.iter().take(3) {
                adv.push(format!("{},{}", c.advance, c.awake));
                typ.push(c.hero_type.to_string());
            }
            while adv.len() < 4 {
                adv.push("0,0".to_string());
                typ.push("1".to_string());
            }
            (adv.join(";"), typ.join(","))
        };
        let (dadv, dtyp) = enc(&rec.def);
        // 攻方三个阵位用出征武将真实的进阶/觉醒与兵种（战斗快照），
        // 别写死 "0,0;..." / "0,1,1,1"：玩家带骑兵/弓兵时列表里的卡会
        // 显示成步兵，和上阵界面看到的不一致。
        let (aadv, atyp) = enc(&rec.atk);
        let hero_id = rec.atk.first().map(|c| c.hero_id).unwrap_or(100003);
        // 打 NPC 守军地块是占领战：result=2(SUC_OCCP) 显示「成功占领」、
        // 失败=0(FALSE)；bandit=0 才不会被客户端覆盖成「掠夺成功」。
        let result = if rec.won { 2 } else { 0 };
        rows.push(format!(
            "[1,\"Tb_battle_report_attack\",{{\"battleId\":{battle_id},\"battle_id\":{battle_id},\"attack\":1,\"isRepair\":0,\"result\":{result},\"read\":{read},\"ambush\":0,\"attackAdvance\":\"{aadv}\",\"attack_advance\":\"{aadv}\",\"attackArmyGroup\":\"\",\"attack_army_group\":\"\",\"attackBaseHeroId\":{hero_id},\"attack_base_hero_id\":{hero_id},\"attackBaseLevel\":1,\"attack_base_level\":1,\"attackHeroType\":\"{atyp}\",\"attack_hero_type\":\"{atyp}\",\"attackHp\":{ap},\"attack_hp\":{ap},\"attackName\":\"{name}\",\"attack_name\":\"{name}\",\"attackGuildName\":\"\",\"attack_guild_name\":\"\",\"attackGuildId\":0,\"attack_guild_id\":0,\"attackerBandit\":0,\"attacker_bandit\":0,\"attackUserId\":{uid},\"attack_user_id\":{uid},\"defendAdvance\":\"{dadv}\",\"defend_advance\":\"{dadv}\",\"defendArmyGroup\":\"\",\"defend_army_group\":\"\",\"defendBaseHeroId\":{dh},\"defend_base_hero_id\":{dh},\"defendBaseLevel\":{dl},\"defend_base_level\":{dl},\"defendHeroType\":\"{dtyp}\",\"defend_hero_type\":\"{dtyp}\",\"defendHp\":{dp},\"defend_hp\":{dp},\"defendName\":\"{dn}\",\"defend_name\":\"{dn}\",\"defendGuildName\":\"\",\"defend_guild_name\":\"\",\"defendGuildId\":0,\"defend_guild_id\":0,\"defenderBandit\":1,\"defender_bandit\":1,\"defendUserId\":0,\"defend_user_id\":0,\"npc\":1,\"pressAttack\":0,\"press_attack\":0,\"time\":{time},\"wid\":{wid},\"widName\":\"{wn}\",\"wid_name\":\"{wn}\",\"bandit\":0,\"armyid\":0,\"army_id\":0,\"join_id\":0,\"joinId\":0,\"relax\":0}}]"
        ));
    }
    format!("[{}]", rows.join(","))
}

// 战报详情原子体（ReportData.anlayeReport + ReportAnalyze.parseReportAtom）：
//   0e=initArmy(slot,heroId) 每阵位一原子（解析循环带 return，单原子只吃第一槽）
//   5p=warInit(slot,level,army) 卡片下方「X n级 兵力：m」标签——army 必须是
//      **本卡兵力**（旧实现 3 张攻方卡全发总兵 3000、3 张守方卡全发
//      garrison_hp，就是「卡片显示总兵」「3 卡 200 兵」的来源）
//   68=armyAfter(slot,战后兵力,本场伤兵) 逐卡
//   6p=wounded_soldier(slot,总伤兵) 逐卡总伤兵 = max_hp-战后兵力；
//      旧实现不发 6p，客户端 setHeroArmyInfo 把总伤兵初始化成 army，
//      于是「3000 兵打 200 兵显示总伤兵 3000」
//   6t=animationBattle(slot,普攻伤害累计,技能伤害,技能次数,治疗) 统计面板
//   3b=普通攻击(攻槽,守槽) 3d=损失兵力(槽,损失,剩余) 3j=胜利
//   02/08/09/0a/0b/0c/0d 会话/回合标记；动作码必须两位小写 36 进制
//   （36*3+11="3b"、36*3+13="3d"、36*3+19="3j"），参数只能是数字。
fn report_body(rec: &BattleRecord) -> String {
    // 新快照在战斗当刻已固化完整原子串（含技能、真实回合与胜负）。
    // 只有老快照（battles.txt 尚无第 8 列）才走下面的简化回放。
    if let Some(body) = &rec.report_body {
        return body.clone();
    }
    let mut s = String::new();
    // initArmy：每阵位一个独立原子，1-3 攻方、4-6 守方。
    for (i, c) in rec.atk.iter().enumerate().take(3) {
        if i > 0 {
            s.push('#');
        }
        s.push_str(&format!("0e{},{hero}", i + 1, hero = c.hero_id));
    }
    for (j, c) in rec.def.iter().enumerate().take(3) {
        s.push_str(&format!("#0e{},{hero}", 4 + j, hero = c.hero_id));
    }
    // warInit：每卡战前兵力（单卡，不是总兵）。
    for (i, c) in rec.atk.iter().enumerate().take(3) {
        s.push_str(&format!("#5p,{},{lv},{hp}", i + 1, lv = c.level, hp = c.hp_before));
    }
    for (j, c) in rec.def.iter().enumerate().take(3) {
        s.push_str(&format!("#5p,{},{lv},{hp}", 4 + j, lv = c.level, hp = c.hp_before));
    }
    s.push_str("#02#08");
    // 回合过程：每张守军卡一回合（损失=该卡战前兵力，剩余 0）。
    // 119(3b)/121(3d) 的 <H> 占位是**阵位号**（m_arrHeroName[slot]），
    // 不是 heroId——传 heroId 会取到 undefined，日志名字全空。
    // 6t 的伤害是赋值（setprop normal_kill）而不是累加，每回合送累计值。
    // 回合数 = 守军卡数，不能写死 3：1~2 张守军卡时第 5/6 阵位没有
    // initArmy 原子，m_arrHeroName[5]/[6] 是 undefined，客户端 getHeroName
    // 返回 undefined 名字，详情面板的回合行会显示成 undefined/空白。
    let n_atk = rec.atk.len().clamp(1, 3);
    let rounds = rec.def.len().clamp(1, 3);
    let mut acc = [0i32; 3];
    for r in 1..=rounds {
        let a_slot = ((r - 1) % n_atk) + 1;
        let d_slot = 3 + r;
        let lose = rec.def.get(r - 1).map(|c| c.hp_before).unwrap_or(0);
        acc[a_slot - 1] += lose;
        s.push_str(&format!(
            "#09,{r}#0a,{a}#3b,{a},{d}#6t,{a},{acc},0,0,0#3d,{d},{lose},0#0b,{a}#0c,{r}",
            a = a_slot,
            d = d_slot,
            acc = acc[a_slot - 1],
            lose = lose
        ));
    }
    // 战后逐卡：战后兵力 + 本场伤兵；再逐卡发总伤兵（统计面板逐卡读）。
    for (i, c) in rec.atk.iter().enumerate().take(3) {
        s.push_str(&format!("#68,{},{},{}", i + 1, c.hp_after, c.wounded));
    }
    for (j, c) in rec.def.iter().enumerate().take(3) {
        s.push_str(&format!("#68,{},{},{}", 4 + j, c.hp_after, c.wounded));
    }
    for (i, c) in rec.atk.iter().enumerate().take(3) {
        s.push_str(&format!("#6p,{},{}", i + 1, c.wounded_total));
    }
    for (j, c) in rec.def.iter().enumerate().take(3) {
        s.push_str(&format!("#6p,{},{}", 4 + j, c.wounded_total));
    }
    s.push_str("#0d#3j,0");
    s
}

/// 势力值（AttrUser.power）：客户端个人榜 <500 直接清空（RankingOverview），
/// 公会总览也读它。原版是英雄战力+领地+建筑的汇总，这里按已有数据近似，
/// 保底 500 让面板有内容。
impl UserCtx {
    pub fn forces_power(&self) -> i32 {
        let hero_power: i32 = self
            .heroes
            .iter()
            .map(|h| h.level as i32 * 40 + h.advance as i32 * 200)
            .sum();
        500 + hero_power + self.lands.len() as i32 * 60 + self.level * 20
    }
}

fn user_guild_name(user: &UserCtx) -> String {
    if user.guild_id <= 0 {
        return String::new();
    }
    crate::guild::guild_name_of(user.guild_id).unwrap_or_default()
}

fn pb_user(user: &UserCtx) -> pb::User {
let eff = user.city_effect();
// 兵营等级决定兵力上限加成（客户端 HeroUtil.getHeroMaxHpInCommonArmy）。
let bing_lv = user.build_level(30);
pb::User {
user_id: user.user_id as i32,
name: user.name.clone(),
level: user.level,
city_wid: user.city_wid(),
// 钻石余额：充值发货（HTTP transaction）会改它，顶栏 AttrUser.diamondCur 随之刷新。
diamond: user.diamond,
country: "CN".into(),
language: "zh".into(),
guide: user.guide,
lands: user.lands.len() as u32,
field_add: crate::land::field_add(&user.lands),
res: user.res,
deploys: user.deploys.clone(),
army_max: eff.army_max,
army_pos_front: eff.army_pos_front,
power: user.forces_power(),
guild_id: user.guild_id,
guild_name: user_guild_name(user),
reg_time: user.born,
heroes: user.heroes.iter().map(|h| {
let deployed = user.deploys.iter().any(|(_, hu)| *hu == h.uid);
let max_hp = hero_max_hp(h, bing_lv);
// 兵力来源：
//   未上阵            -> 0（详情显示 0/上限，未上阵的卡不该带兵）
//   hp_cur 已记录      -> 用它（征兵结算后就是满编）
//   上阵但还没征兵      -> 上限的 40%，这样「征兵」按钮才是可用的：
//                         HeroUtil.getArmyNeedConscript 只在 hp < 上限时
//                         才让部队面板出现征兵；写死成满兵就等于永远不能征兵。
let hp = if !deployed {
// 没上阵 = 没带兵（详情显示 0/上限，客户端据此让它可当素材）。
0
} else if user.conscripted {
// 老存档迁移用：整队视为满编。
max_hp
} else {
// 上阵武将：基础兵力起步（1 级 100），且**永不低于基础兵力**。
// 旧实现写 `上限*2/5`，1 级上限 100 时算出 40 —— 玩家看到的就是
// 「1 级武将只有 40 兵」，还会被客户端当成「不满编」反复提示征兵。
hero_eff_hp(h, max_hp)
};
pb::Hero {
uid: h.uid,
hero_id: h.hero_id,
level: h.level,
advance: h.advance,
hero_type: h.hero_type,
skill: h.skill.clone(),
attack_add: h.attack_add,
defence_add: h.defence_add,
destroy_add: h.destroy_add,
intel_add: h.intel_add,
speed_add: h.speed_add,
point_left: h.point_left,
awake_state: h.awake_state,
lock_state: h.lock_state,
hp,
state: h.state,
// 伤兵数直接由「上限 - 当前」派生，别读存档里的旧值：
// 老档里 1 级武将存着 wounded=60（当时上限 100、hp 40），
// 现在 hp 被抬到 100 后若不重算，详情页会同时显示「100 兵 / 60 伤兵」。
wounded: if hp > 0 { (max_hp - hp).max(0) } else { 0 },
// 征兵中：把「本次补多少」和到点时间一起下发，部队面板兵力条才会显示
// `40+252` 并画出征兵进度；否则恒为 0，看起来像点击没生效。
hp_adding: if h.state == 1 { h.recruit_add.max(0) } else { 0 },
hp_end: if h.state == 1 { h.recruit_end } else { 0 },
hurt_end: h.hurt_end,
energy: h.energy,
}
}).collect(),
skill_value: user.skill_value,
skills: user.skills.iter().map(|s| pb::UserSkill {
uid: s.uid,
skill_id: s.skill_id,
research_num: s.research_num,
leared_num: s.leared_num,
progress: s.progress,
skill_type: s.skill_type,
}).collect(),
}
}

// The client expects Msg.Login through the pb callback channel. regionState
// false aborts world entry (login flow continues with create-character), true
// makes LoginGUI.onLoginComplete enter the world.
fn login_json_cmd(cmd_id: u32, cfg: &Config, user: &UserCtx) -> Packet {
    let attr = pb::player_attr(&pb_user(user));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as u32).unwrap_or(0);
    let login = pb::msg_login(user.user_id, now, user.has_char, Some(&attr));
    let pb = pb::snappy_compress(&login);
    let payload = if user.has_char {
        game_info_json(user)
    } else {
        region_list_json(cfg)
    };
    let kind = if user.has_char { user.region } else { 0 };
    let json = format!(
        "[1,[{uid},\"localsid-{uid}\",0,{now}],{kind},{payload}]",
        uid = user.user_id
    );
    log_line(&format!(
        "[user {}] -> GCJsonCmd cmd={} pb={} bytes (Msg.Login {} raw, snappy, regionState={})",
        user.user_id,
        cmd_id,
        pb.len(),
        login.len(),
        user.has_char
    ));
    if std::env::var_os("MOCK_DEBUG_LOGIN").is_some() {
        log_line(&format!("[user {}] login payload {}", user.user_id, payload));
    }
    let gc = JsonCmd { cmd_id, json: json.into_bytes(), pb };
    Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gc))
}

/// 解析 cmd 10 请求体 `[[battleId,...]]` 里的 battleId 列表（顺序即客户端
/// m_reportProfileDataList 的顺序）。解析不出时返回空表，调用方回退为全量。
fn requested_battle_ids(text: &str) -> Vec<i64> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            cur.push(ch);
        } else if !cur.is_empty() {
            if let Ok(v) = cur.parse::<i64>() {
                out.push(v);
            }
            cur.clear();
        }
    }
    if let Ok(v) = cur.parse::<i64>() {
        out.push(v);
    }
    out
}

// The pb half of a GCJsonCmd reply. Create (cmd 2) needs it: the client's pb
// listener decodes Msg.Create and enters the world from playerAttr.
fn reply_pb(cmd_id: u32, user: &UserCtx, text: &str) -> Vec<u8> {
    match cmd_id {
        2 => {
            let attr = pb::player_attr(&pb_user(user));
            pb::snappy_compress(&pb::msg_create(true, Some(&attr)))
        }
        // One battle report per conquered land: battleId = 1..n matches the
        // land's conquest order (the client keys report rows by battleId).
10 => {
            // 战报列表逐条来自战斗快照：battleId 递增（重复攻打同一地块
            // 也各有一条），attackHp/defendHp = 战前逐卡兵力之和。
            // ReportData.receiveProfileReport 会 decode 这份 pb 填进
            // m_reportProfileDataList；pb 为空时列表项拿不到 m_battleReport，
            // UI 就停在 HeroAvatar 蓝图默认值（黑卡框 / BLADE OF W... / 30000）。
            // 训练（演武）战报也走同一份 profile：客户端开演武战报面板时发的
            // id 列表里就含 battleId >= EX_BATTLE_BASE（如
            // json=[[1000004,1000003,...]]）。
            //
            // 必须按客户端请求的 id 过滤：m_reportProfileData 只装了当前面板
            // 对应表（Tb_battle_report_attack 或 Tb_battle_report_exersice）
            // 的行，全量回 70 条会让第一条普通战报的 battleId 在演武面板里
            // 查不到，receiveProfileReport 的
            // m_reportProfileData[info.battleId][k] = info[k] 直接抛
            // TypeError 并中断整次分发，面板全白。
            let wanted = requested_battle_ids(text);
            let reports: Vec<Vec<u8>> = user
                .battles
                .iter()
                .filter(|rec| wanted.is_empty() || wanted.contains(&(rec.battle_id as i64)))
                .map(|rec| pb::battle_report_info(rec, &user.name))
                .collect();
            pb::snappy_compress(&pb::battle_report_profile_list(&reports))
        }
        // Detail report: the client asks for one battleId at a time
        // (GET_THE_BATTLE_REPORT_CMD json=[battleId]). Echo it back so the panel
        // keys its rows correctly instead of always showing battle 1.
        //
        // Report body format (reversed from ReportData.anlayeReport +
        // ReportAnalyze.analyze/parseReportAtom): the raw body is a ","-joined atom
        // list where every action code is TWO LOWERCASE base-36 chars ("0e" = 14).
        // anlayeReport converts the first pair (and the pair after every '#')
        // through StringUtil.ThirtySixToDecimal, inserts "," separators, and keeps
        // the '#' atom delimiters; atoms made of uppercase letters or indexes > 500
        // produce a negative/garbage index that later gets [0]-indexed off
        // m_warRoundKeyword and throws a TypeError inside receiveOneReport.
        //
        // Atom 14 = initArmy: "14,<pos>,<heroId>,..." populates attacker slots
        // 1..3 and defender slots 4..6 of the BattleAnimationData (DetailReportUI
        // builds both formation panels and their HeroCards from it — the newbie
        // guide's finger targets DetailReportAttackFormationItem/... panelHero1/
        // HeroCard/panelSoldier and DetailReportDefendFormationItem/.../panelHero2
        // require these heroes). "02"(BeforeWarStart) "08"(warBegin) "09,1"
        // (roundIndex) "0d"(WarEnd) are pass-through session markers that
        // parseReportAtom treats as ordinary atoms, so the log stays empty and the
        // panel opens with header/result/formations intact.
        11 => {
            // 战报详情按 battleId 取**战斗快照**生成（不再按 lands 下标现算）：
            // 每场战斗一条快照，战前/战后兵力、伤兵是战斗当刻的真实逐卡数值。
            // 5p=warInit(slot,level,army) 里的 army 是**本卡兵力**（卡片下方
            // 「X n级 兵力：m」标签读它），68=armyAfter(slot,战后兵力,本场伤兵)，
            // 6p=wounded_soldier(slot,总伤兵=max-战后)。找不到快照（旧档/越界）
            // 时退到最近一条，面板至少能打开。
            let battle_id = json_int_at(text, 0).unwrap_or(1) as i32;
            let rec = user
                .battles
                .iter()
                .find(|b| b.battle_id == battle_id)
                .or_else(|| user.battles.last());
            let report = match rec {
                Some(r) => report_body(r),
                None => String::new(),
            };
            log_line(&format!(
                "[battle] report detail id={battle_id} body={report}"
            ));
            pb::snappy_compress(&pb::battle_report_detail(battle_id, &report))
        }
        // 公会读类 cmd：protobuf（GuildOverviewInfo / GuildMemberList / ...）。
        100 | 103 | 104 | 111 | 112 | 121 | 136 | 148 => {
            let uv = crate::guild::UserView {
                account: user.account.clone(),
                user_id: user.user_id,
                name: user.name.clone(),
                region: user.region as u32,
                power: user.forces_power() as u32,
            };
            crate::guild::pb_reply(cmd_id, &uv)
        }
        _ => Vec::new(),
    }
}

// userGameInfo carried by cmd 1 / cmd 2 json: [userDataTables, notices,
// dailyFirst, guildMarks, guildRelations]. user_stuff.joined_custom_channel is
// read as the chat channel cache list and must be an array, otherwise
// ChatDataChannel.m_cacheChannelVoList ends up undefined.
// Tb_user_exercise 行在此随登录包下发（客户端 ExerciseData.getExerciseInfo
// 直接读它）；训练地格表行量大（16 条），由 CG_CONNECT 后的 90005 补推。
fn game_info_json(u: &UserCtx) -> String {
    let st = &u.exercise;
    format!(
        "[[[\"Tb_user_stuff\",[{{\"userid\":{uid},\"notify\":\"\",\"joined_custom_channel\":[],\"goods_bought\":\"\"}}]],\
[\"Tb_user_exercise\",[{{\"user_id\":{uid},\"cur_exercise_id\":{cur},\"cur_coordinate\":{coord},\"exercise_count\":{cnt},\"last_refrsh_time\":{lr},\"exercise_reward_state\":{rs},\"exercise_reward\":\"{rw}\",\"exercise_statistic\":\"\",\"exercise_total\":{tot},\"win_count\":{win}}}]],\
[\"Tb_user_revenue\",[{tax_row}]]],[],0,[],[]]",
        uid = u.user_id,
        cur = st.cur_id,
        coord = st.cur_coordinate,
        cnt = st.count,
        lr = st.last_refresh,
        rs = st.reward_state,
        rw = crate::exercise::ex_drops(st.cur_id),
        tot = st.total,
        win = st.win_count,
        tax_row = u.tax.row_json(u.user_id),
    )
}

fn region_list_json(cfg: &Config) -> String {
    fs::read_to_string(cfg.fix("regions.json"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            "[{\"region_id\":1,\"state\":0,\"percent\":0,\"default\":1}]".to_string()
        })
}

// data/pushes.txt: "<trigger>=<push_cmd>:<json>", one per line. After the
// trigger cmd is answered, the extra packet is pushed on the same connection.
// 只重推 2008 世界视图（复用 90003 心跳的夹具）。放弃开始/取消/到期这些
// 「地块状态变了但不是心跳」的时机，需要立刻让大地图刷新一遍。
fn push_world_view(
    s: &mut TcpStream,
    peer: &SocketAddr,
    user: &UserCtx,
    cfg: &Config,
) -> std::io::Result<()> {
    for (push_cmd, push_json) in pushes_for(90003, cfg) {
        if push_cmd != 2008 {
            continue;
        }
        let json = substitute(&push_json, user, cfg);
        let gp = JsonCmd { cmd_id: 2008, json: json.clone().into_bytes(), pb: Vec::new() };
        log_line(&format!("[{peer}] -> push GCJsonCmd cmd=2008 json={json}"));
        send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
    }
    Ok(())
}

fn pushes_for(cmd_id: u32, cfg: &Config) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    let Ok(text) = fs::read_to_string(cfg.fix("pushes.txt")) else {
        return out;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        if k.trim().parse::<u32>().ok() != Some(cmd_id) {
            continue;
        }
        let Some((pc, json)) = v.split_once(':') else { continue };
        if let Ok(pc) = pc.trim().parse::<u32>() {
            out.push((pc, json.trim().to_string()));
        }
    }
    out
}

// data/world_spawn.txt: region_id \t x \t y (client DB_world_anchor.anchor_wid).
fn spawn_for_region(region: i32, cfg: &Config) -> Option<(i32, i32)> {
    let text = fs::read_to_string(cfg.fix("world_spawn.txt")).ok()?;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 3 || f[0].parse::<i32>().ok() != Some(region) {
            continue;
        }
        return Some((f[1].parse().ok()?, f[2].parse().ok()?));
    }
    None
}

// data/city_facades.txt: "<city_level>\t<facade>". The facade is the 9x9
// assembly sheet: char 0 = center building, char 1 = wall style
// ('2' player wall, '4' high wall, '3' npc wall, '~' none), chars 2+ place
// buildings clockwise from the cell NW of the center ('~' empty; the sprite
// id is the char's ASCII code, see _peek/parts/gallery.html). The row with
// the greatest level <= the user's level wins, so the same city re-renders
// bigger as {facade} on every world-view push once its level grows.
fn facade_for(level: i32, cfg: &Config) -> String {
    let mut best: Option<(i32, String)> = None;
    if let Ok(text) = fs::read_to_string(cfg.fix("city_facades.txt")) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((lv, fc)) = line.split_once('\t') else { continue };
            let Ok(lv) = lv.trim().parse::<i32>() else { continue };
            if lv <= level && best.as_ref().map(|(b, _)| lv > *b).unwrap_or(true) {
                best = Some((lv, fc.trim().to_string()));
            }
        }
    }
    best.map(|(_, f)| f).unwrap_or_else(|| "2".to_string())
}

// Per-character token substitution applied to every outgoing json fixture.
// 设施/城池表行，供 90005 的 DbDataChange.changeData 消费。
// {build_rows}   带前导逗号的若干行，嵌进 pushes.txt 已有的数组；
// {build_packet} 完整顶层数组，供建筑命令单独推一次。
fn build_rows(u: &UserCtx) -> String {
    let e = u.city_effect();
    let wid = u.city_wid();
    let lv = u.build_level(10).max(1);
    let name = escape_json(&u.name);
    // 兵站 3 级 +1 征兵队列、5 级 +2（DB_build_cost 的 effect_max "402,1/2;"）。
    let queue_max = 1 + e.army_queue_add;
    // army_queue_cur 是「空闲队列数」而不是「已用数」：
    //   UserCityUtil.getLeaveConscriptQueueInCity 直接把它当剩余槽位返回，
    //   为 0 时 ArmyConscriptManager.dealWithSliderClickChange 会把征兵滑条
    //   强制归零并弹「征兵队列已满，只能使用预备兵进行征兵」(errorTable 219)。
    let queue_free = u.conscript_queue_free();
    // 有在建任务时整城进入 cityState.building=1，并带上起止时间，
    // 客户端 UserCityUtil.effectCitySortFunc 会按 build_time/end_time 排队列。
    let job = u.build_job.as_ref();
    let (city_state, building, city_start, city_end) = job
        .map(|j| (1, j.build_id, j.start, j.end))
        .unwrap_or((0, 0, 0, 0));
    let mut s = format!(
        ",[2,\"Tb_user_city\",{{\"city_wid\":{wid},\"city_type\":1,\"state\":{city_state},\"cityState\":0,\"building\":{building},\"build_time\":{city_start},\"end_time\":{city_end},\"level\":{lv},\"name\":\"{name}\",\"wid\":{wid},\"userid\":{uid},\"redif_cur\":{redif},\"redif_time\":{now},\"redif_add\":10,\"redif_max\":{redif},\"army_queue_cur\":{queue_free},\"army_queue_max\":{queue_max},\"garrison\":\"\",\"extend_wids\":\"\",\"wood_cost\":100,\"iron_cost\":100,\"food_cost\":100}}]",
        uid = u.user_id,
        redif = e.redif_max,
        now = now_u32(),
        queue_max = queue_max,
        queue_free = queue_free
    );
    for (bid, blv) in &u.builds {
        if *blv <= 0 {
            continue;
        }
        // Tb_build.state: 0=normal 1=upgrade 2=demolition。
        // end_time 是 unix 秒；客户端用它减 getServerTime() 画倒计时/算立即完成花费。
        let (st, st_start, st_end, queue) = match job {
            Some(j) if j.build_id == *bid => (j.state, j.start, j.end, 1),
            _ => (0, 0, 0, 0),
        };
        s.push_str(&format!(
            ",[2,\"Tb_build\",{{\"build_id_u\":{wid}{bid},\"build_city_id\":{wid},\"build_id\":{bid},\"level\":{blv},\"state\":{st},\"queue\":{queue},\"end_time\":{st_end},\"build_time\":{st_start}}}]"
        ));
    }
    s.push_str(&format!(
        ",[2,\"Tb_build_effect_city\",{{\"city_wid\":{wid},\"army_max\":{am},\"army_pos_front\":{apf},\"army_queue_add\":{aq},\"garrison_hero_cost\":{ghc},\"army_cost_max\":{acm},\"reside_max\":{am},\
\"recruit_time\":{rt},\"country_recruit_time_han\":0,\"country_recruit_time_wei\":0,\
\"country_recruit_time_shu\":0,\"country_recruit_time_wu\":0,\"country_recruit_time_qun\":0}}]",
        am = e.army_max,
        apf = e.army_pos_front,
        aq = e.army_queue_add,
        ghc = e.garrison_hero_cost,
        acm = e.army_cost_max,
        rt = RECRUIT_TIME_PCT
    ));
    // 每块已占领地块一条 Tb_world_city 行（主键 wid）。客户端 DbDataChange
    // 以 wid 存表，之前只推主城 + 占领当帧那一条，重登后其它领地没有行。
    // 名称带等级与资源类型，和地块详情 / 战报守军同源。
    //
    // belong_city 必须是 0：TerrainMessageUI.getOpContent 只有在
    //   !isOwnExpandProper() && !LandUtil.isOwnland(worldCity.belong_city)
    // 时才把 OP_TYPE_GIVEUP(53) 放进操作列表（MapSelect_Down 的「放弃」按钮）。
    // isOwnExpandProper 读的正是这张表的 belong_city：只要它指向主城且
    // Tb_user_city[主城] 存在，就判定为「主城扩张地」并隐藏放弃按钮。
    // 2008 领地行的第 5 字段本来就是 0，两边保持一致。
    for (w, protect, del) in &u.lands {
        let def = crate::land::land_def(*w);
        // 名字里带上每小时产量，玩家在领地列表/战报里就能直接核对
        // 「这块地到底加的是哪种资源」，不用猜资源面板的数字怎么来的。
        let lname = escape_json(&format!("Lv.{} {}", def.level, def.res_text));
        // 放弃倒计时（clientState.removing=2 + end_time）：
        //   TerrainCountDown 只对 state==removing && end_time!=0 的地块画倒计时；
        //   TerrainMessageUI.setGiveUpType 同样靠 state==removing 判定
        //   give_up_type=1，把底部按钮换成「取消放弃」。
        let dstate = if *del > 0 { 2 } else { 0 };
        let dend = if *del > 0 { *del } else { 0 };
        s.push_str(&format!(
            ",[2,\"Tb_world_city\",{{\"wid\":{w},\"city_type\":2,\"state\":{dstate},\"building\":0,\"end_time\":{dend},\"build_time\":0,\"userid\":{uid},\"union_id\":0,\"name\":\"{lname}\",\"belong_city\":0,\"param\":0,\"durability_cur\":100,\"durability_max\":100,\"protect_end_time\":{protect},\"guard_end_time\":0,\"region\":{region},\"facade\":\"\",\"durability_time\":0}}]",
            w = w,
            uid = u.user_id,
            lname = lname,
            protect = protect,
            region = u.region,
        ));
        // 逐地块的守军 + 资源加成明细。Tb_sys_world_res 在 DbTableDesList
        // 里以 wid 为主键，正好用来承载「这块地对应什么守军、加多少产量」。
        let mut per = [0i32; 4];
        for (t, v) in crate::land::res_output(def.code) {
            if (1..=4).contains(t) {
                per[(*t - 1) as usize] += *v;
            }
        }
        s.push_str(&format!(
            ",[2,\"Tb_sys_world_res\",{{\"wid\":{w},\"land_level\":{lv},\"res_type\":{rt},\"res_output\":\"{rtxt}\",\"wood_add\":{wa},\"stone_add\":{sa},\"iron_add\":{ia},\"food_add\":{fa},\"garrison_hp\":{ghp},\"garrison_hero\":{ghero},\"garrison_level\":{glv}}}]",
            w = w,
            lv = def.level,
            rt = def.res_type,
            rtxt = escape_json(&def.res_text),
            wa = per[0], sa = per[1], ia = per[2], fa = per[3],
            ghp = def.garrison_hp,
            ghero = def.garrison_hero,
            glv = def.garrison_level,
        ));
    }
    s
}

fn build_packet(u: &UserCtx) -> String {
    format!("[{}]", build_rows(u).trim_start_matches(','))
}

fn substitute(s: &str, u: &UserCtx, cfg: &Config) -> String {
    s.replace("{name}", &escape_json(&u.name))
        // 主城新手保护区到期时间：新手期内 = born+48h，过期后 0。
        // Tb_world_city.protect_end_time 与 2008 主城行第 6 字段同源，
        // MapSelect_Top 的 truceItem 用它显示「保护区剩余时间」倒计时。
        .replace("{city_protect}", &u.city_protect_end(now_u32()).to_string())
        .replace("{user_id}", &u.user_id.to_string())
        .replace("{city_wid}", &u.city_wid().to_string())
        .replace("{region}", &u.region.to_string())
        .replace("{facade}", &facade_for(u.level, cfg))
        .replace("{x_min}", &(u.city_x - 8).to_string())
        .replace("{x_max}", &(u.city_x + 8).to_string())
        .replace("{y_min}", &(u.city_y - 8).to_string())
        .replace("{y_max}", &(u.city_y + 8).to_string())
        .replace("{x}", &u.city_x.to_string())
        .replace("{y}", &u.city_y.to_string())
        .replace("{lands_rows}", &lands_rows(u))
        .replace("{build_packet}", &build_packet(u))
        .replace("{build_rows}", &build_rows(u))
        // 放弃领地后立刻按剩余地块重建战报列表（battleId 会重排），
        // 否则客户端战报列表还留着被放弃地块那一条。
        .replace("{report_rows}", &battle_report_rows_json(u))
}

// Territory rows for occupied lands, appended to the 2008 packet[2] array.
// 11 fields per row (stride verified in TerrainData.receiveData); cityType 2
// = landTypeDefine.owned_land, userId = conqueror so the tile renders as ours.
// Field index 6 is protectEndTime -> TerrainData.setProtectEndTimeData draws
// the 免战 shield + countdown while it is in the future.
fn lands_rows(u: &UserCtx) -> String {
    u.lands
        .iter()
        .map(|(w, protect, _)| {
            format!(
                ",{},{},2,{},\"{}\",0,{},0,0,0,0",
                w / 10000,
                w % 10000,
                u.user_id,
                escape_json(&u.name),
                protect
            )
        })
        .collect()
}

// cmd 6 占领推送夹具（pushes.txt）的替换键：目标地块、免战结束时间、
// 战报 battleId / 时间 / 英雄。阶段 2 延迟推送时重新取当前时间。
fn conquer_extra(user: &UserCtx, wid: i32, army_id: i32) -> Vec<(&'static str, String)> {
    // 战报里的守军必须与点地块时 cmd 21/22 看到的守军同源。
    let def = crate::land::land_def(wid);
    let v = vec![
        ("{army_id}", army_id.to_string()),
        ("{land_level}", def.level.to_string()),
        ("{land_code}", def.code.to_string()),
        ("{land_res_type}", def.res_type.to_string()),
        // 与 build_rows() 里逐块 Tb_world_city.name 保持同一套写法，避免
        // 占领当帧推一行、随后 build_packet 又推一行，名字来回跳。
        ("{land_name}", escape_json(&format!("Lv.{} {}", def.level, def.res_text))),
        ("{garrison_hp}", def.garrison_hp.to_string()),
        ("{garrison_count}", def.garrison_count.to_string()),
        ("{defend_hero_id}", def.garrison_hero.to_string()),
        ("{defend_level}", def.garrison_level.to_string()),
        ("{defend_hp}", def.garrison_hp.to_string()),
        ("{defend_name}", escape_json(&def.garrison_name)),
        ("{wid_name}", escape_json(&def.name)),
        ("{target_wid}", wid.to_string()),
        ("{target_x}", (wid / 10000).to_string()),
        ("{target_y}", (wid % 10000).to_string()),
        // 占领不带免战（见 cmd 6）：push 里的 protect_end_time 必须是 0，
        // 否则客户端 setProtectEndTimeData 会画盾牌并拦扫荡（errorTable_218）。
        ("{protect_end}", "0".to_string()),
        // Battle report row (Tb_battle_report_attack) rides on {report_rows}
        // (the full battle-snapshot list). battleId = the battle just settled
        // (monotonically increasing, never re-indexed).
        (
            "{battle_id}",
            user.battles.last().map(|b| b.battle_id).unwrap_or(0).to_string(),
        ),
        ("{report_time}", now_u32().to_string()),
        (
            "{hero_id}",
            user.heroes.first().map(|h| h.hero_id).unwrap_or(100003).to_string(),
        ),
    ];
    v
}

// substitute() plus per-request keys (conquer target / army id).
fn substitute_with(s: &str, u: &UserCtx, cfg: &Config, extra: &[(&str, String)]) -> String {
    let mut out = substitute(s, u, cfg);
    for (k, v) in extra {
        out = out.replace(k, v);
    }
    out
}

// data/login_cmds.txt: whitespace/comma separated cmd ids probed after CGConnect.
fn login_cmd_ids(cfg: &Config) -> Vec<u32> {
    if let Ok(text) = fs::read_to_string(cfg.fix("login_cmds.txt")) {
        let ids: Vec<u32> = text
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter_map(|s| s.trim().parse().ok())
            .collect();
        if !ids.is_empty() {
            return ids;
        }
    }
    vec![cfg.login_cmd_id]
}

/// Send Msg.AttrUpdateList on cmd 90005 — the channel the client routes to
/// AttrChangeUtil.updateData. The cmd=1 login pb callback is unregistered after
/// the first login, so attr refreshes MUST ride on 90005.
/// 当前所有在途队伍的 AttrArmy 覆盖。两阶段的 begin 都可由
/// `due - MARCH_SECONDS` 反推（phase0 due = 出发时刻 + MARCH_SECONDS，
/// phase1 due = 到达时刻 + MARCH_SECONDS）；方向恒为 from=主城 / to=地块，
/// 由客户端按 armyState 自行翻转 returning 的箭头。
fn march_occs(user: &UserCtx) -> Vec<pb::ArmyOcc> {
    let home = user.city_wid();
    user.marches
        .iter()
        .map(|m| pb::ArmyOcc {
            slot: m.slot,
            state: if m.phase == 0 { 1 } else { 4 },
            from_wid: home,
            target_wid: m.wid,
            begin: m.due.saturating_sub(MARCH_SECONDS) as u32,
            end: m.due as u32,
        })
        .collect()
}

/// 组一条 90005 属性刷新包（json 头 + pb 属性表）。游戏连接线程与 HTTP
/// 支付线程共用：后者把包排进 Shared 队列，前者取出来写给客户端。
pub fn attr_refresh_packet(user: &UserCtx, removed_heroes: &[i32], removed_skills: &[i32]) -> Packet {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0);
    let occs = march_occs(user);
    let updates = pb::snappy_compress(&pb::attr_update_list(
        &pb_user(user),
        &occs,
        removed_heroes,
        removed_skills,
    ));
    let refresh = JsonCmd {
        cmd_id: 90005,
        json: format!(
            "[1,[{uid},\"localsid-{uid}\",0,{now}],{kind},[]]",
            uid = user.user_id,
            kind = user.region
        )
        .into_bytes(),
        pb: updates,
    };
    Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&refresh))
}

/// 支付发货：客户端 PurchaseData.requestPurchase 拿到订单号后调原生 SDK，
/// 而单机渠道包没有 Google 结算环境，payProduct 不会回调。因此 mock 把
/// 「transaction 请求到达」直接当支付成功：加钻石、落盘，返回一条 90005
/// 属性刷新包，由 Shared 队列交给游戏连接线程推给客户端。
/// 支付发货结果：Delivered=已加钻石并生成推送包；Duplicate=5 秒内的重复
/// 请求（忽略，避免连点刷钻石）；NoChar=账号没有角色，无法发货。
pub enum PurchaseOutcome {
    Delivered(Packet),
    Duplicate,
    NoChar,
}

pub fn grant_purchase(
    shared: &Shared,
    cfg: &Config,
    account: &str,
    product_id: &str,
    add_diamond: i32,
) -> PurchaseOutcome {
    if account.is_empty() {
        return PurchaseOutcome::NoChar;
    }
    if !shared.claim_grant(account) {
        log_line(&format!(
            "[purchase] duplicate suppressed account {account} product {product_id}"
        ));
        return PurchaseOutcome::Duplicate;
    }
    let mut u = UserCtx::new();
    u.load(account, &cfg.data_dir, cfg);
    if !u.has_char {
        return PurchaseOutcome::NoChar;
    }
    let add = add_diamond.max(0);
    u.diamond += add;
    u.save(&cfg.data_dir);
    log_line(&format!(
        "[purchase] account {account} product {product_id} +{add} diamond -> {}",
        u.diamond
    ));
    PurchaseOutcome::Delivered(attr_refresh_packet(&u, &[], &[]))
}

/// 一次 90005 attr 刷新。行军覆盖不再由调用方传，而是由 user.marches 自动
/// 生成：征兵完成、重伤到期、后台改档等任意一次刷新都会推全部 5 行
/// AttrArmy，若只带一个 occ 就会把其它队伍的 armyState 清成 0。
fn send_attr_refresh(
    s: &mut TcpStream,
    peer: &SocketAddr,
    user: &mut UserCtx,
) -> std::io::Result<()> {
    let rm_heroes = std::mem::take(&mut user.remove_heroes);
    let rm_skills = std::mem::take(&mut user.remove_skills);
    let refresh = attr_refresh_packet(user, &rm_heroes, &rm_skills);
    log_line(&format!(
        "[{peer}] -> push GCJsonCmd cmd=90005 pb={} bytes (attr refresh)",
        refresh.body.len()
    ));
    send(s, peer, refresh)
}

/// The parts of a character row the client can display. Used to notice that the
/// admin UI rewrote characters.txt behind a live connection's back.
type CharSnapshot = (
    u32,
    String,
    i32,
    i32,
    i32,
    i32,
    Vec<(i32, u32, u32)>,
    Vec<(i32, i32)>,
    Vec<Hero>,
    i32,
    Vec<UserSkill>,
);

fn snapshot_of(u: &UserCtx) -> CharSnapshot {
    (
        u.user_id,
        u.name.clone(),
        u.level,
        u.guide,
        u.city_x,
        u.city_y,
        u.lands.clone(),
        u.deploys.clone(),
        u.heroes.clone(),
        u.skill_value,
        u.skills.clone(),
    )
}

/// Re-read this connection's row from characters.txt and report whether it
/// changed, i.e. whether the admin UI edited it. Reloading in place also means
/// the next game-side save persists the new values instead of the stale ones.
fn reload_from_disk(u: &mut UserCtx, cfg: &Config) -> bool {
    let before = snapshot_of(u);
    let account = u.account.clone();
    u.load(&account, &cfg.data_dir, cfg);
    u.has_char && before != snapshot_of(u)
}

fn send(s: &mut TcpStream, peer: &SocketAddr, pkt: Packet) -> std::io::Result<()> {
    let raw = pkt.encode();
    log_line(&format!(
        "[{peer}] <- TX id={} ({}) len={}",
        pkt.id,
        pkt.name(),
        pkt.body.len()
    ));
    s.write_all(&raw)?;
    s.flush()
}

// LCRetCharLogin body order follows Packets::LCRetCharLogin::Read:
// u32 result, u32 port, char ip[50], u32 user_key, u64 user_guid.
// A zero result makes the client switch to GamePro_ChangeScene and connect here.
fn lc_ret_char_login(cfg: &Config, user: &UserCtx) -> Packet {
    let mut b = Vec::new();
    wire::put_u32(&mut b, 0); // result
    wire::put_u32(&mut b, cfg.advertise_port as u32);
    wire::put_fixed_str(&mut b, &cfg.advertise_host, 50);
    wire::put_u32(&mut b, 0); // user key
    b.extend_from_slice(&(user.user_id as u64).to_le_bytes());
    Packet::new(wire::LC_RET_CHAR_LOGIN, b)
}

fn log_packet(peer: &SocketAddr, pkt: &Packet) {
    let n = pkt.body.len();
    let take = n.min(96);
    let hex: String = pkt.body[..take].iter().map(|b| format!("{b:02x}")).collect();
    // 每个包原本写 3 行（RX / hex / txt），而 CGJsonCmd 那行已带完整明文 json。
    // 合并成一行，高频心跳下能省掉 2/3 的日志写入。
    log_line(&format!(
        "[{peer}] RX id={} ({}) flags={} len={n} hex={hex}",
        pkt.id,
        pkt.name(),
        pkt.flags
    ));
}

// cmd 301 (CARD_RECRUIT) draw pool: (heroId, heroType), ids must exist in
// DB_hero. Draws cycle through the pool; each becomes an AttrHero row with
// advance=0 / level 1. heroType 直接取 DB_hero.hero_type（客户端展示兵种）。
// 每个武将自带 skill_init 作为 1 级初始技能（DB_hero.skill_init）。
const HERO_POOL: [(i32, i32); 4] = [(100003, 3), (100004, 3), (100005, 1), (100006, 2)];

// cmd 204 (MAIL_INFO) carries [mailId, mailType]. MailData.receiveMailDetail
// keys the detail by that id and reads [6] as the mail source, where 0 means
// inbox; replying with any other source makes getMailDetailList return
// undefined and the listener throws. Layout: [id, text, attachment,
// confirm_content, url, reason, source].
fn mail_detail_reply(arg_json: &str) -> String {
    let body = arg_json.trim().trim_start_matches('[');
    let id = body.split(',').next().map(str::trim).unwrap_or("900001");
    format!(
        "[{id},\"欢迎来到燃烧之地！\\n\\n这里记录着你的每一次出征与建设。愿你的旗帜永远飘扬。\",\"\",\"\",\"\",0,0]"
    )
}

// data/skip_guide.txt: "0" 恢复新手引导；任意其他内容/缺省 = 跳过。
// 置 15 是因为 CommonData.NewbiePhases.PHASE_FINISH = 15，login pb 里
// AttrUser.newbieGuide >= 15 时客户端 isNewbieTaskFinished() 直接为真。
fn skip_guide(cfg: &Config) -> bool {
    let Ok(text) = fs::read_to_string(cfg.fix("skip_guide.txt")) else {
        return true;
    };
    text.trim() != "0"
}

// data/replies.txt: one "<cmd_id>=<json>" per line, or "default=<json>".
// Reloaded on every request so replies can be tuned without restarting.
fn replies_for(cmd_id: u32, cfg: &Config) -> String {
    let mut default = cfg.default_reply.clone();
    if let Ok(text) = fs::read_to_string(cfg.fix("replies.txt")) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let key = k.trim();
            let val = v.trim();
            if key == "default" {
                default = val.to_string();
            } else if key.parse::<u32>().ok() == Some(cmd_id) {
                return val.to_string();
            }
        }
    }
    default
}

// cmd 710 (CHAT) payload: [server_channel_id, sub_type, msg, param,
// channel_id_indeed?]. The reply itself is a no-op on the client, so echo the
// message as a 2100 (NOTIFY_CHAT_MSG) push to make it appear in the panel.
fn chat_echo(cmd_id: u32, arg_json: &str, u: &UserCtx) -> Option<(u32, String)> {
    if cmd_id != 710 {
        return None;
    }
    let ch = json_int_at(arg_json, 0).unwrap_or(0) as i32;
    let sub = json_int_at(arg_json, 1).unwrap_or(0) as i32;
    let msg = json_string_at(arg_json, 2).unwrap_or_default();
    if msg.trim().is_empty() {
        return None;
    }
    let indeed = json_int_at(arg_json, 4).unwrap_or(ch as i64) as i32;
    let now = now_u32();
    let chat_id = now as u64 * 1000 + (u.user_id as u64 % 1000);
    let region = if ch == 3 { u.region } else { 0 };
    let vo = format!(
        "[{chat_id},{sub},{uid},\"{name}\",\"{msg}\",{now},{region},\"\",0,\"{{}}\",0,{indeed},1,0,\"\"]",
        uid = u.user_id,
        name = escape_json(&u.name),
        msg = escape_json(&msg),
        now = now,
        region = region,
        indeed = indeed,
        chat_id = chat_id
    );
    Some((2100, format!("[{ch},{vo}]")))
}

fn now_u32() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0)
}

// CLAskLogin login_info is [0,"10001",[...],...]; the account id is element 1.
fn parse_account(info: &str) -> String {
    if let Some(acc) = json_string_at(info, 1) {
        return acc;
    }
    if let Some(n) = json_int_at(info, 1) {
        return n.to_string();
    }
    "10001".to_string()
}

// Minimal top-level JSON array element scanner: returns element `idx` as raw
// text, honoring strings and nested arrays/objects.
pub(crate) fn json_elem_at(s: &str, idx: usize) -> Option<String> {
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    let mut cur = String::new();
    let mut n = 0usize;
    for ch in s.chars() {
        if in_str {
            cur.push(ch);
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_str = true;
                if depth >= 1 {
                    cur.push(ch);
                }
            }
            '[' | '{' => {
                if depth >= 1 {
                    cur.push(ch);
                }
                depth += 1;
            }
            ']' | '}' => {
                depth -= 1;
                if depth >= 1 {
                    cur.push(ch);
                }
            }
            ',' if depth == 1 => {
                if n == idx {
                    let t = cur.trim();
                    return if t.is_empty() { None } else { Some(t.to_string()) };
                }
                n += 1;
                cur.clear();
            }
            ',' => {
                if depth > 1 {
                    cur.push(ch);
                }
            }
            c => {
                if depth >= 1 {
                    cur.push(c);
                }
            }
        }
    }
    if n == idx {
        let t = cur.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    None
}

fn json_string_at(s: &str, idx: usize) -> Option<String> {
    let elem = json_elem_at(s, idx)?;
    let t = elem.trim();
    if t.starts_with('"') && t.ends_with('"') && t.len() >= 2 {
        Some(unescape_json(&t[1..t.len() - 1]))
    } else {
        None
    }
}

pub(crate) fn json_int_at(s: &str, idx: usize) -> Option<i64> {
    if let Some(elem) = json_elem_at(s, idx) {
        if let Ok(v) = elem.trim().parse::<i64>() {
            return Some(v);
        }
    }
    // Fallback for object-shaped payloads: first integer in the text.
    let mut num = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() || (ch == '-' && num.is_empty()) {
            num.push(ch);
        } else if !num.is_empty() {
            break;
        }
    }
    num.parse().ok()
}

/// 解析征兵面板下发的 `[recruitType, [[heroUid, num], ...]]`。
/// ArmyConscriptUtil.requestNewAddRecruit 的请求体就是这个形状；
/// 旧入口 ARMY_RECRUIT(33) 也可能只带 `[]`，此时返回空表示「按需补满」。
fn json_conscript_reqs(text: &str) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    let Some(start) = text.find("[[") else { return out };
    let inner = &text[start + 1..];
    let mut depth = 0i32;
    let mut end = inner.len();
    for (i, c) in inner.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    end = i;
                    break;
                }
            }
            _ => {}
        }
    }
    for pair in inner[..end].split("],[") {
        let nums: Vec<i32> = pair
            .split(|c: char| !c.is_ascii_digit() && c != '-')
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse().ok())
            .collect();
        if nums.len() >= 2 {
            out.push((nums[0], nums[1]));
        }
    }
    out
}

fn unescape_json(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('/') => out.push('/'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

pub(crate) fn escape_json(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 旧档迁移：3 张相同 hero_id 的守军快照（早期「3 卡均分兵力」格式）
    /// 读进来后必须被 defender_cards(wid) 重建，否则战报守军与地块详情
    /// （同一份 land_def）对不上——玩家看到的就是「地块兵力完全是乱的」。
    #[test]
    fn legacy_three_identical_cards_are_rebuilt() {
        let dir = std::env::temp_dir().join(format!("sd_battle_mig_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        // wid 1500913 = Lv1 木材地：正确守军是 1 张 120 兵，旧档写成 3 张 200 兵。
        let legacy = "10001\t1\t1500913\t1794722904\t\
100003:1:5:0:1:100:100:0:0;100005:1:0:0:1:100:100:0:0;100003:0:0:0:1:0:0:0:0\t\
100178:1:0:0:3:200:0:200:200;100178:1:0:0:3:200:0:200:200;100178:1:0:0:3:200:0:200:200";
        std::fs::write(dir.join("battles.txt"), format!("{legacy}\n")).unwrap();
        let v = read_battles(dir.to_str().unwrap(), "10001");
        assert_eq!(v.len(), 1);
        let want = defender_cards(1500913, 0);
        assert_eq!(v[0].def, want, "旧快照未被重建");
        assert_eq!(v[0].def_hp(), crate::land::GARRISON_HP_PER_CARD[0]);
        assert_eq!(v[0].def.len(), 1, "Lv1 守军应只有 1 张卡");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 已经是新格式（与队伍池一致）的行不得被误改。
    #[test]
    fn current_format_row_is_untouched() {
        let dir = std::env::temp_dir().join(format!("sd_battle_keep_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let rec = BattleRecord {
            battle_id: 7,
            wid: 1450922,
            time: 1794758519,
            atk: defender_cards(1450922, 0),
            def: defender_cards(1450922, 0),
            won: true,
            report_body: None,
        };
        let line = rec.to_line("10001");
        std::fs::write(dir.join("battles.txt"), format!("{line}\n")).unwrap();
        let v = read_battles(dir.to_str().unwrap(), "10001");
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].def, rec.def, "新格式行被误改");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 线上 data/battles.txt 里不允许再有「3 张相同卡」的旧快照：
    /// 每次改动 land.rs 的队伍池/每卡兵力后，老战报必须仍与地块一致。
    /// 旧记录都是单军快照，与第 1 波守军军队对齐；多军地块（Lv6-9）的第 2
    /// 波战报（实机联调会产生）则与第 2 支军队对齐。
    #[test]
    fn shipped_battles_txt_has_no_legacy_snapshots() {
        let path = format!("{}/data/battles.txt", env!("CARGO_MANIFEST_DIR"));
        if std::fs::read_to_string(&path).is_err() {
            return; // 隔离环境没有该文件时跳过
        }
        let migrated = read_battles(&format!("{}/data", env!("CARGO_MANIFEST_DIR")), "10001");
        assert!(!migrated.is_empty(), "data/battles.txt 应能解析出行");
        for rec in &migrated {
            let w0 = defender_cards(rec.wid, 0);
            let w1 = defender_cards(rec.wid, 1);
            let ok = rec.def == w0 || (rec.def == w1 && w1 != w0);
            assert!(
                ok,
                "battle_id={} wid={} 守军快照既非第 1 波也非第 2 波守军",
                rec.battle_id, rec.wid
            );
        }
    }

    /// Lv6-9 野地按客户端 DB_army_count 部署 2 支守军军队（面板「x2」），
    /// Lv1-5 仍是 1 支；两波快照各对一支军队，每波每卡兵力同表、总兵力翻倍。
    #[test]
    fn multi_army_lands_field_two_waves() {
        // wid 1490918 = Lv7 铁矿地，实机面板显示「守军强度 Lv.7 x2」。
        let def = crate::land::land_def(1490918);
        assert_eq!(def.level, 7);
        assert_eq!(def.army_count, 2);
        assert_eq!(def.garrison_armies.len(), 2);
        let per = crate::land::GARRISON_HP_PER_CARD[6];
        let total_cards: i32 = def
            .garrison_armies
            .iter()
            .map(|a| a.iter().filter(|c| c.0 > 0).count() as i32)
            .sum();
        assert_eq!(total_cards, 6, "Lv7 两军各 3 卡");
        assert_eq!(def.garrison_hp, per * total_cards, "总兵力 = 每卡 × 6 卡");
        let w0 = defender_cards(1490918, 0);
        let w1 = defender_cards(1490918, 1);
        assert_eq!(w0.len() + w1.len(), 6);
        assert_eq!(w0.iter().map(|c| c.hp_before).sum::<i32>(), per * 3);
        assert_eq!(w1.iter().map(|c| c.hp_before).sum::<i32>(), per * 3);
        assert_eq!(w0[0].hero_id, def.garrison_armies[0][0].0);
        assert_eq!(w1[0].hero_id, def.garrison_armies[1][0].0);
        // 跳过池内同构队后，两支军队的整队编成必须不同（不只是首卡不同）。
        assert_ne!(
            def.garrison_armies[0], def.garrison_armies[1],
            "wid 1490918 两支守军军队编成相同"
        );
        // Lv5 仍单军队（实机战报 9000 = 3000 × 3）。
        let def5 = crate::land::land_def(1460918);
        assert_eq!(def5.level, 5);
        assert_eq!(def5.army_count, 1);
        assert_eq!(def5.garrison_armies.len(), 1);
        assert_eq!(
            def5.garrison_hp,
            crate::land::GARRISON_HP_PER_CARD[4] * 3
        );
    }

    /// report 原子串的回合数必须等于守军卡数：1~2 张守军卡时不能出现
    /// 指向空阵位 5/6 的 #3b/#3d（客户端 m_arrHeroName[5]/[6] 是 undefined）。
    /// 多军地块逐波快照同样适用（每波仍是 1~3 张守军卡）。
    #[test]
    fn report_rounds_match_defender_card_count() {
        for wid in [1500913, 1470916, 1460918, 1490918] {
            for wave in 0..crate::land::land_def(wid).garrison_armies.len() {
                let def = defender_cards(wid, wave);
                let rec = BattleRecord {
                    battle_id: 1,
                    wid,
                    time: 0,
                    atk: defender_cards(wid, wave),
                    def,
                    won: true,
                    report_body: None,
                };
                let body = report_body(&rec);
                let n = rec.def.len();
                assert_eq!(body.matches("#09,").count(), n, "wid={wid} 回合数");
                // "#3b,<攻>,<守>#6t" —— 守方阵位必须覆盖 4..=3+n。
                for slot in 4..=3 + n {
                    assert!(
                        body.contains(&format!(",{slot}#6t")),
                        "wid={wid} 缺守方阵位 {slot}"
                    );
                }
                // 空阵位不得出现：否则客户端 getHeroName 返回 undefined 名字。
                for slot in 4 + n..=6 {
                    assert!(
                        !body.contains(&format!(",{slot}#6t")),
                        "wid={wid} 出现空守方阵位 {slot}"
                    );
                }
            }
        }
    }

    fn test_hero(uid: i32, hero_id: i32, level: i32, hp: i32) -> Hero {
        Hero {
            uid,
            hero_id,
            level,
            advance: 0,
            hero_type: 3,
            skill: "200003,1;".to_string(),
            attack_add: 0,
            defence_add: 0,
            destroy_add: 0,
            intel_add: 0,
            speed_add: 0,
            point_left: 0,
            awake_state: 0,
            lock_state: 0,
            state: 0,
            hp_cur: hp,
            recruit_end: 0,
            wounded: 0,
            recruit_add: 0,
            hurt_end: 0,
            energy: 0,
        }
    }

    /// 原版化战斗：200 兵打 Lv5 的 9000 兵必须战败；
    /// 9000 兵打同级守军必须能打出回合与技能原子。
    #[test]
    fn original_battle_outcome_and_report_atoms() {
        let wid = 1460918; // Lv5，3 卡 × 3000 兵
        let mut weak = UserCtx::new();
        weak.heroes = vec![test_hero(1, 100001, 1, 100), test_hero(2, 100002, 1, 100)];
        weak.deploys = vec![(11, 1), (12, 2)];
        let rec = weak.settle_battle(1000, 1, wid, 0);
        assert!(!rec.won, "200 打 9000 守军不该赢");
        let body = rec.report_body.as_deref().unwrap_or("");
        assert!(body.contains("5r,0"), "战报缺战败动作码");
        assert!(body.matches("#09,").count() >= 1, "战报应有回合");

        let mut strong = UserCtx::new();
        strong.heroes = vec![
            test_hero(1, 100001, 30, 3000),
            test_hero(2, 100002, 30, 3000),
            test_hero(3, 100003, 30, 3000),
        ];
        strong.deploys = vec![(11, 1), (12, 2), (13, 3)];
        let rec = strong.settle_battle(1000, 1, wid, 0);
        let body = rec.report_body.as_deref().unwrap_or("");
        println!("OUTCOME won={} rounds={} atk={}/{} def={}/{} body_len={}",
            rec.won, body.matches("#09,").count(), rec.atk_hp(),
            rec.atk.iter().map(|c| c.hp_after).sum::<i32>(),
            rec.def_hp(), rec.def.iter().map(|c| c.hp_after).sum::<i32>(), body.len());
        assert!(body.matches("#09,").count() >= 1);
        assert!(body.contains("0m,") || body.contains("1n,"), "战报缺技能发动原子");
    }

}
