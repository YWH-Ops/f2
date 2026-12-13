//! AI 的周期性维护：公会捐献、废弃要塞清扫、任务领取节奏、补员与出生点。
//!
//! 这些都带「上次做的时间」节流（`LAST_*` OnceLock），所以集中一处，别拆散。

use super::*;

// ---------------------------------------------------------------------------
// 落地：按配置补号 / 停用
// ---------------------------------------------------------------------------

/// AI 捐献的节流闸门：每 10 分钟一轮，每人 100 经验（四种资源各 25）。
pub(crate) static LAST_UNION_DONATE: std::sync::OnceLock<Mutex<u64>> = std::sync::OnceLock::new();

pub(crate) fn maybe_union_donate(handle: &Arc<AiHandle>, now: u64) {
    pub(crate) const INTERVAL: u64 = 600;
    pub(crate) const PER_AI: u32 = 100;
    let dir = handle.cfg.data_dir.clone();
    let members: Vec<(String, u32)> = {
        let st = handle.states.lock().unwrap_or_else(|e| e.into_inner());
        st.iter()
            // 只有真正的 AI 账号才代捐；玩家代理账号也在 states 里，别把它算进来。
            .filter(|s| s.active && s.account.starts_with("ai_"))
            .map(|s| (s.account.clone(), s.uid))
            .collect()
    };
    // 启动早期 states 还没载入时不要白白占用闸门，否则要等满 10 分钟才轮到第一轮。
    if members.is_empty() {
        return;
    }
    let gate = LAST_UNION_DONATE.get_or_init(|| Mutex::new(0));
    {
        let mut last = gate.lock().unwrap_or_else(|e| e.into_inner());
        if now < *last + INTERVAL {
            return;
        }
        *last = now;
    }
    let mut touched: std::collections::HashSet<i32> = std::collections::HashSet::new();
    for (acc, uid) in members {
        if let Some(gid) = crate::game::guild::ai_donate(&dir, &acc, uid, PER_AI) {
            touched.insert(gid);
        }
    }
    for gid in touched {
        crate::logic::push_guild_overview(&handle.cfg, &handle.shared, gid);
    }
}

/// 要塞清理的节流闸门：AI 只把要塞留在**还在进行中的作战圈**里。
pub(crate) static LAST_FORT_SWEEP: std::sync::OnceLock<Mutex<u64>> = std::sync::OnceLock::new();

