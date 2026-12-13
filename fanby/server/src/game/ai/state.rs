//! AI 运行态：每个 AI 的进度快照、线程句柄、托管开关与主循环入口。
//!
//! `start()` 起一条线程跑 `run()`，`run()` 每轮做 reconcile → act → guild_tick，
//! 具体动作在 `act.rs` / `guild.rs`。

use super::*;

// ---------------------------------------------------------------------------
// 运行时状态
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct AiState {
    pub account: String,
    pub uid: u32,
    pub tier: u8,   // 1 弱 / 2 中 / 3 强
    pub member: u8, // 0 无 / 1 月卡 / 2 月卡+首充
    pub active: bool,
    pub next_tick: u64,
    pub merit: u32,
    pub guild_intent: i32,
    pub director: bool,
    pub grudge: Vec<(String, u64)>,
    pub last_bonus: u64,
    /// 上次发布联盟指令 / 上次改公会关系的时间（节流用）。
    pub last_order: u64,
    pub last_relation: u64,
    /// 上次 PvP 出手时间（5 分钟节流）。
    pub last_attack: u64,
    /// 上次成长动作（抽卡/占地/练级/建造）时间，控制发育节奏。
    pub last_growth: u64,
    /// 是否「夜猫子」（晚上活跃、白天休息的个例）。旧存档无此列时默认 false。
    pub owl: bool,
    /// 充值档位钻石是否已发放（旧存档升级后补发一次，不重复发）。
    pub recharged: bool,
    /// 在途行军：`(目标 wid, 到期 unix 秒, army_id)`。登记后客户端画行军线
    /// （2008 packet[4]），到期才真正结算占地；存 ai_state.txt 第 18 列，
    /// 重启后继续，避免「AI 的地突然多一块、看不到打地过程」。
    pub march: Option<(i32, u64, i32)>,
    /// 返程行军：`(刚打下的 wid, 到期 unix 秒, army_id)`。去程到期结算后登记，
    /// 客户端画 state=4 的返程箭头；到期即清空。存 ai_state.txt 第 19 列。
    pub ret: Option<(i32, u64, i32)>,
    /// 是否「托管中的真实账号」（玩家在自己设置里开启 AI 后标记）。
    /// 这类账号与 ai_ 存档号一样被 tick 驱动，但玩家仍可操作（共存）。
    /// 存 ai_state.txt 第 20 列；启动时由 data/ai_host.txt 合并。
    pub host: bool,
}

