// 任务系统：DB_task 静态表 + Tb_task 行下发 + cmd 400（TASK_AWARD）领奖。
//
// 数据链（全部来自客户端反汇编，2026-11-22）：
//   * 静态表 DB_task.js（dbtask.dis）→ data/task.txt（tools/gen_task_data.py 生成，
//     167 条，task_type 1..7）。
//   * TaskData.setTaskData（taskdata.dis）遍历 DbDataChange 的 Tb_task 表行：
//     只消费 `got_award==0` 的行，行字段读 task_id / is_completed；m_tasks 为空
//     = 技能面板/任务面板空白（11-09 logcat_task.txt 报 JS 错误的根因：服务端
//     从未下发过 Tb_task 行）。
//   * is_completed 完全由服务端判定下发：TaskItem（taskitem.dis）未完成分支
//     只用 DB_task.conditions 的 TASK_BUILDING 条件画「Lv.n 升级中」状态文字，
//     没有任何本地达标判定；完成态由行上的 is_completed 驱动（高亮底板 +
//     complete 按钮 → TaskData.askCompleteTask）。
//   * 领奖 cmd 400 = NetworkdCmd.TASK_AWARD，请求 json=[task_id]；回包后
//     onAskCompleteTask 直接用本地 DB_task[task_id].rewards 弹 CommonPopupManager
//     奖励窗——服务端只负责真实发放资源 + 置 got_award=1（行变 1 后客户端
//     setTaskData 过滤掉它，任务从列表消失）。
//   * 行下发挂 facility_rows（心跳 90003 / 登录后 263 都会推），is_completed
//     变化随下一次心跳自然刷新，无需专门推送。
//
// 条件格式：DB_task.conditions = "N;type,a,b,c;..."（N=条件条数，全部 AND）。
// type = CommonData.taskBehaviorType（commondata.dis 02C3A..02D4F 枚举）。
// v1 支持的判定（参数位由 TaskItem / 常识解码）：
//   14 TASK_BUILDING       "14,<city>,<build_id>,<level>"  build_level >= level（0=建成即可）
//   15 TASK_OCCUPY_TILE    "15,<count>,<lv>,.."            持有对应等级领地数 >= count
//   17 TASK_RESOURCE_REACH "17,<amount>,<res>,0"           res[res-1] >= amount（1木2石3铁4粮）
//   38 TASK_EXPED_TILE     "38,<count>,.."                 普通出征战报数 >= count
//   46 TASK_SOLDIER_REACH  "46,<count>,.."                 上阵卡兵力合计 >= count
//   53 TASK_SHILI          "53,<power>,.."                 forces_power >= power
//   10 TASK_JOIN_UNION     加入公会
//   22 TASK_HERO_LEVEL_REACH 任意英雄等级 >= 目标
//   24 TASK_SKILL_REACH    mode1 已学技能数 / mode2 已研究技能数 >= 目标
//   26 TASK_SET_FORM_POS   上阵阵位数（= 当前上阵卡数）>= 目标
//   48 TASK_LEARN_SKILL    学过技能
//   49 TASK_RESEARCH_SKILL 研究过技能
//   50 TASK_HERO_AWAKE     觉醒过武将
//   51 TASK_HERO_ADVANCE   进阶过武将
//   74 TASK_BUILDING_ALL   全部设施建成
//   16 TASK_UNION_OCCUPY_CITY 公会占领 <count> 座 <level> 级以上城池（world::owned_by_guild）
//   60 TASK_OCCUPY_NPC_CITY    公会占 NPC 城/首府（region、level 可筛选，双 0 = 只认首府）
//   63 TASK_OCCUPY_LEVEL       公会占关卡（is_pass）
//   57 TASK_TUTORIAL_EXERCISE  演武进度 cur_id >= 目标
// 其余类型（12 建新城 / 27 武将合成 / 43 收税 / 47 兑换技能 / 52 屯田 / 54 要塞 /
// 56 掠夺 / 69 点帮助 / 70 扫荡 / 71 训练 / 72 世界发言 / 73 民兵 / 75 绑定账号等）
// v1 未实现：或缺少存档计数，或属客户端埋点行为，一律按未完成下发，显示「前往」。

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::logic::UserCtx;