/// 作战结束/取消/失败后，AI 在该圈里建的中转要塞没有意义了（ hostilities 结束，
/// 部队不再需要从这个点出发），留着只会把地图铺满。这里按「要塞坐标是否仍落在
/// 某个进行中作战的圈内」判定，不在任何活跃圈里的 AI 要塞一律拆掉；真人自己的
/// 要塞不碰。用户反馈的「AI 在其他地方乱建要塞」就是这种历史任务遗留的塞。
pub(crate) fn maybe_cleanup_forts(handle: &Arc<AiHandle>, now: u64) {
    pub(crate) const INTERVAL: u64 = 60;
    let dir = handle.cfg.data_dir.clone();
    let ai_members: Vec<(String, u32)> = {
        let st = handle.states.lock().unwrap_or_else(|e| e.into_inner());
        st.iter()
            .filter(|s| s.active && s.account.starts_with("ai_"))
            .map(|s| (s.account.clone(), s.uid))
            .collect()
    };
    if ai_members.is_empty() {
        return;
    }
    let gate = LAST_FORT_SWEEP.get_or_init(|| Mutex::new(0));
    {
        let mut last = gate.lock().unwrap_or_else(|e| e.into_inner());
        if now < *last + INTERVAL {
            return;
        }
        *last = now;
    }
    // 要塞的合法生命周期：
    //   * 作战进行中（准备/待攻/执行）→ 必须留着，是围城/中转的落脚点；
    //   * 作战刚打完（SUCCEEDED）的 1 小时内 → 也留着，玩家/部队还要从这儿继续推；
    //   * 只有「从来没被任何作战用过」或「打完超过 1 小时」的塞才算遗留，拆掉。
    // 之前只看 active，城一打下 op 变 SUCCEEDED，下一个 60 秒巡查就把整圈围城塞
    // 全拆了（用户看到要塞凭空消失）。
    pub(crate) const KEEP_AFTER_SUCCESS: u64 = 3600;
    let keep_ops: Vec<crate::flow::guild_operation::Op> = crate::flow::guild_operation::load(&dir)
        .into_iter()
        .filter(|o| {
            matches!(
                o.state,
                crate::flow::guild_operation::STATE_RECRUITING
                    | crate::flow::guild_operation::STATE_PREPARING
                    | crate::flow::guild_operation::STATE_WAITING_ATTACK
                    | crate::flow::guild_operation::STATE_EXECUTING
            ) || (o.state == crate::flow::guild_operation::STATE_SUCCEEDED
                && now <= o.updated_at + KEEP_AFTER_SUCCESS)
        })
        .collect();
    // 已经作为「作战要塞」登记过的 wid 一律保留：围城要塞是作战产物，
    // 城打完、作战结束也不该当成废墟拆掉（用户看到的就是「建了又消失」）。
    // 只有从来没被任何作战登记过、也不在任何作战圈里的塞，才是真·乱建。
    let mut registered: HashSet<i32> = HashSet::new();
    for o in crate::flow::guild_operation::load(&dir) {
        for b in crate::flow::guild_operation::fort_binds(&dir, o.id) {
            registered.insert(b.wid);
        }
    }
    let mut regions: HashSet<i32> = HashSet::new();
    for (acc, uid) in ai_members {
        let gid = crate::game::guild::guild_id_of(&dir, &acc);
        if gid <= 0 {
            continue;
        }
        for f in crate::flow::fort::of_guild(&dir, gid) {
            if f.owner_uid != uid {
                continue;
            }
            if registered.contains(&f.wid) {
                continue;
            }
            if keep_ops.iter().any(|o| o.in_area(f.wid)) {
                continue;
            }
            if crate::flow::fort::remove(&dir, f.wid) {
                crate::flow::guild_operation::event(
                    &dir,
                    0,
                    uid,
                    "fort_demolish",
                    &format!("wid={} stale", f.wid),
                    now,
                );
                regions.insert(f.wid / 1_000_000);
            }
        }
    }
    for r in regions {
        crate::logic::broadcast_world(&handle.cfg, &handle.shared, r);
    }
}

// ---------------------------------------------------------------------------
// 任务节奏（AI 自己按世界阶段推进任务面板，不同职位分工不同类别）
// ---------------------------------------------------------------------------

/// 每个 AI 领任务的最小间隔：60 秒一个，别一次把整面板刷完。
pub(crate) static LAST_TASK_CLAIM: std::sync::OnceLock<Mutex<HashMap<String, u64>>> = std::sync::OnceLock::new();

/// 每个世界阶段（world::progress 的 phase）每 AI 可完成的任务数。
/// 167 个任务 / 13 个阶段 ≈ 13，取 12，让 AI 跟着赛季节奏走而不是开局全清。
pub(crate) const AI_TASKS_PER_PHASE: u32 = 12;

/// 公会职位 → 该职位负责的任务类别（task_type：1 战略目标 2 领土 3 建筑
/// 4 部队 5 公会 6 探索 7 系统）。七类各自有归属，互不抢活：
/// 会长抓战略目标，副会长抓部队与公会，官员/指挥官抓领土与建筑，
/// 普通成员补探索与系统——这样「世界」的推进是分工的，
/// 而不是所有 AI 都扑在同一类任务上（用户口径：世界按职位不一样）。
pub(crate) fn task_types_for_position(pos: u32) -> Vec<i32> {
    match pos {
        1 => vec![1],
        2 => vec![4, 5],
        3 | 4 | 5 => vec![2, 3],
        // 普通成员没有专属类别，补会长/官员没做完的主线（1~5 类）；
        // 6/7 类（探索/系统）条件挂在客户端埋点上（点帮助、世界发言、绑定账号），
        // 服务端没有行为源，谁也不去空领。
        _ => vec![1, 2, 3, 4, 5],
    }
}

pub(crate) fn guild_position(dir: &str, gid: i32, uid: u32) -> u32 {
    crate::game::guild::member_position(dir, gid, uid)
}

/// 任务驱动的攻城节流（账号 → 上次出手时间）。攻城一轮可能刷几十条战报，
/// 打不下也不能每 tick 重来。
pub(crate) static LAST_TASK_CITY: std::sync::OnceLock<Mutex<HashMap<String, u64>>> =
    std::sync::OnceLock::new();

