// ---------------------------------------------------------------------------
// 训练（演武）系统：EXERCISE_* 命令族 824-828 + Tb_user_exercise /
// Tb_user_exercise_land / Tb_battle_report_exersice 三张表推送。
//
// 协议逆向（见 _peek/decrypted/a3553ab737f6/ Exercise*.js 反汇编）：
//   * 客户端 DB_exercise：教学训练 10 关（id 11-20，exercise_type=0）、
//     自由训练 5 难度（id 1-5，exercise_type=1）；id 20 通关后 next=1 进阶
//     自由训练。id 21/22 是 2016 年限时活动关，不实现。
//   * 地图 4×4=16 格（ConfigData.EXERSICE_MAP_WIDTH/SIZE），出生地
//     born_coordinate=4。客户端 getExerciseLandList 从出生地 BFS 排序展示。
//   * Tb_user_exercise_land 行 id = userId*100 + 格子索引（客户端
//     getExerciseLandInfo / isLandFinishedByIndex 的 id%100）。
//   * Tb_user_exercise 行键 user_id，字段 cur_exercise_id / cur_coordinate /
//     exercise_count / last_refrsh_time / exercise_reward_state / exercise_reward /
//     exercise_statistic / exercise_total / win_count。
//   * 825 EXERCISE_NEXT_ARMY [landId]：客户端定位下一块敌军格后紧跟 826 拉阵容；
//     服务端记 cur_coordinate 并回 success 即可（真正的行更新走 90005）。
//   * 826 EXERCISE_GET_ARMY_INFO [armyId, mode]：
//       mode=0 → 回 [0, [占位, 敌军英雄...]]（ExerciseEnemy 弹窗显示，
//                英雄对象字段 heroId/level/advance_num/skill/heroHp，
//                列表从下标 1 开始读，[0] 跳过）；
//       mode=1 → 回 [1, [占位, 我方英雄...]]（ExerciseRecord.viewHeroInfo
//                按 heroUid 打开英雄详情）。
//     armyId = land 行 army_id = exercise_army_id（DB_exercise_army 主键）。
//   * 827 EXERCISE_FIGHT []：空参数开战。回 [won, [battleId]]，战报走
//     cmd 10/11 同一套 pb（客户端 PracticeReportData.requestReportProfile /
//     requestReportDetails(json=[battleId,3])）。训练战报行是
//     Tb_battle_report_exersice（PracticeReportData 只读 userid/read 字段）。
//   * 824 EXERCISE_NEXT [nextId]：下一轮训练。回包任意（客户端只刷新 UI），
//     状态变化靠 90005 重推 user_exercise + 16 条 land 行。
//   * 821/822/823（EXERCISE_ADD/REMOVE/SWITCH_HERO）布阵三排：客户端训练
//     界面把阵容存在 Tb_user_exercise 的 base/middle/front_heroid_u
//     （ExerciseData.getHeroByIndex 读它渲染槽位）。821 json=[heroUid,pos,0]
//     pos 1=base 2=middle 3=front；822 json=[pos]；823 json=[dstPos,srcPos]。
//     改动后必须推 90005 user_exercise 行（UIUpdateManager 监听该表 UPDATE
//     → ArmyGlobalManager.dealWithExerciseChange → 槽位重绘）。
//     演练城市/队伍（EXERCISE_CITY_ID=0 / EXERCISE_ARMY_ID=9）只是界面状态。
//
// 敌军英雄服务端权威：826 回包下发 heroId/level/advance/heroHp，客户端只渲染。
// 队伍取 land.rs 守军池（GARRISON_TEAMS / GARRISON_TEAM_IDS）确定性选取，
// 攻防/技能查 DB_team → DB_team_hero，与野外守军同一套数据链。
// 战斗复用 battle::simulate，快照写 battles.txt，battleId 从 EX_BATTLE_BASE
// (1_000_001) 起 —— 普通战报列表/详情按段隔离。
//
// 存档：data/exercise.txt（account 维度，同 builds.txt 模式）。
// 静态表：data/exercise_db.txt（_peek/gen_exercise_db.py 生成）。
// ---------------------------------------------------------------------------
use std::collections::HashMap;
use std::sync::OnceLock;

use crate::logic::{json_int_at, Hero, UserCtx};
use crate::game::land;
use crate::exec::wire::JsonCmd;

// 训练战报 battleId 段起点。普通战报 battleId 1.. 永远小于它。
pub const EX_BATTLE_BASE: i32 = 1_000_001;
// 每天可用的训练轮数（ConfigData.EXERSICE_COUNT）。教学训练不扣次数。
pub const EX_DAILY_COUNT: i32 = 1;
// 初始关卡（ConfigData.EXERSICE_INIT_ID[0]=11：教学训练第 1 关）。
pub const EX_INIT_ID: i32 = 11;
// 地图尺寸（ConfigData.EXERSICE_MAP_WIDTH=4 / MAP_SIZE=16）。
pub const EX_MAP_SIZE: i32 = 16;

// ---------------------------------------------------------------------------
// 静态表
// ---------------------------------------------------------------------------

#[allow(dead_code)] // 表/协议保留字段：解析时填充，当前链路不读；删掉会丢原始数据
#[derive(Clone, Debug)]
pub struct ExLevel {
    pub id: i32,
    pub kind: i32,      // 0=教学 1=自由（2=活动，已剔除）
    pub next_id: i32,   // 0 = 本链结束
    pub next_cd: i32,   // 下一轮 CD（秒）
    pub special: i32,   // 1 = 有特殊奖励（14/18/20）
    pub open_cond: i32, // 解锁条件（5 = 通关教学第 5 关后开放）
}