/// 公会占城快照（level, region, is_capital, is_pass）。167 条任务每次心跳都要
/// 判定，直接调 world::owned_by_guild 会重复读 npc_city_state.txt，这里按
/// (data_dir,gid) 做 5 秒短缓存。
struct CitySnap {
    dir: String,
    gid: i32,
    at: Instant,
    stamp: u128,
    rows: Vec<(i32, i32, bool, bool, i32)>,
}

static CITY_CACHE: Mutex<Option<CitySnap>> = Mutex::new(None);

/// npc_city_state.txt 的修改签名（纳秒时间 + 文件长度）。用「签名 + 5 秒 TTL」双重校验，
/// 保证刚打完城（chief 变化）时任务进度能立刻反映，又不至于每条任务都读盘。
fn state_stamp(dir: &str) -> u128 {
    std::fs::metadata(format!("{dir}/npc_city_state.txt"))
        .map(|m| {
            let nanos = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            // 同一纳秒内重写且长度相同的概率极低，但仍把长度纳入签名；
            // 不能只用毫秒：测试/连续攻城可能在 5 秒 TTL 内覆盖 chief。
            nanos ^ ((m.len() as u128) << 64)
        })
        .unwrap_or(0)
}

fn guild_cities(dir: &str, gid: i32) -> Vec<(i32, i32, bool, bool, i32)> {
    if gid <= 0 {
        return Vec::new();
    }
    let stamp = state_stamp(dir);
    if let Ok(g) = CITY_CACHE.lock() {
        if let Some(s) = g.as_ref() {
            if s.gid == gid
                && s.dir == dir
                && s.stamp == stamp
                && s.at.elapsed() < Duration::from_secs(5)
            {
                return s.rows.clone();
            }
        }
    }
    let rows: Vec<(i32, i32, bool, bool, i32)> = crate::game::world::owned_by_guild(dir, gid)
        .into_iter()
        .map(|(c, s)| (c.level, c.region, c.is_capital, c.is_pass, s.chief as i32))
        .collect();
    if let Ok(mut g) = CITY_CACHE.lock() {
        *g = Some(CitySnap {
            dir: dir.to_string(),
            gid,
            at: Instant::now(),
            stamp,
            rows: rows.clone(),
        });
    }
    rows
}

pub struct TaskDef {
    pub task_id: i32,
    pub task_type: i32,
    #[allow(dead_code)]
    pub priority: i32,
    #[allow(dead_code)]
    pub follow_tasks: String,
    pub conditions: String,
    pub rewards: String,
}

fn parse_defs(text: &str) -> HashMap<i32, TaskDef> {
    let mut m = HashMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 7 && f[0] == "task" {
            let def = TaskDef {
                task_id: f[1].parse().unwrap_or(0),
                task_type: f[2].parse().unwrap_or(0),
                priority: f[3].parse().unwrap_or(0),
                follow_tasks: f[4].to_string(),
                conditions: f[6].to_string(),
                rewards: f.get(7).copied().unwrap_or("").to_string(),
            };
            if def.task_id > 0 {
                m.insert(def.task_id, def);
            }
        }
    }
    m
}

/// data/task.txt 全量定义（id → 定义）。文件缺失/损坏时返回空表，
/// 任务面板随之为空但不至于崩（与旧行为等价）。
pub fn defs() -> &'static HashMap<i32, TaskDef> {
    static DATA: std::sync::OnceLock<HashMap<i32, TaskDef>> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        match std::fs::read_to_string("data/task.txt") {
            Ok(t) => parse_defs(&t),
            Err(_) => {
                crate::log::log_line("[task] data/task.txt missing -> task list disabled");
                HashMap::new()
            }
        }
    })
}