/// 按任务目标挑一座城：同州、未被自家公会占、40 格内、条件匹配，取最近的。
pub(crate) fn goal_city_target(
    user: &UserCtx,
    dir: &str,
    capital: bool,
    pass_only: bool,
    region: i32,
    min_level: i32,
) -> Option<i32> {
    if user.guild_id <= 0 {
        return None;
    }
    let gid = user.guild_id;
    let mut best: Option<(i32, i32)> = None;
    for c in crate::game::world::cities().values() {
        // 任务点名了某个州（如「在哈克/蒙斯特/科普罗占 1 座首府」）就跨州去找；
        // 没点名（占 1 座首府 / 占 N 座城）先吃本州的，本州没有才放宽。
        if region > 0 {
            if c.region != region {
                continue;
            }
        } else if c.region != user.region {
            continue;
        }
        if capital && !c.is_capital {
            continue;
        }
        if pass_only && !c.is_pass {
            continue;
        }
        // 16 类要的是「任意一座城」，首府/关卡各有自己的任务，别混着打。
        if !capital && !pass_only && (c.is_capital || c.is_pass) {
            continue;
        }
        if min_level > 0 && c.level < min_level {
            continue;
        }
        if crate::game::world::state(dir, c.wid).owner == gid {
            continue;
        }
        let d = ((c.wid / 10000 - user.city_x).abs()).max((c.wid % 10000 - user.city_y).abs());
        if best.map_or(true, |(bd, _)| d < bd) {
            best = Some((d, c.wid));
        }
    }
    best.map(|(_, w)| w)
}

pub(crate) fn task_phase_path(dir: &str) -> String {
    format!("{dir}/ai_task_phase.txt")
}

/// 本阶段该账号的进度：(已完成数, 本阶段首次完成的时间)。
/// 记盘格式 `账号 \t 区域阶段 \t 数量 \t 首次时间`，重启不重置。
pub(crate) fn task_phase_claims(dir: &str, account: &str, key: i64) -> (u32, u64) {
    let Ok(text) = std::fs::read_to_string(task_phase_path(dir)) else {
        return (0, 0);
    };
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 3 && f[0] == account && f[1].parse::<i64>().ok() == Some(key) {
            let n = f[2].parse().unwrap_or(0);
            let first = f.get(3).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
            return (n, first);
        }
    }
    (0, 0)
}