#[derive(Clone, Debug)]
pub struct ExArmy {
    pub army_id: i32,    // exercise_army_id = 关卡*100 + 格子索引
    pub level: i32,      // army_level = 关卡*100 + 档位（档位大 = 更强）
    pub front_hp: i32,
    pub middle_hp: i32,
    pub base_hp: i32,
    pub hero_type: i32,  // 三位编码三槽兵种（0 = 用守军池自己的兵种）
    pub reward: String,  // "itemId,num;" 掉落预览
}

fn load_db() -> &'static (Vec<ExLevel>, HashMap<i32, ExArmy>, HashMap<i32, String>) {
    static DB: OnceLock<(Vec<ExLevel>, HashMap<i32, ExArmy>, HashMap<i32, String>)> = OnceLock::new();
    DB.get_or_init(|| {
        let dir = land::data_dir();
        let path = format!("{dir}/exercise_db.txt");
        let txt = std::fs::read_to_string(&path).unwrap_or_default();
        let mut levels = Vec::new();
        let mut armies = HashMap::new();
        let mut drops = HashMap::new();
        for line in txt.lines() {
            let body = line.split('#').next().unwrap_or("").trim();
            if body.is_empty() {
                continue;
            }
            let mut it = body.split_whitespace();
            match it.next() {
                Some("ex") => {
                    let n: Vec<i32> = it.filter_map(|p| p.parse().ok()).collect();
                    if n.len() >= 6 {
                        levels.push(ExLevel {
                            id: n[0], kind: n[1], next_id: n[2],
                            next_cd: n[3], special: n[4], open_cond: n[5],
                        });
                    }
                }
                Some("army") => {
                    let n: Vec<i32> = it.clone().take(6).filter_map(|p| p.parse().ok()).collect();
                    let reward = it.next().unwrap_or("").to_string();
                    if n.len() >= 6 {
                        armies.insert(n[0], ExArmy {
                            army_id: n[0], level: n[1],
                            front_hp: n[2], middle_hp: n[3], base_hp: n[4],
                            hero_type: n[5], reward,
                        });
                    }
                }
                Some("drop") => {
                    let mut it2 = it.clone();
                    let id = it2.next().and_then(|p| p.parse().ok()).unwrap_or(0);
                    drops.insert(id, it2.next().unwrap_or("").to_string());
                }
                _ => {}
            }
        }
        levels.sort_by_key(|l| l.id);
        (levels, armies, drops)
    })
}

pub fn ex_level(id: i32) -> Option<&'static ExLevel> {
    load_db().0.iter().find(|l| l.id == id)
}

fn ex_army(army_id: i32) -> Option<&'static ExArmy> {
    load_db().1.get(&army_id)
}

/// 某关卡的敌军格列表（exercise_army_id，按格子索引升序）。
fn ex_armies_of(ex_id: i32) -> Vec<&'static ExArmy> {
    let lo = ex_id * 100;
    let hi = lo + 100;
    let mut v: Vec<&'static ExArmy> = load_db()
        .1
        .values()
        .filter(|a| a.army_id > lo && a.army_id < hi)
        .collect();
    v.sort_by_key(|a| a.army_id);
    v
}