/// 单条件进度：(当前值, 目标值)。None = v1 不支持的条件类型（进度恒 0，
/// 判定未完成）。conditions 段格式 "type,a,b,c"。
/// 参数位布局由 TaskItem.refresh（taskitem.dis）+ CommonData.taskBehaviorType
///（commondata.dis）+ QuestTar 文案三方解码：
///   14 TASK_BUILDING       "14,<city>,<build_id>,<level>"   进度=当前等级，目标=level（0=建成即 1）
///   15 TASK_OCCUPY_TILE    "15,<count>,<land_lv>,0"        进度=当前持有 Lv.<land_lv> 地数量（QuestTar_10101「占领Lv.1土地」×3）
///   17 TASK_RESOURCE_REACH "17,<amount>,<res>,0"           进度=res[res-1]（1木2石3铁4粮）
///   38 TASK_EXPED_TILE     "38,<count>,.."                 进度=普通出征战报数
///   46 TASK_SOLDIER_REACH  "46,<count>,.."                 进度=上阵卡兵力合计
///   53 TASK_SHILI          "53,<power>,.."                 进度=forces_power
fn condition_progress(u: &UserCtx, part: &str) -> Option<(i64, i64)> {
    let f: Vec<i64> = part
        .split(',')
        .filter_map(|x| x.trim().parse::<i64>().ok())
        .collect();
    if f.is_empty() {
        return None;
    }
    let g = |i: usize| -> i64 { f.get(i).copied().unwrap_or(0) };
    match g(0) {
        14 => {
            let bid = g(2) as i32;
            if bid <= 0 {
                return None;
            }
            // 目标等级 0 视为「建成即可」（=1），进度用当前等级封顶到目标。
            let want = g(3).max(1);
            let cur = u.build_level(bid) as i64;
            Some((cur.min(want), want))
        }
        15 => {
            let want = g(1);
            let lv = g(2) as i32;
            if want <= 0 || lv <= 0 {
                return None;
            }
            // 只统计当前持有的对应等级领地（land_def 按地块等级码表）。
            let n = u
                .lands
                .iter()
                .filter(|(w, _, _)| crate::game::land::land_def(*w).level == lv)
                .count() as i64;
            Some((n.min(want), want))
        }
        17 => {
            let t = g(2) as usize;
            if !(1..=4).contains(&t) {
                return None;
            }
            let want = g(1);
            let cur = u.res[t - 1].max(0) as i64;
            Some((cur.min(want), want))
        }
        38 => {
            let want = g(1);
            let n = u
                .battles
                .iter()
                .filter(|b| b.battle_id < crate::game::exercise::EX_BATTLE_BASE)
                .count() as i64;
            Some((n.min(want), want))
        }
        46 => {
            let want = g(1);
            let deployed: std::collections::HashSet<i32> =
                u.deploys.iter().map(|(_, h)| *h).collect();
            let n: i64 = u
                .heroes
                .iter()
                .filter(|h| deployed.contains(&h.uid))
                .map(|h| h.hp_cur.max(0) as i64)
                .sum();
            Some((n.min(want), want))
        }
        53 => {
            let want = g(1);
            let p = u.forces_power() as i64;
            Some((p.min(want), want))
        }
        // 行为型条件：第二个参数是目标值，0 表示「做一次即完成」。
        //   10 TASK_JOIN_UNION      加入公会
        //   22 TASK_HERO_LEVEL_REACH "22,<mode>,<level>" 任意英雄等级（mode 1）
        //   24 TASK_SKILL_REACH      "24,<mode>,<count>" mode 1=已学技能数 2=已研究技能数
        //   26 TASK_SET_FORM_POS     上阵阵位数（= 当前上阵卡数）
        //   48 TASK_LEARN_SKILL      学过技能（leared_num>0）
        //   49 TASK_RESEARCH_SKILL   研究过技能（research_num>0）
        //   50 TASK_HERO_AWAKE       觉醒武将
        //   51 TASK_HERO_ADVANCE     进阶武将
        //   74 TASK_BUILDING_ALL     全部设施建成
        10 => {
            let want = g(1).max(1);
            let cur = if u.guild_id > 0 { 1 } else { 0 };
            Some((cur.min(want), want))
        }
        22 => {
            let want = g(2).max(1);
            let cur = u.heroes.iter().map(|h| h.level as i64).max().unwrap_or(0);
            Some((cur.min(want), want))
        }
        24 => {
            let want = g(2).max(1);
            let mode = g(1);
            let cur = match mode {
                2 => u.skills.iter().filter(|s| s.research_num > 0).count() as i64,
                _ => u.skills.iter().filter(|s| s.leared_num > 0).count() as i64,
            };
            Some((cur.min(want), want))
        }
        26 => {
            let want = g(2).max(1);
            let cur = u.deploys.len() as i64;
            Some((cur.min(want), want))
        }
        48 => {
            let want = g(1).max(1);
            let cur = if u.skills.iter().any(|s| s.leared_num > 0) { 1 } else { 0 };
            Some((cur.min(want), want))
        }
        49 => {
            let want = g(1).max(1);
            let cur = if u.skills.iter().any(|s| s.research_num > 0) { 1 } else { 0 };
            Some((cur.min(want), want))
        }
        50 => {
            let want = g(1).max(1);
            let cur = if u.heroes.iter().any(|h| h.awake_state > 0) { 1 } else { 0 };
            Some((cur.min(want), want))
        }
        51 => {
            let want = g(1).max(1);
            let cur = if u.heroes.iter().any(|h| h.advance > 0) { 1 } else { 0 };
            Some((cur.min(want), want))
        }
        74 => {
            let want = g(1).max(1);
            let cur = if !u.builds.is_empty() && u.builds.iter().all(|(_, lv)| *lv > 0) { 1 } else { 0 };
            Some((cur.min(want), want))
        }
        // 占城类：文案是「所在公会占领」，但本服 AI 与真人在同一公会里代打，
        // 按公会口径会让所有占城任务被 AI 的战果顶成「完成」（用户实测反馈）。
        // 因此改成**只算本人作为最后攻方（chief）拿下的城**，AI 代打不计。
        //   16 TASK_UNION_OCCUPY_CITY "16,<count>,<min_level>,0"
        //   60 TASK_OCCUPY_NPC_CITY   "60,<count>,<region>,<level>" region=0 不限州；
        //      region 与 level 都为 0 时按「首府」计（17001/18001/19001/20001/21001 文案都是首府）
        //   63 TASK_OCCUPY_LEVEL      "63,<count>,<level>,0" 占领关卡（is_pass）
        16 => {
            let want = g(1).max(1);
            let min_lv = g(2) as i32;
            let n = guild_cities(&u.data_dir, u.guild_id)
                .iter()
                .filter(|(lv, _, _, _, chief)| {
                    *chief == u.user_id as i32 && (min_lv <= 0 || *lv >= min_lv)
                })
                .count() as i64;
            Some((n.min(want), want))
        }
        60 => {
            let want = g(1).max(1);
            let region = g(2) as i32;
            let min_lv = g(3) as i32;
            let capital_only = region == 0 && min_lv == 0;
            let n = guild_cities(&u.data_dir, u.guild_id)
                .iter()
                .filter(|(lv, reg, cap, pass, chief)| {
                    *chief == u.user_id as i32
                        && !*pass
                        && (region == 0 || *reg == region)
                        && (min_lv <= 0 || *lv >= min_lv)
                        && (!capital_only || *cap)
                })
                .count() as i64;
            Some((n.min(want), want))
        }
        63 => {
            let want = g(1).max(1);
            let min_lv = g(2) as i32;
            let n = guild_cities(&u.data_dir, u.guild_id)
                .iter()
                .filter(|(lv, _, _, pass, chief)| {
                    *chief == u.user_id as i32 && *pass && (min_lv <= 0 || *lv >= min_lv)
                })
                .count() as i64;
            Some((n.min(want), want))
        }
        57 => {
            let want = g(2).max(1);
            let cur = u.exercise.cur_id.max(0) as i64;
            Some((cur.min(want), want))
        }
        _ => None,
    }
}