pub(crate) fn task_phase_bump(dir: &str, account: &str, key: i64, now: u64) {
    let path = task_phase_path(dir);
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let mut out = String::new();
    let mut hit = false;
    for line in old.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 3 && f[0] == account && f[1].parse::<i64>().ok() == Some(key) {
            let n: u32 = f[2].parse().unwrap_or(0);
            let first = f.get(3).and_then(|x| x.parse::<u64>().ok()).unwrap_or(now);
            out.push_str(&format!("{account}\t{key}\t{}\t{first}\n", n + 1));
            hit = true;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !hit {
        out.push_str(&format!("{account}\t{key}\t1\t{now}\n"));
    }
    let _ = std::fs::write(path, out);
}

/// 给旧记录（只有三列）补上「本阶段首次时间」，让软配额开始计时。
pub(crate) fn task_phase_stamp(dir: &str, account: &str, key: i64, now: u64) {
    let path = task_phase_path(dir);
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let mut out = String::new();
    let mut hit = false;
    for line in old.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 3 && f[0] == account && f[1].parse::<i64>().ok() == Some(key) {
            let n: u32 = f[2].parse().unwrap_or(0);
            let first = f.get(3).and_then(|x| x.parse::<u64>().ok()).unwrap_or(now);
            out.push_str(&format!("{account}\t{key}\t{n}\t{first}\n"));
            hit = true;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !hit {
        out.push_str(&format!("{account}\t{key}\t0\t{now}\n"));
    }
    let _ = std::fs::write(path, out);
}

/// 按「世界节奏 + 职位」领一个已完成的任务。返回领到的 task_id。
pub(crate) fn claim_task_by_rhythm(handle: &Arc<AiHandle>, dir: &str, user: &mut UserCtx, now: u64) -> Option<i32> {
    // 只代自觉 AI 自己的号：被接管的真人账号要留给他自己点「完成」。
    if !user.account.starts_with("ai_") {
        return None;
    }
    pub(crate) const INTERVAL: u64 = 60;
    let gate = LAST_TASK_CLAIM.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let mut g = gate.lock().unwrap_or_else(|e| e.into_inner());
        let last = g.get(&user.account).copied().unwrap_or(0);
        if now < last + INTERVAL {
            return None;
        }
        // 闸门先占住：任务条件多半还没满足，不必每个 tick 全表评估一次。
        g.insert(user.account.clone(), now);
    }
    let pos = guild_position(dir, user.guild_id, user.user_id);
    let types = task_types_for_position(pos);
    let phase = crate::game::world::progress(dir, user.region, now).phase;
    let key = user.region as i64 * 1000 + phase as i64;
    // 节奏配额：本阶段先给 12 条（AI_TASKS_PER_PHASE），之后每 20 分钟再放 2 条、
    // 上限 24。这样世界阶段卡住不动时 AI 不会整段停摆，也不会一口气把面板刷满。
    let (claimed, first) = task_phase_claims(dir, &user.account, key);
    let quota = if claimed == 0 {
        AI_TASKS_PER_PHASE
    } else if first == 0 {
        // 老记录没记首次时间：从现在开始计这一段节奏。
        task_phase_stamp(dir, &user.account, key, now);
        AI_TASKS_PER_PHASE
    } else if now < first {
        AI_TASKS_PER_PHASE
    } else {
        let extra = (((now - first) / 1200) as u32 * 2).min(AI_TASKS_PER_PHASE);
        AI_TASKS_PER_PHASE + extra
    };
    if claimed >= quota {
        return None;
    }
    let candidates = crate::game::task::claimable_by(user, &types);
    if candidates.is_empty() {
        return None;
    }
    // 同职位的几个 AI 别抢同一条：按 uid 在候选里错开，各领各的。
    let pick = (user.user_id as usize) % candidates.len();
    let tid = candidates[pick];
    if crate::game::task::grant(user, tid).is_ok() {
        task_phase_bump(dir, &user.account, key, now);
        log_line(&format!(
            "[ai] {} task={tid} claimed pos={pos} phase={phase} ({} this phase)",
            user.account,
            task_phase_claims(dir, &user.account, key).0
        ));
        let _ = handle;
        return Some(tid);
    }
    None
}

pub(crate) fn reconcile(handle: &Arc<AiHandle>) {
    let dir = handle.cfg.data_dir.clone();
    let plan = handle.plan.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if !plan.enabled {
        return;
    }
    let chars = store::read_chars(&format!("{dir}/characters.txt"));
    let mut existing: HashMap<String, u32> = HashMap::new(); // account -> uid
    let mut names: HashSet<String> = HashSet::new();
    let mut max_uid = 0u32;
    for line in chars.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 3 || f[0].starts_with('#') {
            continue;
        }
        names.insert(f[2].to_string());
        if let Ok(uid) = f[1].parse::<u32>() {
            max_uid = max_uid.max(uid);
            if f[0].starts_with("ai_") {
                existing.insert(f[0].to_string(), uid);
            }
        }
    }
    let mut states = handle.states.lock().unwrap_or_else(|e| e.into_inner());
    // 清掉存档里已不存在的孤儿状态（历史上 spawn 失败/删档留下的）。
    let known: HashSet<String> = existing.keys().cloned().collect();
    // 托管中的真实账号不在 ai_ 名单里，必须保留。
    states.retain(|s| known.contains(&s.account) || s.host);
    let now = logic::unix_now();
    let mut made = 0usize;
    let mut slot = 0usize;
    let regions = plan.regions.clone();
    for i in 0..plan.count.min(MAX_AI) {
        let region = regions[i % regions.len()];
        // 每州上限：超出时改投下一个州。
        let used_in_region = states
            .iter()
            .filter(|s| s.active && region_of(&dir, &s.account) == Some(region))
            .count();
        if used_in_region >= plan.max_per_region {
            slot += 1;
            if slot > regions.len() * 4 {
                break;
            }
            continue;
        }
        slot += 1;
        let account = format!("ai_{:04}", i + 1);
        if existing.contains_key(&account) {
            continue;
        }
        let tier = pick_tier(&plan, i);
        let uid = AI_UID_BASE + 1 + i as u32;
        let name = make_name(&mut names, plan.seed, i);
        if spawn_one(&dir, &account, uid, &name, region, tier, &plan, now) {
            made += 1;
            let member = if (i as u32 * 7 + plan.seed as u32) % 100 < plan.member_ratio {
                if tier >= 3 { 2 } else { 1 }
            } else {
                0
            };
            // 夜猫子：按 seed 稳定抽取，长期固定（不是每次重启重抽）。
            let owl = (i as u32 * 13 + plan.seed as u32) % 100 < plan.night_ratio;
            states.push(AiState {
                account,
                uid,
                tier,
                member,
                active: true,
                next_tick: now + 3 + (i as u64 % 17),
                merit: 0,
                guild_intent: 0,
                director: false,
                grudge: Vec::new(),
                last_bonus: 0,
                last_order: 0,
                last_relation: 0,
                last_attack: 0,
                last_growth: 0,
                owl,
                recharged: true,
                march: None,
                ret: None,
                host: false,
            });
        }
    }
    // 回填历史账号（升级前已有 ai_ 行但还没有 state）。
    for (acc, uid) in existing.iter() {
        if !states.iter().any(|s| &s.account == acc) {
            states.push(AiState {
                account: acc.clone(),
                uid: *uid,
                tier: 2,
                member: 0,
                active: true,
                next_tick: now + 5,
                merit: 0,
                guild_intent: 0,
                director: false,
                grudge: Vec::new(),
                last_bonus: 0,
                last_order: 0,
                last_relation: 0,
                last_attack: 0,
                last_growth: 0,
                owl: false,
                recharged: false,
                host: false,
                march: None,
                ret: None,
            });
        }
    }
    // 充值档位发放：新号在 spawn_one 里已发；旧档（升级前）在这里补发一次。
    let mut granted = 0i32;
    for s in states.iter_mut() {
        if s.recharged {
            continue;
        }
        let amount = match s.tier {
            1 => plan.recharge_weak,
            3 => plan.recharge_strong,
            _ => plan.recharge_normal,
        };
        let mut u = UserCtx::new();
        u.load(&s.account, &dir, &handle.cfg);
        if u.has_char && amount > 0 {
            u.diamond += amount;
            u.save(&dir);
            granted += amount;
        }
        s.recharged = true;
    }
    if granted > 0 {
        log_line(&format!("[ai] recharge granted to legacy accounts: {granted} diamonds"));
    }
    // 数量减少：多出来的停用（保留号，后台可清理）。
    // 托管中的真实账号是玩家自己的号，不占 AI 名额，必须豁免：
    // 它们由 data/ai_host.txt 追加在 ai_state.txt 末尾，若不跳过，
    // 启动时会在这里被误判为「超出 plan.count」而停用，导致托管静默失效。
    let mut active = 0usize;
    for s in states.iter_mut() {
        if !s.active {
            continue;
        }
        if s.host {
            continue;
        }
        active += 1;
        if active > plan.count {
            s.active = false;
        }
    }
    let _ = max_uid;
    save_states(&dir, &states);
    log_line(&format!(
        "[srv#{}] ai reconcile: plan={} made={} total={} active={}",
        handle.instance,
        plan.count,
        made,
        states.len(),
        states.iter().filter(|s| s.active).count()
    ));
}