/// 关卡掉落串（DB_battle_drop[(10000+id)*100+1].drops）。
pub fn ex_drops(ex_id: i32) -> String {
    load_db()
        .2
        .get(&((10_000 + ex_id) * 100 + 1))
        .cloned()
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// 运行时状态 + 存档
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct ExLand {
    pub index: i32,      // 1..16
    pub army_id: i32,    // exercise_army_id；0 = 无敌军/已清
    pub level: i32,      // army_level（敌军档位）
    pub land_type: i32,  // 0=敌军格 2=城 3=已通关
}

#[derive(Clone, Debug)]
pub struct ExerciseState {
    pub cur_id: i32,
    pub count: i32,          // 今日剩余轮数
    pub last_refresh: u32,   // 上次 GMT0:00 归零时间
    pub win_count: i32,
    pub total: i32,
    pub reward_state: i32,   // 1=通关待领奖 2=已领（客户端 ==2 弹奖励窗）
    pub cur_coordinate: i32, // 825 记录的目标格（827 默认打它）
    pub lands: Vec<ExLand>,
    // 训练三排阵容（Tb_user_exercise 的 base/middle/front_heroid_u）。
    // 客户端 ExerciseData.getHeroByIndex 读这三个字段渲染槽位，821 写入、
    // 822 清除、823 交换；改动后必须推 90005 user_exercise 行刷新。
    pub base_heroid_u: i32,
    pub middle_heroid_u: i32,
    pub front_heroid_u: i32,
}

impl Default for ExerciseState {
    fn default() -> Self {
        ExerciseState {
            cur_id: 0, // 0 = 尚未初始化，首次访问时 init_fresh
            count: EX_DAILY_COUNT,
            last_refresh: 0,
            win_count: 0,
            total: 0,
            reward_state: 0,
            cur_coordinate: 4,
            lands: Vec::new(),
            base_heroid_u: 0,
            middle_heroid_u: 0,
            front_heroid_u: 0,
        }
    }
}

impl ExerciseState {
    /// 首次访问（新账号 / 旧档无训练记录）时初始化教学第 1 关。
    pub fn init_fresh(&mut self) {
        self.cur_id = EX_INIT_ID;
        self.count = EX_DAILY_COUNT;
        self.cur_coordinate = 4;
        self.build_lands();
    }

    /// 按当前关卡重建 16 格地图。
    ///
    /// 原版语义（客户端 getExerciseLandList 的 BFS）：敌军格要进「可达列表」
    /// 必须相邻一个「已访问且 army_id != 0」的格子——即 BFS 链沿
    /// 「出生城格 → 已打通的敌军格」延伸。出生城格（born_coordinate=4）
    /// 自带第一支敌军（DB_exercise 第 1 关 1104 正好在格 4，新手第一战），
    /// 所以城格保留 army_id 不清零；空格（army_id=0）只标记不进链。
    /// 若把城格 army_id 清 0，全部敌军格永远不可达 → 客户端 BFS 死循环
    /// （外层 while 计数永远 <16）→ 游戏主线程冻结。
    pub fn build_lands(&mut self) {
        self.lands = (1..=EX_MAP_SIZE)
            .map(|i| ExLand { index: i, army_id: 0, level: 0, land_type: 0 })
            .collect();
        let armies = ex_armies_of(self.cur_id);
        for a in &armies {
            let idx = a.army_id % 100;
            if let Some(l) = self.lands.iter_mut().find(|l| l.index == idx) {
                l.army_id = a.army_id;
                l.level = a.level;
            }
        }
        // 出生地是城格（land_type=2）：客户端 isCityLand 用它画城样式。
        // army_id 保留（出生格自带敌军，是 BFS 链的起点）。
        if let Some(l) = self.lands.iter_mut().find(|l| l.index == 4) {
            l.land_type = 2;
        }
        // 教学链（kind==0，关卡 11..20）的敌军格很少（3~8 个）。客户端
        // getExerciseLandList 的 BFS 用 `while (已计数 < 16)` 收尾，空格只有
        // 邻接「army_id != 0 且未访问」的格才计数，布局稍稀疏就永远到不了
        // 16 → 主线程死循环冻结（点训练 CPU 100%）。这里把空格补齐为守军
        // （循环复用本关 exercise_army_id，保证 827 战斗能查到），使 16 格
        // 全部 army_id != 0，BFS 必终止。自由训练（kind==1，1..5）布局本身
        // 已连通，保持原样。
        let kind = ex_level(self.cur_id).map(|l| l.kind).unwrap_or(0);
        if kind == 0 {
            let pool: Vec<i32> = armies.iter().map(|a| a.army_id).collect();
            if !pool.is_empty() {
                let mut pi = 0;
                for l in self.lands.iter_mut() {
                    if l.army_id == 0 && l.land_type != 2 {
                        let id = pool[pi % pool.len()];
                        l.army_id = id;
                        l.level = ex_army(id).map(|a| a.level).unwrap_or(0);
                        pi += 1;
                    }
                }
            }
        }
    }

    fn land(&self, index: i32) -> Option<&ExLand> {
        self.lands.iter().find(|l| l.index == index)
    }

    fn land_mut(&mut self, index: i32) -> Option<&mut ExLand> {
        self.lands.iter_mut().find(|l| l.index == index)
    }

    /// 是否本轮通关：全部敌军格（army_id != 0）都已打通（land_type=3）。
    /// army_id 保留原值（客户端 BFS 链靠它延伸），完成状态由 land_type 表达。
    pub fn cleared(&self) -> bool {
        self.lands
            .iter()
            .all(|l| l.army_id == 0 || l.land_type == 3)
    }

    fn encode(&self) -> String {
        let lands = self
            .lands
            .iter()
            .map(|l| format!("{}:{}:{}:{}", l.index, l.land_type, l.army_id, l.level))
            .collect::<Vec<_>>()
            .join(";");
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.cur_id, self.count, self.last_refresh, self.win_count, self.total, lands,
            self.base_heroid_u, self.middle_heroid_u, self.front_heroid_u
        )
    }

    fn decode(s: &str) -> Option<ExerciseState> {
        let f: Vec<&str> = s.split('\t').collect();
        if f.len() < 6 {
            return None;
        }
        let mut st = ExerciseState {
            cur_id: f[0].trim().parse().ok()?,
            count: f[1].trim().parse().unwrap_or(EX_DAILY_COUNT),
            last_refresh: f[2].trim().parse().unwrap_or(0),
            win_count: f[3].trim().parse().unwrap_or(0),
            total: f[4].trim().parse().unwrap_or(0),
            reward_state: 0,
            cur_coordinate: 4,
            lands: Vec::new(),
            base_heroid_u: 0,
            middle_heroid_u: 0,
            front_heroid_u: 0,
        };
        // 旧档（6 列）无阵容字段，保持 0。
        if f.len() >= 9 {
            st.base_heroid_u = f[6].trim().parse().unwrap_or(0);
            st.middle_heroid_u = f[7].trim().parse().unwrap_or(0);
            st.front_heroid_u = f[8].trim().parse().unwrap_or(0);
        }
        for p in f[5].split(';').filter(|p| !p.trim().is_empty()) {
            let q: Vec<i32> = p.split(':').filter_map(|x| x.trim().parse().ok()).collect();
            if q.len() >= 4 {
                st.lands.push(ExLand {
                    index: q[0], land_type: q[1], army_id: q[2], level: q[3],
                });
            }
        }
        if st.lands.is_empty() {
            return None;
        }
        Some(st)
    }
}

const EXERCISE_FILE: &str = "exercise.txt";

pub fn read_state(data_dir: &str, account: &str) -> ExerciseState {
    if account.is_empty() {
        return ExerciseState::default();
    }
    let path = format!("{data_dir}/{EXERCISE_FILE}");
    let raw = crate::data::store::read_chars(&path);
    for line in raw.lines() {
        let l = line.trim_end();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        // account 之后是完整 encode 体（cur_id\tcount\t...\tlands），
        // 必须整段交给 decode；只取一个字段会让 decode 因列数不足失败。
        let mut it = l.splitn(2, '\t');
        let head = it.next().unwrap_or("");
        if head == account {
            if let Some(mut st) = ExerciseState::decode(it.next().unwrap_or("")) {
                daily_reset(&mut st);
                crate::log::log_line(&format!(
                    "[exercise] read_state loaded cur_id={} lands={}",
                    st.cur_id,
                    st.lands.len()
                ));
                return st;
            }
        }
    }
    crate::log::log_line(&format!(
        "[exercise] read_state no record account={account:?}"
    ));
    ExerciseState::default()
}