/// DB_task.conditions = "N;type,a,b,c;..."：全部条件达标才算完成。
/// 返回 (是否完成, 各条件当前进度, 各条件目标)。
pub fn eval_task(u: &UserCtx, conditions: &str) -> (bool, Vec<i64>, Vec<i64>) {
    let parts: Vec<&str> = conditions.split(';').filter(|s| !s.trim().is_empty()).collect();
    if parts.len() < 2 {
        return (false, Vec::new(), Vec::new());
    }
    let mut all_done = true;
    let mut curs = Vec::new();
    let mut wants = Vec::new();
    for p in &parts[1..] {
        match condition_progress(u, p) {
            Some((cur, want)) => {
                curs.push(cur);
                wants.push(want);
                if cur < want {
                    all_done = false;
                }
            }
            // 不支持的类型：进度 0、目标按 parts[1]（有目标才有意义），不达标。
            None => {
                let f: Vec<i64> =
                    p.split(',').filter_map(|x| x.trim().parse::<i64>().ok()).collect();
                let want = f.get(1).copied().unwrap_or(0);
                curs.push(0);
                wants.push(want);
                all_done = false;
            }
        }
    }
    (all_done, curs, wants)
}

/// Tb_task 行：只发未领奖的（got_award==0；领过的行客户端 setTaskData 直接
/// 过滤——不需要下发）。带前导逗号，嵌进 {facility_rows} 所在的数组。
///
/// 行字段（DbTableDesList.task = {name:"Tb_task", key_index:"task_id_u"}，
/// dbt_sm.dis 00511-0052A）：
///   * task_id_u  主键——没有它 DbDataChange 无法正确存行，任务列表残缺；
///   * is_completed  完成判定（refresh 里 detail.is_completed 决定完成/前往按钮）；
///   * complete_amounts  各条件当前进度（分号串），m_lblProgresses 显示 "x/N"；
///   * amounts  各条件目标值（分号串，DB_task 静态表无此字段，必须由服务端下发）。
pub fn task_rows(u: &UserCtx) -> String {
    let mut s = String::new();
    for (tid, def) in defs() {
        if u.tasks_done.contains(tid) {
            continue;
        }
        let (done, curs, wants) = eval_task(u, &def.conditions);
        let cur_str = curs
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(";");
        let want_str = wants
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(";");
        s.push_str(&format!(
            ",[2,\"Tb_task\",{{\"task_id_u\":{tid},\"task_id\":{tid},\"task_type\":{},\"got_award\":0,\"is_completed\":{},\"complete_amounts\":\"{cur_str}\",\"amounts\":\"{want_str}\"}}]",
            def.task_type, done
        ));
    }
    s
}