pub(crate) fn region_of(dir: &str, account: &str) -> Option<i32> {
    for line in store::read_chars(&format!("{dir}/characters.txt")).lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 4 && f[0] == account {
            return f[3].parse().ok();
        }
    }
    None
}

pub(crate) fn pick_tier(plan: &Plan, i: usize) -> u8 {
    match plan.strength {
        TierMix::Weak => 1,
        TierMix::Normal => 2,
        TierMix::Strong => 3,
        TierMix::Mixed => {
            let r = (i as u32 * 37 + plan.seed as u32) % 100;
            if r < plan.strong_ratio {
                3
            } else if r < plan.strong_ratio + plan.normal_ratio {
                2
            } else {
                1
            }
        }
    }
}

pub(crate) fn make_name(names: &mut HashSet<String>, seed: u64, i: usize) -> String {
    pub(crate) const PRE: [&str; 12] = ["", "北", "南", "青", "白", "夜", "风", "龙", "神", "孤", "沧", "墨"];
    pub(crate) const GIVEN: [&str; 14] = [
        "凌", "霄", "云", "霜", "影", "川", "野", "无", "天", "玄", "战", "羽", "辰", "锋",
    ];
    pub(crate) const SUF: [&str; 5] = ["", "君", "客", "公子", "行者"];
    for k in 0..200usize {
        let n = (i + k) as u64;
        let a = PRE[((n * 7 + seed) % PRE.len() as u64) as usize];
        let b = GIVEN[((n * 3 + seed / 7) % GIVEN.len() as u64) as usize];
        let c = GIVEN[((n * 5 + seed / 11) % GIVEN.len() as u64) as usize];
        let d = SUF[((n * 11 + seed / 13) % SUF.len() as u64) as usize];
        let name = format!("{a}{b}{c}{d}");
        if name.chars().count() >= 2 && names.insert(name.clone()) {
            return name;
        }
    }
    let fallback = format!("无名{}", i + 1);
    names.insert(fallback.clone());
    fallback
}