pub fn write_state(data_dir: &str, account: &str, st: &ExerciseState) {
    if account.is_empty() {
        return;
    }
    let path = format!("{data_dir}/{EXERCISE_FILE}");
    let acct = account.to_string();
    let body = st.encode();
    let _ = crate::data::store::update_chars(&path, move |cur| {
        let mut lines: Vec<String> = Vec::new();
        let mut replaced = false;
        for line in cur.lines() {
            let l = line.trim_end();
            if l.trim().is_empty() || l.starts_with('#') {
                lines.push(l.to_string());
            } else if l.split('\t').next() == Some(acct.as_str()) {
                lines.push(format!("{acct}\t{body}"));
                replaced = true;
            } else {
                lines.push(l.to_string());
            }
        }
        if !replaced {
            lines.push(format!("{acct}\t{body}"));
        }
        lines.join("\n") + "\n"
    });
}

/// 每天 GMT0:00 归零剩余轮数（客户端 TimeUtil.isInToday(last_refrsh_time)）。
fn daily_reset(st: &mut ExerciseState) {
    let now = crate::logic::unix_now() as u32;
    let today0 = now - now % 86_400;
    let last0 = st.last_refresh - st.last_refresh % 86_400;
    if st.last_refresh == 0 {
        st.last_refresh = now;
        return;
    }
    if today0 > last0 {
        st.count = EX_DAILY_COUNT;
        st.last_refresh = now;
    }
}

// ---------------------------------------------------------------------------
// 守军池映射与敌军生成
// ---------------------------------------------------------------------------

/// 关卡敌军强度对应的守军池等级（1..9）。
/// 自由训练关 1-5 → Lv1-5；教学关 11-20 → Lv2 起步按 3 关一档推进到 Lv5。
/// HP 量级参考 DB_exercise_army（关 1 ~900-1800、关 2 ~2600、教学后期 ~7000+）。
fn pool_tier(ex_id: i32) -> usize {
    if ex_id >= 11 {
        let step = (ex_id - 11) / 3; // 11-13→0 14-16→1 17-19→2 20→3
        (2 + step).min(5) as usize
    } else {
        ex_id.clamp(1, 5) as usize
    }
}

/// army_level 的档位（关*100+档位 → 档位）。
fn tier_slot(army_level: i32) -> i32 {
    army_level % 100
}

/// 敌军队伍：守军池里确定性选一支（同一格每次一致，与野外守军同规则）。
/// 返回 (teamid, [(hero_id, level, star, hero_type); 3])。
fn enemy_team(ex_id: i32, army_level: i32) -> (i32, [(i32, i32, i32, i32); 3]) {
    let tier = pool_tier(ex_id);
    let pools = land::GARRISON_TEAMS[tier - 1];
    let ids = land::GARRISON_TEAM_IDS[tier - 1];
    let pick = (tier_slot(army_level).max(1) as usize) % pools.len();
    (ids[pick], pools[pick])
}

/// 敌军 Fighter 数值（供战斗模拟）：DB_team → DB_team_hero。
fn enemy_fighters(
    ex_id: i32,
    army: &ExArmy,
) -> (Vec<crate::game::battle::Fighter>, Vec<crate::logic::BattleCard>) {
    let gd = crate::load::tables::GameData::get();
    let (team_id, cards) = enemy_team(ex_id, army.level);
    let indexes: Vec<i32> = gd
        .team(team_id)
        .map(|t| t.indexes.iter().copied().filter(|ix| *ix > 0).collect())
        .unwrap_or_default();
    // 槽位 hp：DB_exercise_army 的 front/middle/base。守军卡序 [前,中,后]。
    let hps = [army.front_hp, army.middle_hp, army.base_hp];
    // hero_type 三位编码（如 123 = 三槽兵种 1/2/3），0 = 用守军卡自己的。
    let ht = |slot: usize, default: i32| -> i32 {
        if army.hero_type > 0 {
            match slot {
                0 => army.hero_type / 100,          // 前
                1 => (army.hero_type / 10) % 10,    // 中
                _ => army.hero_type % 10,           // 后
            }
        } else {
            default
        }
    };
    let mut fighters = Vec::new();
    let mut cards_out = Vec::new();
    for (j, c) in cards.iter().enumerate() {
        if c.0 <= 0 {
            continue;
        }
        let th = indexes.get(j).and_then(|ix| gd.team_hero(*ix));
        let (attack, defense, intellect, speed) = th
            .map(|t| (t.attack / 100, t.defense / 100, t.intelligence / 100, t.speed / 100))
            .unwrap_or((40, 40, 40, 40));
        let skills = th
            .map(|t| t.skills.iter().copied().filter(|(id, _)| *id > 0).collect())
            .unwrap_or_default();
        fighters.push(crate::game::battle::Fighter {
            slot: cards_out.len() as i32 + 4,
            hero_id: c.0,
            level: c.1,
            hero_type: ht(j, c.3),
            hp: hps[j],
            wounded_total: 0,
            attack,
            defense,
            intellect,
            speed,
            skills,
        });
        cards_out.push(crate::logic::BattleCard {
            hero_id: c.0,
            level: c.1,
            advance: c.2,
            awake: 0,
            hero_type: ht(j, c.3),
            hp_before: hps[j],
            hp_after: 0,
            wounded: 0,
            wounded_total: 0,
        });
    }
    (fighters, cards_out)
}

// ---------------------------------------------------------------------------
// 表行推送
// ---------------------------------------------------------------------------