/// 已完成但还没领奖的任务，按 task_type 过滤（`types` 为空 = 不限）。
/// 给 AI 用：按公会职位划分任务类别，避免 10 个 AI 抢同一批任务。
pub fn claimable_by(u: &UserCtx, types: &[i32]) -> Vec<i32> {
    let mut out = Vec::new();
    for (tid, def) in defs() {
        if u.tasks_done.contains(tid) {
            continue;
        }
        if !types.is_empty() && !types.contains(&def.task_type) {
            continue;
        }
        if eval_task(u, &def.conditions).0 {
            out.push(*tid);
        }
    }
    out.sort();
    out
}

/// AI 的行为目标：把「还没完成」的任务条件翻译成一个能在地图上执行的动作。
/// 有它，AI 才会主动去打那座首府、找那块高级地、升那座设施，
/// 而不是干等条件自然满足（面板永远 0/N）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    /// 占一座城：capital 只认首府，pass_only 只认关卡，region=0 不限州
    City { capital: bool, pass_only: bool, region: i32, min_level: i32 },
    /// 再拿一块 level 级以上的地
    LandLevel(i32),
    /// 把某设施升到 level
    Build { bid: i32, level: i32 },
}

/// 取该账号在 `types` 类别里优先级最高、且还没完成的那条任务，
/// 把它的第一个未达标条件翻译成 Goal（批次内只取一条，避免 AI 东一榔头西一棒）。
pub fn next_goal(u: &UserCtx, types: &[i32]) -> Option<Goal> {
    let mut cands: Vec<&TaskDef> = defs()
        .values()
        .filter(|d| types.is_empty() || types.contains(&d.task_type))
        .filter(|d| !u.tasks_done.contains(&d.task_id))
        .collect();
    cands.sort_by_key(|d| (d.priority, d.task_id));
    for d in cands.iter().take(60) {
        // 已全部达标，只等领奖 —— 不算行为目标。
        if eval_task(u, &d.conditions).0 {
            continue;
        }
        for part in d.conditions.split(';') {
            let f: Vec<i64> = part
                .split(',')
                .filter_map(|x| x.trim().parse::<i64>().ok())
                .collect();
            if f.is_empty() {
                continue;
            }
            let Some((cur, want)) = condition_progress(u, part) else {
                continue;
            };
            if cur >= want {
                continue;
            }
            match f[0] {
                // 15,<count>,<land_lv>,0 → 去拿一块该等级的地
                15 => return Some(Goal::LandLevel(f.get(2).copied().unwrap_or(1) as i32)),
                // 60,<count>,<region>,<level> → 首府/指定州的城
                60 => {
                    let region = f.get(2).copied().unwrap_or(0) as i32;
                    let min_level = f.get(3).copied().unwrap_or(0) as i32;
                    return Some(Goal::City {
                        capital: region == 0 && min_level == 0,
                        pass_only: false,
                        region,
                        min_level,
                    });
                }
                // 63,<count>,<level>,0 → 关卡
                63 => {
                    let min_level = f.get(2).copied().unwrap_or(0) as i32;
                    return Some(Goal::City {
                        capital: false,
                        pass_only: true,
                        region: 0,
                        min_level,
                    });
                }
                // 16,<count>,<min_level>,0 → 任意城
                16 => {
                    let min_level = f.get(2).copied().unwrap_or(0) as i32;
                    return Some(Goal::City {
                        capital: false,
                        pass_only: false,
                        region: 0,
                        min_level,
                    });
                }
                // 14,<city>,<build_id>,<level> → 升级设施
                14 => {
                    let bid = f.get(2).copied().unwrap_or(0) as i32;
                    let level = f.get(3).copied().unwrap_or(1).max(1) as i32;
                    if bid > 0 {
                        return Some(Goal::Build { bid, level });
                    }
                }
                _ => {}
            }
        }
    }
    None
}