pub(crate) fn spawn_anchor(region: i32, dir: &str) -> (i32, i32) {
    if let Ok(text) = std::fs::read_to_string(format!("{dir}/world_spawn.txt")) {
        for line in text.lines() {
            let l = line.split('#').next().unwrap_or("").trim();
            if l.is_empty() {
                continue;
            }
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 3 {
                continue;
            }
            if f[0].parse::<i32>().ok() == Some(region) {
                if let (Ok(x), Ok(y)) = (f[1].parse(), f[2].parse()) {
                    return (x, y);
                }
            }
        }
    }
    (290, 290)
}

pub(crate) fn spawn_one(
    dir: &str,
    account: &str,
    uid: u32,
    name: &str,
    region: i32,
    tier: u8,
    plan: &Plan,
    now: u64,
) -> bool {
    let (ax, ay) = spawn_anchor(region, dir);
    // 以出生锚点为中心做螺旋铺开，避开彼此主城（同州已有账号的坐标）。
    let taken = city_coords(dir);
    let mut pos = None;
    'outer: for r in 0..18i32 {
        for dx in -r..=r {
            for dy in -r..=r {
                if r > 0 && dx.abs() != r && dy.abs() != r {
                    continue;
                }
                let (x, y) = (ax + dx * 8, ay + dy * 8);
                if x < 10 || y < 10 || x > 1240 || y > 1240 {
                    continue;
                }
                // 主城是 9 格造型，AI 之间至少隔 20 格，避免地图上挤成一团。
                if taken
                    .iter()
                    .any(|(tx, ty)| (tx - x).abs() < 20 && (ty - y).abs() < 20)
                {
                    continue;
                }
                pos = Some((x, y));
                break 'outer;
            }
        }
    }
    let Some((x, y)) = pos else {
        log_line(&format!("[ai] spawn {account} failed: no free city slot"));
        return false;
    };

    // 所有 AI 都从「1 级、1 张 1 级卡、0 块地」起步，与真人新号同一条路径；
    // 强度只来自充值档位（氦晶多少 → 抽卡多少 → 卡池深浅），不送等级/武将/资源。
    let diamond = match tier {
        1 => plan.recharge_weak,
        3 => plan.recharge_strong,
        _ => plan.recharge_normal,
    };
    let (level, res) = (1, 3000);
    let mut u = UserCtx::new();
    u.account = account.to_string();
    u.data_dir = dir.to_string();
    u.user_id = uid;
    u.name = name.to_string();
    u.region = region;
    u.city_x = x;
    u.city_y = y;
    u.guide = 15;
    u.level = level;
    u.has_char = true;
    u.born = now as u32;
    u.res = [res; 4];
    u.diamond = diamond;
    let mut builds = logic::default_builds();
    for b in builds.iter_mut() {
        if b.0 == 30 {
            b.1 = tier as i32;
        }
    }
    u.builds = builds;

    // 初始武将：与真人同一个卡池（recruit_one），1 张 1 级卡。
    let bing0 = u.build_level(30);
    for _ in 0..1 {
        logic::recruit_one(&mut u);
        if let Some(h) = u.heroes.last_mut() {
            h.hp_cur = logic::hero_max_hp(h, bing0);
        }
    }
    // 上阵：把所有卡编进 3 队（初始只有 1 张）。
    auto_deploy(&mut u, &[]);
    u.save(dir);
    logic::write_born(dir, account, now as u32);
    logic::write_player_state(dir, account, &u.res, false);
    log_line(&format!(
        "[ai] spawned {account} uid={uid} name={name:?} region={region} tier={tier} city=({x},{y})"
    ));
    true
}

pub(crate) fn city_coords(dir: &str) -> Vec<(i32, i32)> {
    let mut v = Vec::new();
    for line in store::read_chars(&format!("{dir}/characters.txt")).lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 6 && !f[0].starts_with('#') {
            if let (Ok(x), Ok(y)) = (f[4].parse(), f[5].parse()) {
                v.push((x, y));
            }
        }
    }
    v
}