pub fn user_exercise_row(user: &UserCtx, st: &ExerciseState) -> String {
    let uid = user.user_id;
    format!(
        "[2,\"Tb_user_exercise\",{{\"user_id\":{uid},\"cur_exercise_id\":{cur},\"cur_coordinate\":{coord},\
         \"exercise_count\":{cnt},\"last_refrsh_time\":{lr},\"exercise_reward_state\":{rs},\
         \"exercise_reward\":\"{rw}\",\"exercise_statistic\":\"\",\"exercise_total\":{tot},\"win_count\":{win},\
         \"base_heroid_u\":{base},\"middle_heroid_u\":{mid},\"front_heroid_u\":{front}}}]",
        cur = st.cur_id,
        coord = st.cur_coordinate,
        cnt = st.count,
        lr = st.last_refresh,
        rs = st.reward_state,
        rw = escape(&ex_drops(st.cur_id)),
        tot = st.total,
        win = st.win_count,
        base = st.base_heroid_u,
        mid = st.middle_heroid_u,
        front = st.front_heroid_u,
    )
}

fn land_row(user: &UserCtx, l: &ExLand) -> String {
    let uid = user.user_id as i32;
    let id = uid * 100 + l.index;
    let reward = ex_army(l.army_id).map(|a| escape(&a.reward)).unwrap_or_default();
    format!(
        "[2,\"Tb_user_exercise_land\",{{\"id\":{id},\"land_type\":{lt},\"army_id\":{aid},\
         \"hero_type\":{ht},\"durability\":0,\"reward\":\"{rw}\"}}]",
        lt = l.land_type,
        aid = l.army_id,
        ht = l.level,
        rw = reward,
    )
}

/// 登录 / 心跳推送：user_exercise + 16 条 land 行（一个 90005 包）。
pub fn rows_json(user: &UserCtx, st: &ExerciseState) -> String {
    let mut rows = vec![user_exercise_row(user, st)];
    for l in &st.lands {
        rows.push(land_row(user, l));
    }
    format!("[{}]", rows.join(","))
}

fn escape(s: &str) -> String {
    crate::logic::escape_json(s)
}