/// 领奖（cmd 400）。Ok 表示发放成功（回包 [task_id] 由调用方组装）；失败返回/// Err 原因（客户端回 [0] 静默：DB_task[0] 不存在 → onAskCompleteTask 直接
/// return，不弹奖励窗）。
pub fn grant(u: &mut UserCtx, task_id: i32) -> Result<(), &'static str> {
    let Some(def) = defs().get(&task_id) else {
        return Err("no such task");
    };
    if u.tasks_done.contains(&task_id) {
        return Err("already claimed");
    }
    if !eval_task(u, &def.conditions).0 {
        return Err("conditions not met");
    }
    // rewards = "drop,count;..."。dropType = CommonData.dropType/RES_ID 枚举
    //（commondata.dis 024A9..02532）：1木 2石 3铁 4粮 5铜钱 7经验 10征兵点
    // 11名望 12令 19技能点 21选卡 99元宝。落得到存档的才发，其余 log 跳过。
    for part in def.rewards.split(';') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let f: Vec<i64> = p.split(',').filter_map(|x| x.trim().parse::<i64>().ok()).collect();
        if f.len() < 2 {
            continue;
        }
        let (drop, n) = (f[0] as i32, f[1] as i32);
        match drop {
            1 => u.res[0] += n,
            2 => u.res[1] += n,
            3 => u.res[2] += n,
            4 => u.res[3] += n,
            99 => u.diamond += n,
            other => {
                crate::log::log_line(&format!(
                    "[task] reward drop={other} n={n} skipped (no backing field) task={task_id}"
                ));
            }
        }
    }
    u.tasks_done.push(task_id);
    crate::log::log_line(&format!(
        "[task] award granted task={task_id} rewards={}",
        def.rewards
    ));
    Ok(())
}