pub(crate) fn load_states(data_dir: &str, night_ratio: u32, seed: u64) -> Vec<AiState> {
    let mut out = Vec::new();
    let Ok(text) = std::fs::read_to_string(state_path(data_dir)) else {
        return out;
    };
    for line in text.lines() {
        // 兼容被 PowerShell 写过 BOM 的文件：行首的 \u{feff} 会让
        // starts_with('#') 失效，表头就会被当成一条 ai 状态。
        let line = line.trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 4 || !f[0].starts_with("ai_") {
            continue;
        }
        // 同一账号只保留最后一条（文件被手工/脚本重复写过时会出现多行）。
        if let Some(pos) = out.iter().position(|s: &AiState| s.account == f[0]) {
            out.remove(pos);
        }
        out.push(AiState {
            account: f[0].to_string(),
            uid: f[1].parse().unwrap_or(0),
            tier: f[2].parse().unwrap_or(2),
            member: f[3].parse().unwrap_or(0),
            active: f.get(4).map(|v| *v == "1").unwrap_or(true),
            next_tick: f.get(5).and_then(|v| v.parse().ok()).unwrap_or(0),
            merit: f.get(6).and_then(|v| v.parse().ok()).unwrap_or(0),
            guild_intent: f.get(7).and_then(|v| v.parse().ok()).unwrap_or(0),
            director: f.get(8).map(|v| *v == "1").unwrap_or(false),
            grudge: f
                .get(9)
                .map(|v| {
                    v.split('|')
                        .filter_map(|p| {
                            let (a, t) = p.split_once('@')?;
                            Some((a.to_string(), t.parse().ok()?))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            last_bonus: f.get(10).and_then(|v| v.parse().ok()).unwrap_or(0),
            last_order: f.get(11).and_then(|v| v.parse().ok()).unwrap_or(0),
            last_relation: f.get(12).and_then(|v| v.parse().ok()).unwrap_or(0),
            last_attack: f.get(13).and_then(|v| v.parse().ok()).unwrap_or(0),
            last_growth: f.get(14).and_then(|v| v.parse().ok()).unwrap_or(0),
            // 旧档（无 owl 列）按账号序号 + seed 稳定抽取，与 spawn_one 同一公式。
            owl: if f.len() < 16 {
                let idx = f[0]
                    .trim_start_matches("ai_")
                    .parse::<u32>()
                    .unwrap_or(1)
                    .saturating_sub(1);
                (idx * 13 + seed as u32) % 100 < night_ratio
            } else {
                f.get(15).map(|v| *v == "1").unwrap_or(false)
            },
            recharged: f.get(16).map(|v| *v == "1").unwrap_or(false),
            // 第 18 列 `wid@due@army_id`；旧档没有该列时为 None。
            march: f.get(17).and_then(|v| {
                let mut it = v.split('@');
                let wid = it.next()?.parse().ok()?;
                let due = it.next()?.parse().ok()?;
                let army_id = it.next()?.parse().ok()?;
                Some((wid, due, army_id))
            }),
            // 第 19 列 `wid@due@army_id`；旧档没有该列时为 None。
            ret: f.get(18).and_then(|v| {
                let mut it = v.split('@');
                let wid = it.next()?.parse().ok()?;
                let due = it.next()?.parse().ok()?;
                let army_id = it.next()?.parse().ok()?;
                Some((wid, due, army_id))
            }),
            host: f.get(19).map(|v| *v == "1").unwrap_or(false),
        });
    }
    // 托管名单合并：真实账号不在 ai_state.txt 里，按 data/ai_host.txt 补一条
    // host 状态；已在 states 里的（例如把某个 ai_ 号也加入托管）只改标记。
    let hosts = read_host_list(data_dir);
    let now = logic::unix_now();
    for acc in hosts {
        if let Some(s) = out.iter_mut().find(|s| s.account == acc) {
            s.host = true;
            s.active = true;
        } else {
            let uid = uid_of(data_dir, &acc);
            out.push(AiState {
                account: acc,
                uid,
                tier: 2,
                member: 0,
                active: true,
                next_tick: now + 3,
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
                recharged: true,
                march: None,
                ret: None,
                host: true,
            });
        }
    }
    out
}

pub(crate) fn save_states(data_dir: &str, states: &[AiState]) {
    let mut out = String::from(
        "# account\tuid\ttier\tmember\tactive\tnext_tick\tmerit\tguild_intent\tdirector\tgrudge\tlast_bonus\tlast_order\tlast_relation\tlast_attack\tlast_growth\towl\trecharged\tmarch\tret\thost\n",
    );
    for s in states {
        let grudge = s
            .grudge
            .iter()
            .map(|(a, t)| format!("{a}@{t}"))
            .collect::<Vec<_>>()
            .join("|");
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            s.account,
            s.uid,
            s.tier,
            s.member,
            if s.active { 1 } else { 0 },
            s.next_tick,
            s.merit,
            s.guild_intent,
            if s.director { 1 } else { 0 },
            grudge,
            s.last_bonus,
            s.last_order,
            s.last_relation,
            s.last_attack,
            s.last_growth,
            if s.owl { 1 } else { 0 },
            if s.recharged { 1 } else { 0 },
            s.march
                .map(|(w, d, a)| format!("{w}@{d}@{a}"))
                .unwrap_or_default(),
            s.ret
                .map(|(w, d, a)| format!("{w}@{d}@{a}"))
                .unwrap_or_default(),
            if s.host { 1 } else { 0 },
        ));
    }
    let _ = std::fs::write(state_path(data_dir), out);
}

// ---------------------------------------------------------------------------
// 句柄注册表（后台 API 用）
// ---------------------------------------------------------------------------

pub struct AiHandle {
    pub instance: u32,
    pub cfg: Arc<Config>,
    pub shared: Arc<Shared>,
    pub plan: Mutex<Plan>,
    pub states: Mutex<Vec<AiState>>,
}

pub(crate) static HANDLES: OnceLock<Mutex<HashMap<u32, Arc<AiHandle>>>> = OnceLock::new();

pub(crate) fn handles() -> &'static Mutex<HashMap<u32, Arc<AiHandle>>> {
    HANDLES.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn handle_of(instance: u32) -> Option<Arc<AiHandle>> {
    handles()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&instance)
        .cloned()
}

// ---------------------------------------------------------------------------
// 托管开关（玩家在自己账号的设置里开启「AI 托管」）
// ---------------------------------------------------------------------------

/// 开启/关闭某个真实账号的 AI 托管。AI 与玩家共存：托管后 tick 会像驱动
/// ai_ 号一样驱动该账号（打地/抽卡/扫荡/建造），玩家仍然可以正常操作。
/// 返回 false 表示 AI 线程未就绪（服务启动早期）。
pub fn set_host(cfg: &Config, account: &str, on: bool) -> bool {
    let Some(handle) = handle_of(cfg.instance_id) else {
        return false;
    };
    let dir = handle.cfg.data_dir.clone();
    let now = logic::unix_now();
    // 关闭托管时把 AI 在途行军交接给玩家自己的存档：AI 线程随即停下，
    // 若不落进 user.marches，这支队伍到 due 就会凭空消失（没有结算、
    // 没有返程）。交接后走连接线程正常的 march_tick：到期打地、返程。
    let mut carried: Vec<(i32, u64, i32, u8)> = Vec::new(); // (wid, due, army_id, phase)
    {
        let mut states = handle.states.lock().unwrap_or_else(|e| e.into_inner());
        if on {
            if let Some(s) = states.iter_mut().find(|s| s.account == account) {
                s.host = true;
                s.active = true;
                // 立即响应，不等下一个自然 tick。
                if s.next_tick > now + 3 {
                    s.next_tick = now + 3;
                }
            } else {
                states.push(AiState {
                    account: account.to_string(),
                    uid: uid_of(&dir, account),
                    tier: 2,
                    member: 0,
                    active: true,
                    next_tick: now + 3,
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
                    recharged: true,
                    march: None,
                    ret: None,
                    host: true,
                });
            }
        } else if let Some(s) = states.iter_mut().find(|s| s.account == account) {
            s.host = false;
            // 在途的去程/返程都交接；已过期的不再交接（本来就该消失了）。
            if let Some((wid, due, army_id)) = s.march.filter(|(_, d, _)| *d > now) {
                carried.push((wid, due, army_id, 0));
            }
            if let Some((wid, due, army_id)) = s.ret.filter(|(_, d, _)| *d > now) {
                carried.push((wid, due, army_id, 1));
            }
            s.march = None;
            s.ret = None;
            // ai_ 存档号被误加入托管时，关掉托管不该把它从 AI 序列里删掉；
            // 真实账号则停用（state 保留，便于再次开启）。
            if s.account.starts_with("ai_") {
                s.active = true;
            } else {
                s.active = false;
            }
        }
        save_states(&dir, &states);
    }
    if on {
        // 重新开启托管：清掉上次关闭时可能残留在 Shared 里的交接条目，
        // 否则会把旧的 AI 队伍又注入玩家自己的行军清单。
        handle.shared.set_pending_marches(account, Vec::new());
    }
    if !on {
        if !carried.is_empty() {
            let mut user = logic::UserCtx::new();
            user.load(account, &dir, &handle.cfg);
            let mut handoff: Vec<logic::MarchState> = Vec::new();
            for (wid, due, army_id, phase) in carried {
                let Some(slot) = (1..=5).find(|s| !user.marches.iter().any(|m| m.slot == *s)) else {
                    break;
                };
                let m = logic::MarchState { wid, army_id, slot, phase, due };
                user.marches.push(m);
                handoff.push(m);
            }
            logic::sync_field_armies(&handle.shared, account, &user);
            user.save(&dir);
            // 关键：交接条目要交给连接线程，在它 reload 之后合并回自己的
            // user.marches。只写进 AI 线程的 UserCtx 会被 request_reload
            // 触发的 reload_from_disk 清空，队伍照样凭空消失。
            handle.shared.set_pending_marches(account, handoff);
            handle.shared.request_reload(account);
            log_line(&format!(
                "[ai] host OFF {account}: carried in-flight march(es) into player save (marches={})",
                user.marches.len()
            ));
        }
        // 交接后不再从 Shared 合并托管行军，免得同一支队伍画成两路。
        handle.shared.set_host_marches(account, Vec::new());
    }
    let mut list = read_host_list(&dir);
    if on {
        if !list.iter().any(|a| a == account) {
            list.push(account.to_string());
        }
    } else {
        list.retain(|a| a != account);
        // 关闭托管后 AI 不再 tick、不再续期，但在途的这支队伍要保留显示到
        // 自然到期：立刻清空 Shared 会让客户端上的部队凭空消失。过期条目
        // 由 march_occs / field_army_rows 过滤（推过一次就不再画）。
    }
    write_host_list(&dir, &list);
    // 开启/关闭都要立刻推一次 90005：开启时客户端马上出现 AI 队伍；
    // 关闭时把当前在途状态再推一次（不清空），让队伍显示到自然到期，
    // 而不是立刻凭空消失。
    handle.shared.mark_host_dirty(account);
    log_line(&format!(
        "[ai] host {} -> {} (list={})",
        account,
        if on { "ON" } else { "OFF" },
        list.len()
    ));
    true
}

/// 当前托管名单（给后台/登录推送用）。
pub fn host_list(cfg: &Config) -> Vec<String> {
    read_host_list(&cfg.data_dir)
}

/// 某账号是否处于托管中。
pub fn is_hosting(cfg: &Config, account: &str) -> bool {
    read_host_list(&cfg.data_dir)
        .iter()
        .any(|a| a == account)
}

// ---------------------------------------------------------------------------
// 启动
// ---------------------------------------------------------------------------

pub fn start(cfg: Arc<Config>, shared: Arc<Shared>, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    let plan = Plan::load(&cfg.data_dir);
    let handle = Arc::new(AiHandle {
        instance: cfg.instance_id,
        cfg: cfg.clone(),
        shared,
        plan: Mutex::new(plan.clone()),
        states: Mutex::new(load_states(&cfg.data_dir, plan.night_ratio, plan.seed)),
    });
    handles()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(cfg.instance_id, handle.clone());

    if plan.enabled {
        reconcile(&handle);
    } else {
        log_line(&format!(
            "[srv#{}] ai disabled (data/ai_plan.txt enabled=0)",
            cfg.instance_id
        ));
    }

    std::thread::spawn(move || run(handle, stop))
}

pub(crate) fn run(handle: Arc<AiHandle>, stop: Arc<AtomicBool>) {
    let dir = handle.cfg.data_dir.clone();
    log_line(&format!(
        "[srv#{}] ai tick started (data={dir})",
        handle.instance
    ));
    while !stop.load(Ordering::Relaxed) {
        let now = logic::unix_now();
        let due: Vec<String> = {
            let st = handle.states.lock().unwrap_or_else(|e| e.into_inner());
            st.iter()
                .filter(|s| s.active && s.next_tick <= now)
                .take(25)
                .map(|s| s.account.clone())
                .collect()
        };
        for account in due {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            act(&handle, &account);
        }
        // AI 成员的周期性公会捐献：没人手动捐时经验条也在涨。
        maybe_union_donate(&handle, now);
        // 作战结束/取消后把 AI 留在圈外的要塞拆掉：要塞只是打地/攻城的中转点，
        // 任务收尾后它既没用又占地图（「AI 到处乱建要塞」多半是这些遗留塞）。
        maybe_cleanup_forts(&handle, now);
        std::thread::sleep(Duration::from_millis(400));
    }
    // 正常停止：把最后的状态落盘。
    let st = handle.states.lock().unwrap_or_else(|e| e.into_inner());
    save_states(&dir, &st);
    log_line(&format!(
        "[srv#{}] ai tick stopped",
        handle.instance
    ));
}