/// 训练战报表行（Tb_battle_report_exersice，battleId >= EX_BATTLE_BASE）。
/// PracticeReportData.receiveReportProfile 只读 userid / read；其余字段照
/// Tb_battle_report_attack 行补齐（客户端同一套渲染管线兜底）。
pub fn report_rows_json(user: &UserCtx) -> String {
    let name = escape(&user.name);
    let uid = user.user_id;
    let mut rows = Vec::new();
    // 与 logic::battle_report_rows_json 同理：只推最近若干条。AI 托管会把
    // 训练战报刷到上百条，整包 199KB，客户端解析不了就掉线重连。
    let recs: Vec<&crate::logic::BattleRecord> = user
        .battles
        .iter()
        .filter(|b| b.battle_id >= EX_BATTLE_BASE)
        .collect();
    let skip = recs.len().saturating_sub(crate::logic::REPORT_PUSH_MAX);
    for rec in recs.into_iter().skip(skip) {
        let battle_id = rec.battle_id;
        let read = 1; // 练习战报不参与未读红点循环
        let result = if rec.won { 2 } else { 0 };
        let dh = rec.def.first().map(|c| c.hero_id).unwrap_or(100003);
        let dl = rec.def.first().map(|c| c.level).unwrap_or(1);
        let dn = escape(&land::garrison_display_name());
        let wn = "训练演习";
        let dp = rec.def_hp();
        let ap = rec.atk_hp();
        let hero_id = rec.atk.first().map(|c| c.hero_id).unwrap_or(100003);
        let enc = |cards: &[crate::logic::BattleCard]| -> (String, String) {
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
        let (aadv, atyp) = enc(&rec.atk);
        let time = rec.time;
        let ex_id = rec.wid / 100;
        // 客户端 ReportData.reportPracticeInit 只收 armyid==1（ReportType.EXERCISE）
        // 或 armyid==2（REWARD_EXERCISE）的行；训练战报固定走 EXERCISE。
        let army_id = 1;
        rows.push(format!(
            "[2,\"Tb_battle_report_exersice\",{{\"battleId\":{battle_id},\"battle_id\":{battle_id},\"attack\":1,\"isRepair\":0,\"result\":{result},\"read\":{read},\"ambush\":0,\"attackAdvance\":\"{aadv}\",\"attack_advance\":\"{aadv}\",\"attackArmyGroup\":\"\",\"attack_army_group\":\"\",\"attackBaseHeroId\":{hero_id},\"attack_base_hero_id\":{hero_id},\"attackBaseLevel\":1,\"attack_base_level\":1,\"attackHeroType\":\"{atyp}\",\"attack_hero_type\":\"{atyp}\",\"attackHp\":{ap},\"attack_hp\":{ap},\"attackName\":\"{name}\",\"attack_name\":\"{name}\",\"attackGuildName\":\"\",\"attack_guild_name\":\"\",\"attackGuildId\":0,\"attack_guild_id\":0,\"attackerBandit\":0,\"attacker_bandit\":0,\"attackUserId\":{uid},\"attack_user_id\":{uid},\"userid\":{uid},\"defendAdvance\":\"{dadv}\",\"defend_advance\":\"{dadv}\",\"defendArmyGroup\":\"\",\"defend_army_group\":\"\",\"defendBaseHeroId\":{dh},\"defend_base_hero_id\":{dh},\"defendBaseLevel\":{dl},\"defend_base_level\":{dl},\"defendHeroType\":\"{dtyp}\",\"defend_hero_type\":\"{dtyp}\",\"defendHp\":{dp},\"defend_hp\":{dp},\"defendName\":\"{dn}\",\"defend_name\":\"{dn}\",\"defendGuildName\":\"\",\"defend_guild_name\":\"\",\"defendGuildId\":0,\"defend_guild_id\":0,\"defenderBandit\":1,\"defender_bandit\":1,\"defendUserId\":0,\"defend_user_id\":0,\"npc\":1,\"pressAttack\":0,\"press_attack\":0,\"time\":{time},\"wid\":{ex_id},\"widName\":\"{wn}\",\"wid_name\":\"{wn}\",\"bandit\":0,\"armyid\":{army_id},\"army_id\":{army_id},\"join_id\":0,\"joinId\":0,\"relax\":0}}]"
        ));
    }
    format!("[{}]", rows.join(","))
}

// ---------------------------------------------------------------------------
// 命令处理（dispatch 调用；返回 (reply, 需要推送的 90005 行)）
// ---------------------------------------------------------------------------

/// 敌军英雄 JSON 对象（ExerciseEnemy 卡面字段）。
fn enemy_hero_json(c: &crate::logic::BattleCard) -> String {
    format!(
        "{{\"heroUid\":0,\"heroId\":{hero_id},\"level\":{level},\"advance_num\":{adv},\"skill\":\"0,0,0,0\",\"heroHp\":{hp}}}",
        hero_id = c.hero_id,
        level = c.level,
        adv = c.advance,
        hp = c.hp_before,
    )
}

/// 训练三排阵容 uid（base/middle/front，0 = 空位，已过滤）。
/// 与客户端 Tb_user_exercise 的 base/middle/front_heroid_u 同源；827 战斗
/// 与 826 mode=1 回放都用它，保证「上阵界面看到的 = 实际出战的」。
pub fn exercise_uids(user: &UserCtx) -> Vec<i32> {
    let st = &user.exercise;
    [st.base_heroid_u, st.middle_heroid_u, st.front_heroid_u]
        .into_iter()
        .filter(|u| *u > 0)
        .collect()
}

/// 按 uid 列表构建攻方战斗卡（与 logic::attacker_cards 同口径）。
fn cards_by_uids(user: &UserCtx, uids: &[i32]) -> Vec<crate::logic::BattleCard> {
    let bing = user.build_level(30);
    let mut cards = Vec::new();
    for uid in uids {
        if let Some(h) = user.heroes.iter().find(|h| h.uid == *uid) {
            let max = crate::logic::hero_max_hp(h, bing);
            let hp = crate::logic::hero_eff_hp(h, max);
            cards.push(crate::logic::BattleCard {
                hero_id: h.hero_id,
                level: h.level,
                advance: h.advance,
                awake: h.awake_state,
                hero_type: h.hero_type,
                hp_before: hp,
                hp_after: 0,
                wounded: 0,
                wounded_total: 0,
            });
        }
    }
    while cards.len() < 3 {
        cards.push(crate::logic::BattleCard {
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
    }
    cards
}

/// 826 回包：[flag, [占位, 英雄...]]。
/// mode=0 敌军阵容（flag=0 → ExerciseEnemy 弹窗）；mode=1 我方英雄（flag=1 → 回放详情）。
fn get_army_reply(user: &UserCtx, st: &ExerciseState, army_id: i32, mode: i32) -> String {
    if mode != 0 {
        // 战报回放：给出我方训练阵容的真实 heroUid（HeroDetailInfo 按它查卡）。
        let mut items = vec!["0".to_string()];
        for uid in exercise_uids(user) {
            if let Some(h) = user.heroes.iter().find(|h| h.uid == uid) {
                items.push(format!(
                    "{{\"heroUid\":{uid},\"heroId\":{hid},\"level\":{lv},\"advance_num\":{adv},\"skill\":\"\",\"heroHp\":{hp}}}",
                    hid = h.hero_id, lv = h.level, adv = h.advance, hp = h.hp_cur.max(hero_base_floor(h)),
                ));
            }
        }
        return format!("[1,[{}]]", items.join(","));
    }
    // 敌军阵容：armyId → 该格敌军队伍（826 请求紧跟 825，armyId 就是 land.army_id）。
    let ex_id = st.cur_id;
    let items = match ex_army(army_id) {
        Some(a) => {
            let (_, cards) = enemy_fighters(ex_id, a);
            let mut v = vec!["0".to_string()];
            for c in &cards {
                v.push(enemy_hero_json(c));
            }
            v.join(",")
        }
        None => "0".to_string(),
    };
    format!("[0,[{items}]]")
}

fn hero_base_floor(h: &Hero) -> i32 {
    crate::logic::hero_base_hp(h)
}

/// 训练战斗结算。返回 (won, battle_id)。
/// 攻方 = 训练三排阵容（base/middle/front_heroid_u），守方 = 目标格敌军。
/// 快照 battleId 从 EX_BATTLE_BASE 起，普通战报列表按段过滤。
pub fn settle_exercise_battle(
    user: &mut UserCtx,
    cfg_dir: &str,
    ex_id: i32,
    army: &ExArmy,
) -> (bool, i32) {
    let gd = crate::load::tables::GameData::get();
    // 攻方 = 训练三排阵容（base/middle/front_heroid_u），与布阵界面同源。
    let uids = exercise_uids(user);
    let mut atk = cards_by_uids(user, &uids);
    let mut fighters: Vec<crate::game::battle::Fighter> = Vec::with_capacity(6);
    for (i, c) in atk.iter().enumerate() {
        let h = uids
            .get(i)
            .and_then(|uid| user.heroes.iter().find(|hero| hero.uid == *uid));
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
        let skills = h.map(|h| crate::logic::parse_hero_skills(&h.skill)).unwrap_or_default();
        fighters.push(crate::game::battle::Fighter {
            slot: i as i32 + 1,
            hero_id: c.hero_id,
            level: c.level,
            hero_type: c.hero_type,
            hp: c.hp_before,
            wounded_total: 0,
            attack,
            defense,
            intellect: intel,
            speed,
            skills,
        });
    }
    let (mut def_fighters, mut def_cards) = enemy_fighters(ex_id, army);
    fighters.append(&mut def_fighters);
    let n_atk = fighters.len() - def_cards.len();
    let now = crate::logic::unix_now();
    let seed = (now as u64) ^ ((army.army_id as u64) << 17) ^ ((ex_id as u64) << 3);
    let out = crate::game::combat::simulate(&fighters[..n_atk], &fighters[n_atk..], seed);
    for (i, c) in atk.iter_mut().enumerate() {
        c.hp_after = out.hp_after[i];
        c.wounded = out.wounded[i];
        c.wounded_total = out.wounded_total[i];
    }
    for (j, c) in def_cards.iter_mut().enumerate() {
        let k = n_atk + j;
        c.hp_after = out.hp_after[k];
        c.wounded = out.wounded[k];
        c.wounded_total = out.wounded_total[k];
    }
    // 训练战斗不写回武将兵力/重伤（演练空间，与外界不相关——语言包原文）。
    let next_id = user
        .battles
        .iter()
        .map(|b| b.battle_id)
        .filter(|id| *id >= EX_BATTLE_BASE)
        .max()
        .unwrap_or(EX_BATTLE_BASE - 1)
        + 1;
    let rec = crate::logic::BattleRecord {
        battle_id: next_id,
        wid: army.army_id, // 训练战报 wid = exercise_army_id（关卡*100+格）
        time: now as u32,
        atk,
        def: def_cards,
        won: out.won,
        report_body: Some(out.body),
    };
    crate::logic::append_battle(cfg_dir, &user.account, &rec);
    user.battles.push(rec);
    (out.won, next_id)
}

/// EXERCISE 命令族入口（dispatch 的 824-828 分支统一走这里）。
/// 返回 Some((reply, push_json))：push_json 非 None 时由 dispatch 补发一个
/// cmd 90005 表行包。
pub fn exercise_cmd(
    user: &mut UserCtx,
    cfg: &crate::load::config::Config,
    cmd_id: u32,
    text: &str,
) -> Option<(String, Option<String>)> {
    // 会话状态初始化（首访 / 旧档无训练记录）。
    if user.exercise.cur_id == 0 {
        user.exercise.init_fresh();
    }
    match cmd_id {
        // EXERCISE_NEXT_ARMY json=[landIndex]：客户端选中目标格。
        // 服务端记 cur_coordinate（827 默认目标）并推行；真正的敌军阵容
        // 由紧跟的 826 拉取。
        825 => {
            let land_idx = json_int_at(text, 0).unwrap_or(0) as i32;
            // 客户端传的是 land 行 id（userId*100+idx）或裸索引，都兼容。
            let idx = if land_idx > 100 { land_idx % 100 } else { land_idx };
            if user.exercise.land(idx).is_some() {
                user.exercise.cur_coordinate = idx;
            }
            crate::logic::save_exercise(user, &cfg.data_dir);
            let rows = rows_json(user, &user.exercise);
            Some(("{\"result\":1}".to_string(), Some(rows)))
        }
        // EXERCISE_GET_ARMY_INFO json=[armyId, mode]
        826 => {
            let army_id = json_int_at(text, 0).unwrap_or(0) as i32;
            let mode = json_int_at(text, 1).unwrap_or(0) as i32;
            let reply = get_army_reply(user, &user.exercise, army_id, mode);
            Some((reply, None))
        }
        // EXERCISE_FIGHT json=[]：打 cur_coordinate 指向的敌军格。
        827 => {
            let target = user
                .exercise
                .land(user.exercise.cur_coordinate)
                .filter(|l| l.army_id > 0)
                .map(|l| (l.index, l.army_id))
                .or_else(|| {
                    // 没有目标：取首个有敌军的格（与客户端 BFS 顺序近似）。
                    user.exercise
                        .lands
                        .iter()
                        .find(|l| l.army_id > 0)
                        .map(|l| (l.index, l.army_id))
                });
            let Some((idx, army_id)) = target else {
                return Some(("[0,[]]".to_string(), None));
            };
            let Some(a) = ex_army(army_id) else {
                return Some(("[0,[]]".to_string(), None));
            };
            let (won, battle_id) =
                settle_exercise_battle(user, &cfg.data_dir, user.exercise.cur_id, a);
            user.exercise.total += 1;
            if won {
                user.exercise.win_count += 1;
                if let Some(l) = user.exercise.land_mut(idx) {
                    // 保留 army_id：客户端 BFS 靠它判断可达，清零会让计数
                    // 到不了 16 而死循环。完成状态由 land_type=3 表达
                    // （客户端 isLandFinished 判 3/4）。
                    l.land_type = 3; // finished（isLandFinished 判 3/4）
                }
                if user.exercise.cleared() {
                    user.exercise.reward_state = 1;
                }
            }
            crate::logic::save_exercise(user, &cfg.data_dir);
            // 原版回包格式 [won, [battleId]]（dealWithFightFinish 读 arg[0][1]
            // 的 length 与末元素赋 m_lastReportId——battleId 必须是数组）。
            let reply = format!(
                "[{},[{battle_id}]]",
                if won { 1 } else { 0 }
            );
            let rows = rows_json(user, &user.exercise);
            Some((reply, Some(rows)))
        }
        // EXERCISE_NEXT json=[nextId]：下一轮。重置地图，扣剩余轮数
        // （教学训练不扣：EXERSICE_COUNT 只约束自由训练，这里统一扣 1 次
        // 但教学链 count 不足时仍放行——保持「教学永远可打」）。
        824 => {
            let req = json_int_at(text, 0).unwrap_or(0) as i32;
            let cur = user.exercise.cur_id;
            let next = if req > 0 {
                req
            } else {
                ex_level(cur).map(|l| l.next_id).unwrap_or(0)
            };
            if next <= 0 || ex_level(next).is_none() {
                return Some(("{\"result\":0}".to_string(), None));
            }
            let teaching = ex_level(cur).map(|l| l.kind == 0).unwrap_or(false);
            if !teaching {
                if user.exercise.count <= 0 {
                    return Some(("[0]".to_string(), None));
                }
                user.exercise.count -= 1;
            }
            user.exercise.cur_id = next;
            user.exercise.cur_coordinate = 4;
            user.exercise.reward_state = 0;
            user.exercise.build_lands();
            crate::logic::save_exercise(user, &cfg.data_dir);
            let rows = rows_json(user, &user.exercise);
            Some(("{\"result\":1}".to_string(), Some(rows)))
        }
        // 821/822/823 训练布阵：写 Tb_user_exercise 的 base/middle/front_
        // heroid_u 并推 90005 user_exercise 行（客户端监听该表 UPDATE 刷新
        // 槽位）。821 json=[heroUid,pos,0]（pos 1=base 2=middle 3=front）；
        // 822 json=[pos]（也兼容 heroUid）；823 json=[dstPos,srcPos]。
        821 => {
            let hero_uid = json_int_at(text, 0).unwrap_or(0) as i32;
            let pos = json_int_at(text, 1).unwrap_or(0) as i32;
            let owned = user.heroes.iter().any(|h| h.uid == hero_uid);
            if !(1..=3).contains(&pos) || hero_uid <= 0 || !owned {
                return Some(("{\"result\":0}".to_string(), None));
            }
            let st = &mut user.exercise;
            // 同一英雄只允许占一个阵位：先清掉其它排。
            if st.base_heroid_u == hero_uid { st.base_heroid_u = 0; }
            if st.middle_heroid_u == hero_uid { st.middle_heroid_u = 0; }
            if st.front_heroid_u == hero_uid { st.front_heroid_u = 0; }
            match pos {
                1 => st.base_heroid_u = hero_uid,
                2 => st.middle_heroid_u = hero_uid,
                _ => st.front_heroid_u = hero_uid,
            }
            crate::logic::save_exercise(user, &cfg.data_dir);
            let rows = rows_json(user, &user.exercise);
            crate::log::log_line(&format!(
                "[exercise] 821 add hero uid={hero_uid} pos={pos} -> base={} mid={} front={} push=true",
                user.exercise.base_heroid_u, user.exercise.middle_heroid_u, user.exercise.front_heroid_u
            ));
            Some(("{\"result\":1}".to_string(), Some(rows)))
        }
        822 => {
            let a = json_int_at(text, 0).unwrap_or(0) as i32;
            let st = &mut user.exercise;
            if (1..=3).contains(&a) {
                match a {
                    1 => st.base_heroid_u = 0,
                    2 => st.middle_heroid_u = 0,
                    _ => st.front_heroid_u = 0,
                }
            } else if a > 0 {
                // 兼容 [heroUid]：撤下该英雄所有阵位。
                if st.base_heroid_u == a { st.base_heroid_u = 0; }
                if st.middle_heroid_u == a { st.middle_heroid_u = 0; }
                if st.front_heroid_u == a { st.front_heroid_u = 0; }
            }
            crate::logic::save_exercise(user, &cfg.data_dir);
            let rows = rows_json(user, &user.exercise);
            crate::log::log_line(&format!(
                "[exercise] 822 remove arg={a} -> base={} mid={} front={} push=true",
                user.exercise.base_heroid_u, user.exercise.middle_heroid_u, user.exercise.front_heroid_u
            ));
            Some(("{\"result\":1}".to_string(), Some(rows)))
        }
        823 => {
            let dst = json_int_at(text, 0).unwrap_or(0) as i32;
            let src = json_int_at(text, 1).unwrap_or(0) as i32;
            if (1..=3).contains(&dst) && (1..=3).contains(&src) && dst != src {
                let st = &mut user.exercise;
                let slot = |s: &ExerciseState, p: i32| match p {
                    1 => s.base_heroid_u,
                    2 => s.middle_heroid_u,
                    _ => s.front_heroid_u,
                };
                let put = |s: &mut ExerciseState, p: i32, v: i32| match p {
                    1 => s.base_heroid_u = v,
                    2 => s.middle_heroid_u = v,
                    _ => s.front_heroid_u = v,
                };
                let (dv, sv) = (slot(st, dst), slot(st, src));
                put(st, dst, sv);
                put(st, src, dv);
                crate::logic::save_exercise(user, &cfg.data_dir);
                let rows = rows_json(user, &user.exercise);
                crate::log::log_line(&format!(
                    "[exercise] 823 switch {src}->{dst} base={} mid={} front={} push=true",
                    user.exercise.base_heroid_u, user.exercise.middle_heroid_u, user.exercise.front_heroid_u
                ));
                return Some(("{\"result\":1}".to_string(), Some(rows)));
            }
            Some(("{\"result\":0}".to_string(), None))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// 便捷入口：dispatch / 心跳直接引用。
// ---------------------------------------------------------------------------

/// 训练表行推送（user_exercise + 16 land 行）。
#[allow(dead_code)] // 训练表推送：现随登录包整表下发
pub fn exercise_push(user: &UserCtx) -> JsonCmd {
    let st = &user.exercise;
    JsonCmd {
        cmd_id: 90005,
        json: rows_json(user, st).into_bytes(),
        pb: Vec::new(),
    }
}

/// 训练战报行（心跳 / 登录补推；无训练战报时不推）。
pub fn exercise_report_push(user: &UserCtx) -> Option<JsonCmd> {
    if !user.battles.iter().any(|b| b.battle_id >= EX_BATTLE_BASE) {
        return None;
    }
    Some(JsonCmd {
        cmd_id: 90005,
        json: report_rows_json(user).into_bytes(),
        pb: Vec::new(),
    })
}