/// 单测（依赖真实 data/task.txt；cargo test 的 cwd = crate 根）。
#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::UserCtx;

    fn test_user() -> UserCtx {
        UserCtx::new()
    }

    #[allow(dead_code)]
    fn def(id: i32, conds: &str, rewards: &str) -> TaskDef {
        TaskDef {
            task_id: id,
            task_type: 1,
            priority: 1,
            follow_tasks: String::new(),
            conditions: conds.to_string(),
            rewards: rewards.to_string(),
        }
    }

    #[test]
    fn parses_real_table() {
        let d = defs();
        assert_eq!(d.len(), 167, "data/task.txt 应有 167 个任务");
        let t = d.get(&10101).expect("新手第一个任务 10101");
        assert_eq!(t.conditions, "1;15,3,1,0;");
        assert_eq!(t.rewards, "5,3000;11,2500;1,1500;3,1500;4,3000;");
    }

    /// 收集 n 块不同的 Lv1 地 wid（相邻 wid 等级可能不同，逐个挑）。
    fn find_lv1_wids(n: usize) -> Vec<i32> {
        let mut out = Vec::new();
        for w in 10101..200000i32 {
            if out.len() >= n {
                break;
            }
            if crate::game::land::land_def(w).level == 1 {
                out.push(w);
            }
        }
        out
    }

    #[test]
    fn occupy_tile_condition() {
        let mut u = test_user();
        let lv1 = find_lv1_wids(3);
        let mut lv5_wid = 0;
        for w in 10101..200000i32 {
            if crate::game::land::land_def(w).level == 5 {
                lv5_wid = w;
                break;
            }
        }
        assert!(lv1.len() >= 3 && lv5_wid > 0, "应能找到 Lv1/Lv5 测试地块");
        // 10101「占领 3 格 Lv.1 土地」：2 块 Lv1 -> 未达标
        u.lands = vec![(lv1[0], 0, 0), (lv1[1], 0, 0)];
        let (done, curs, wants) = eval_task(&u, "1;15,3,1,0;");
        assert!(!done);
        assert_eq!((curs[0], wants[0]), (2, 3));
        // 3 块 Lv1 -> 达标
        u.lands.push((lv1[2], 0, 0));
        let (done, _, _) = eval_task(&u, "1;15,3,1,0;");
        assert!(done);
        // 3 块 Lv5 -> 不算（等级过滤）
        let mut lv5s = Vec::new();
        for w in 10101..200000i32 {
            if crate::game::land::land_def(w).level == 5 {
                lv5s.push(w);
                if lv5s.len() >= 3 {
                    break;
                }
            }
        }
        u.lands = lv5s.iter().map(|w| (*w, 0, 0)).collect();
        let (done, curs, _) = eval_task(&u, "1;15,3,1,0;");
        assert!(!done);
        assert_eq!(curs[0], 0);
        // 10301「占领 1 格 Lv.2 土地」：Lv1 地不顶数
        let (done, _, _) = eval_task(&u, "1;15,1,2,0;");
        assert!(!done);
    }

    #[test]
    fn building_and_resource_conditions() {
        let mut u = test_user();
        u.builds = vec![(13, 2)];
        // 建筑 13 需要 1 级 -> 已建成 2 级 -> 达标（进度封顶到目标）
        let (done, curs, wants) = eval_task(&u, "1;14,1,13,1;");
        assert!(done);
        assert_eq!((curs[0], wants[0]), (1, 1));
        // 建筑 13 需要 3 级 -> 未达标
        let (done, curs, wants) = eval_task(&u, "1;14,1,13,3;");
        assert!(!done);
        assert_eq!((curs[0], wants[0]), (2, 3));
        // 资源 1（木）需要 350 -> 存量 1000 -> 达标
        u.res = [1000, 0, 0, 0];
        let (done, _, _) = eval_task(&u, "1;17,350,1,0;");
        assert!(done);
        assert!(!eval_task(&u, "1;17,350,2,0;").0);
    }

    #[test]
    fn multi_condition_all_must_hold() {
        let mut u = test_user();
        // 10201: 0;17,350,1,0;17,350,2,0;17,350,3,0 —— 资源清零后三条全未达标
        u.res = [0, 0, 0, 0];
        let (done, curs, _) = eval_task(&u, "0;17,350,1,0;17,350,2,0;17,350,3,0;");
        assert!(!done);
        assert_eq!(curs, vec![0, 0, 0]);
        u.res = [400, 400, 400, 0];
        let (done, _, _) = eval_task(&u, "0;17,350,1,0;17,350,2,0;17,350,3,0;");
        assert!(done);
    }

    #[test]
    fn behavior_conditions() {
        let mut u = test_user();
        // 10 加入公会：10807 "1;10,1,0,0;"
        assert!(!eval_task(&u, "1;10,1,0,0;").0);
        u.guild_id = 9001;
        assert!(eval_task(&u, "1;10,1,0,0;").0);
        // 24 技能数：10502 "1;24,1,5,0;" mode1=已学
        for i in 0..4 {
            u.skills.push(crate::logic::UserSkill {
                uid: i + 1,
                skill_id: 200001 + i,
                research_num: 3,
                leared_num: 1,
                progress: 100,
                skill_type: 3,
            });
        }
        let (done, curs, wants) = eval_task(&u, "1;24,1,5,0;");
        assert!(!done);
        assert_eq!((curs[0], wants[0]), (4, 5));
        u.skills.push(crate::logic::UserSkill {
            uid: 9,
            skill_id: 200010,
            research_num: 3,
            leared_num: 2,
            progress: 100,
            skill_type: 3,
        });
        assert!(eval_task(&u, "1;24,1,5,0;").0);
        // mode2 = 已研究（research_num>0）：只剩 4 条有 research 时 4/5
        assert_eq!(eval_task(&u, "1;24,2,5,0;").1, vec![5]);
        // 48 学过技能 / 49 研究过技能
        assert!(eval_task(&u, "1;48,1,0,0;").0);
        assert!(eval_task(&u, "1;49,1,0,0;").0);
        // 26 阵位：10706 "1;26,1,3,0;"（deploys 为空 -> 0/3）
        let (done, curs, wants) = eval_task(&u, "1;26,1,3,0;");
        assert!(!done);
        assert_eq!((curs[0], wants[0]), (0, 3));
        // 74 全部设施建成：builds 全 >0 -> 达标；有一条 0 级 -> 不达标
        u.builds = vec![(10, 1), (13, 2)];
        assert!(eval_task(&u, "1;74,1,0,0;").0);
        u.builds = vec![(10, 1), (13, 0)];
        assert!(!eval_task(&u, "1;74,1,0,0;").0);
        // 57 演武进度：10508 要求 cur_id>=11
        u.exercise.cur_id = 5;
        let (done, curs, wants) = eval_task(&u, "1;57,1,11,0;");
        assert!(!done);
        assert_eq!((curs[0], wants[0]), (5, 11));
        u.exercise.cur_id = 11;
        assert!(eval_task(&u, "1;57,1,11,0;").0);
        // 16/60/63 依赖公会占城状态：未入会时一律 0
        u.guild_id = 0;
        assert!(!eval_task(&u, "1;16,1,3,0;").0);
        assert!(!eval_task(&u, "1;60,1,0,0;").0);
        assert!(!eval_task(&u, "1;63,1,1,0;").0);
    }

    /// 占城条件只认「本人作为最后攻方（chief）拿下的城」：同公会 AI 代打的城
    /// 不给进度。用真实表里的 1560939（州10 的 8 级首府）造状态文件验证。
    #[test]
    fn city_conditions_require_self_capture() {
        let dir = crate::testutil::tmp("task_city");
        let dir = dir.to_str().unwrap();
        let mut u = test_user();
        u.data_dir = dir.to_string();
        u.user_id = 10001;
        u.guild_id = 9;
        // captured_at 用当前时间：占城条件按「最近一次占领」的时间窗判定，
        // 写死时间戳会随时间推移落到窗口外，测试就会无故变红。
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        // AI 代打：owner=9 但 chief=0 -> 不算
        std::fs::write(
            format!("{dir}/npc_city_state.txt"),
            format!("# wid\towner_guild\thp_cur\tdmg\tchief_uid\tcaptured_at\n1560939\t9\t50000\t\t0\t{now}\n"),
        )
        .unwrap();
        assert!(!eval_task(&u, "1;60,1,0,0;").0, "AI 代打的首府不应完成任务");
        assert!(!eval_task(&u, "1;16,1,3,0;").0, "AI 代打的城池不应完成公会占城任务");
        // 本人打下：chief=10001 -> 首府 + 3 级以上城池都成立
        std::fs::write(
            format!("{dir}/npc_city_state.txt"),
            format!("# wid\towner_guild\thp_cur\tdmg\tchief_uid\tcaptured_at\n1560939\t9\t50000\t\t10001\t{now}\n"),
        )
        .unwrap();
        assert!(eval_task(&u, "1;60,1,0,0;").0);
        assert!(eval_task(&u, "1;16,1,3,0;").0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn grant_pays_resources_and_marks_done() {
        let mut u = test_user();
        u.lands = vec![(1, 0, 0), (2, 0, 0), (3, 0, 0)];
        let (w0, s0, i0, f0, before_diamond) =
            (u.res[0], u.res[1], u.res[2], u.res[3], u.diamond);
        // 10101: 占 3 块地 + 奖励 木1500 铁1500 粮3000（铜钱/名望跳过）
        assert!(grant(&mut u, 10101).is_ok());
        assert_eq!(u.res[0], w0 + 1500);
        assert_eq!(u.res[1], s0);
        assert_eq!(u.res[2], i0 + 1500);
        assert_eq!(u.res[3], f0 + 3000);
        assert_eq!(u.diamond, before_diamond);
        assert!(u.tasks_done.contains(&10101));
        // 已领过 -> 再领返回 Err
        assert!(grant(&mut u, 10101).is_err());
    }

    #[test]
    fn task_rows_skip_claimed_and_report_state() {
        let mut u = test_user();
        let lv1 = find_lv1_wids(3);
        u.lands = vec![(lv1[0], 0, 0), (lv1[1], 0, 0), (lv1[2], 0, 0)];
        let rows = task_rows(&u);
        assert!(rows.contains("\"task_id_u\":10101,"));
        assert!(rows.contains("\"task_id\":10101,"));
        // 完成态 + 进度字段（3/3）
        assert!(rows.contains("\"task_id_u\":10101,\"task_id\":10101,\"task_type\":1,\"got_award\":0,\"is_completed\":true"));
        assert!(rows.contains("complete_amounts"));
        assert!(rows.contains("amounts"));
        u.tasks_done.push(10101);
        let rows = task_rows(&u);
        assert!(!rows.contains("\"task_id_u\":10101,"));
    }
}
