//! 连接会话：一条 TCP 连接的读循环、到期结算、发包与日志。
//!
//! `handle_conn` 是唯一入口，`march_tick` 是它每轮调用的到期结算；
//! `send`/`log_packet`/`send_attr_refresh` 只做「把包丢出去」，
//! 不决定内容——内容由 `exec::reply` 渲染。
//!
//! 从 `logic/mod.rs` 整块搬出（S18）。`bind_game`/`serve`/`dispatch`/`reply`
//! 的转发别名也留在这里，`mod.rs` 再 `pub(crate) use conn::*;` 喊回来。

use super::*;

// 网关层已迁到 `crate::gateway::tcp`；这两个别名保留给存量调用方。
pub use crate::gateway::tcp::{bind as bind_game, serve};

/// 一条游戏 TCP 连接的会话守卫，已迁到 `crate::session::Session`；
/// 这里只保留旧名字，避免改动连接主循环里的所有引用。
use crate::session::Session as ConnStat;

/// 出征的到期结算。由 handle 主循环每轮调用，取代原先在 dispatch 里
/// `std::thread::sleep(8s)` ×2 的阻塞写法：那时整条连接的读循环停摆 16 秒，
/// 客户端 1.25s 一次的 cmd 10 战报轮询全部超时，界面弹「网络不给力」，
/// 玩家感知就是「队伍出征卡死」。
///   phase 0 到期：逐卡战斗结算 + 推 2008 占领视图 / 战报行 / 返程 AttrArmy
///   phase 1 到期：军队标消失、部队回城待命
/// 多支队伍按 slot 并存，同一 tick 内所有到期项一起结算，最后统一推一次带
/// 全部在途队伍 occ 的 attr 刷新；若逐队各推一次，后一次会把前一支队伍的
/// AttrArmy 行清成 state=0，行军路线就画不出来。
fn march_tick(s: &mut TcpStream, peer: &SocketAddr, cfg: &Config, shared: &Shared, user: &mut UserCtx) {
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
        // 目标是他人领地：PvP 结算（双方扣兵、各落一条战报，胜者易主）。
        if let Some((def_acc, _)) =
            land_owner(&cfg.data_dir, wid).filter(|(acc, _)| acc != &user.account)
        {
            let mut defender = UserCtx::new();
            defender.load(&def_acc, &cfg.data_dir, cfg);
            let won = pvp_attack(cfg, user, &mut defender, wid, now);
            if user.account.starts_with("ai_") {
                crate::game::ai::add_merit(cfg, &user.account, if won { 20 } else { 5 });
            }
            if defender.account.starts_with("ai_") {
                crate::game::ai::note_attacked(cfg, &defender.account, &user.account);
            }
            shared.request_reload(&defender.account);
            log_line(&format!(
                "[{peer}] pvp attack wid={wid} vs {def_acc} won={won}"
            ));
            let _ = send_attr_refresh(s, peer, shared, user);
            let _ = push_world_view(s, peer, user, cfg, shared);
            broadcast_world(cfg, shared, user.region);
            user.marches[idx] = MarchState {
                wid,
                army_id,
                slot,
                phase: 1,
                due: now + MARCH_SECONDS,
            };
            continue;
        }
        // 攻打 NPC 城池：与野地不同的结算（一次出征逐波连打，每波 = 城防 1 队
        // + 主力 1 队；主力全灭后才扣城池耐久，归属按伤害最高公会），走 world
        // 模块，不经过 land 守军表。
        if crate::game::world::is_city(wid) {
            let mut next_id = user.battles.iter().map(|b| b.battle_id).max().unwrap_or(0) + 1;
            if let Some((recs, captured, hp)) =
                crate::game::world::attack_city(&cfg.data_dir, user, wid, now)
            {
                // 一次出征逐波连打，每波一条战报（城防→主力→下一波）。
                for mut rec in recs {
                    rec.battle_id = next_id;
                    next_id += 1;
                    log_line(&format!(
                        "[{peer}] city battle wid={wid} battleId={} won={} captured={captured} hp={hp}",
                        rec.battle_id, rec.won
                    ));
                    append_battle(&cfg.data_dir, &user.account, &rec);
                    user.battles.push(rec);
                }
                user.save(&cfg.data_dir);
                if captured {
                    crate::game::guild::bump_city_count(&cfg.data_dir, user.guild_id, 1);
                    log_line(&format!(
                        "[{peer}] NPC city {wid} captured by guild #{}",
                        user.guild_id
                    ));
                }
            }
            let _ = push_world_view(s, peer, user, cfg, shared);
            let rows = crate::game::world::owned_rows_json(&cfg.data_dir, user.region, user.guild_id.max(0));
            if !rows.is_empty() {
                let packet = format!("[{}]", rows.trim_start_matches(','));
                let gp = JsonCmd { cmd_id: 90005, json: packet.into_bytes(), pb: Vec::new() };
                let _ = send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)));
            }
            user.marches[idx] = MarchState {
                wid,
                army_id,
                slot,
                phase: 1,
                due: now + MARCH_SECONDS,
            };
            continue;
        }
        // 到达 → 打完仗：真实逐卡结算并落战斗快照（data/battles.txt）。
        // 多军地块（Lv6-9 按客户端 DB_army_count 部署 2 支守军军队，即地块
        // 详情「守军强度 Lv.X x2」承诺的军数）逐波各打一场、各出一条战报；
        // 攻方带伤进入下一波。战报列表/详情全部从快照生成：battleId 递增
        // （重复攻打同一地块也新增战报）、每卡兵力是本卡真实带兵量（不是
        // 全军总兵）、伤兵与战果成比例；武将按快照写回兵力/伤兵，参战一律
        // 标重伤（hurt_end），兵力保底 level*100。
        let waves = crate::game::land::land_def(wid).garrison_armies.len().max(1);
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
    let _ = send_attr_refresh(s, peer, shared, user);
    sync_field_armies(shared, &user.account, user);
}

pub(crate) fn handle_conn(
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
    let mut stat = ConnStat::new(shared.clone());
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(stat.opened);
        }
        // 跨线程投递（HTTP 支付发货）：先按磁盘重载，避免内存里的旧钻石
        // 被后续心跳推送覆盖掉刚入账的数值。
        // 跨线程改动（被 PvP 抢地/改档/支付）后，先按磁盘重载，避免本连接
        // 内存里的旧状态在下一次存盘时把对方的改动覆盖回去。
        if !user.account.is_empty() && shared.take_reload(&user.account) {
            if reload_from_disk(&mut user, &cfg) {
                log_line(&format!("[{peer}] reloaded from disk (cross-thread change)"));
            }
        }
        // 关闭托管时交接的在途行军：必须在 reload 之后合并，否则
        // reload_from_disk 会把它清掉。合并后立刻推一次 90005，玩家
        // 才能看到这支队伍继续跑，而不是凭空消失。
        if !user.account.is_empty() {
            if let Some(list) = shared.take_pending_marches(&user.account) {
                let mut added = 0;
                for mut m in list {
                    if user.marches.iter().any(|x| x.army_id == m.army_id) {
                        continue;
                    }
                    let Some(slot) = (1..=5).find(|s| !user.marches.iter().any(|x| x.slot == *s))
                    else {
                        break;
                    };
                    m.slot = slot;
                    user.marches.push(m);
                    added += 1;
                }
                if added > 0 {
                    log_line(&format!(
                        "[{peer}] host handoff: {added} march(es) merged into player save"
                    ));
                    let _ = send_attr_refresh(&mut s, &peer, &shared, &mut user);
                }
            }
        }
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
        march_tick(&mut s, &peer, &cfg, &shared, &mut user);
        // 托管行军变化：AI 线程只写 Shared.host_marches，这里取走标记并立刻
        // 补推一次 90005，被托管的账号不用等下一次心跳（最长 30s）才看到
        // AI 队伍跑动。read 每 500ms 超时一次，所以延迟最多 0.5s。
        if stat.game && !user.account.is_empty() && shared.take_host_dirty(&user.account) {
            let _ = send_attr_refresh(&mut s, &peer, &shared, &mut user);
        }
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
                    let _ = send_attr_refresh(&mut s, &peer, &shared, &mut user);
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
            dispatch(&mut s, &peer, &cfg, &shared, &mut user, &mut stat, pkt)?;
            if !user.account.is_empty() {
                stat.mark_online(&user.account, user.region);
            }
        }
    }
}

// 命令分发表已迁到 `crate::exec::dispatch`（原子执行层）。
use crate::exec::dispatch::dispatch;

// 回复组装（2008 世界视图 / 90005 表行 / 登录包）已迁到 `crate::exec::reply`。
pub(crate) use crate::exec::reply::*;
/// 该行军的在途时长：AI 托管的队伍（army_id = uid + 900000）按
/// AI_MARCH_SECONDS（60s）计，真人按 MARCH_SECONDS（8s）。混用会让
/// 交接/托管的 AI 队伍前 52s 的行军窗口落空，客户端画不出出门的那条线。
pub(crate) fn march_dur(user: &UserCtx, m: &MarchState) -> u64 {
    if m.army_id == 900_000 + user.user_id as i32 {
        AI_MARCH_SECONDS
    } else {
        MARCH_SECONDS
    }
}

/// 把 user.marches 同步到 Shared.field_armies（2008 packet[4] 的数据源）。
/// 所有改变 user.marches 的地方都要调用，否则别人的行军线会残留或缺失。
pub fn sync_field_armies(shared: &Shared, account: &str, user: &UserCtx) {
    shared.set_field_armies(account, field_armies_of(user));
}

/// 当前所有在途队伍的 AttrArmy 覆盖。两阶段的 begin 都可由
/// `due - MARCH_SECONDS` 反推（phase0 due = 出发时刻 + MARCH_SECONDS，
/// phase1 due = 到达时刻 + MARCH_SECONDS）；方向恒为 from=主城 / to=地块，
/// 由客户端按 armyState 自行翻转 returning 的箭头。
pub(crate) fn march_occs(user: &UserCtx, host: &[MarchState], now: u64) -> Vec<pb::ArmyOcc> {
    let home = user.city_wid();
    let mut v: Vec<pb::ArmyOcc> = user
        .marches
        .iter()
        .map(|m| pb::ArmyOcc {
            slot: m.slot,
            state: if m.phase == 0 { 1 } else { 4 },
            from_wid: home,
            target_wid: m.wid,
            begin: m.due.saturating_sub(march_dur(user, m)) as u32,
            end: m.due as u32,
        })
        .collect();
    // AI 托管的在途行军：连接线程的 user.marches 里没有它（AI 在另一个
    // 线程的 UserCtx 上跑），只能从 Shared 合并，否则被托管的账号在自己的
    // 地图上永远看不到 AI 队伍跑动。槽位已被真人行军占用时跳过，避免互相覆盖。
    // begin 用 AI_MARCH_SECONDS（不是 MARCH_SECONDS）：AI 的 due 是按 60s
    // 算的，用 8s 反推会让前 52s 的行军窗口落空，客户端只剩最后 8s 才画线，
    // 表现为「只见返程回家、不见出门」。
    for m in host {
        // 过期的不再推：关闭托管后 AI 不再续期，客户端上的队伍会随到期消失。
        if m.due <= now {
            continue;
        }
        if v.iter().any(|o| o.slot == m.slot) {
            continue;
        }
        v.push(pb::ArmyOcc {
            slot: m.slot,
            state: if m.phase == 0 { 1 } else { 4 },
            from_wid: home,
            target_wid: m.wid,
            begin: m.due.saturating_sub(AI_MARCH_SECONDS) as u32,
            end: m.due as u32,
        });
    }
    v
}

/// 组一条 90005 属性刷新包（json 头 + pb 属性表）。游戏连接线程与 HTTP
/// 支付线程共用：后者把包排进 Shared 队列，前者取出来写给客户端。
pub fn attr_refresh_packet(
    user: &UserCtx,
    host: &[MarchState],
    removed_heroes: &[i32],
    removed_skills: &[i32],
) -> Packet {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0);
    let occs = march_occs(user, host, now as u64);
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
    let host = shared.host_marches(account);
    PurchaseOutcome::Delivered(attr_refresh_packet(&u, &host, &[], &[]))
}

/// 一次 90005 attr 刷新。行军覆盖不再由调用方传，而是由 user.marches 自动
/// 生成：征兵完成、重伤到期、后台改档等任意一次刷新都会推全部 5 行
/// AttrArmy，若只带一个 occ 就会把其它队伍的 armyState 清成 0。
pub(crate) fn send_attr_refresh(
    s: &mut TcpStream,
    peer: &SocketAddr,
    shared: &Shared,
    user: &mut UserCtx,
) -> std::io::Result<()> {
    let rm_heroes = std::mem::take(&mut user.remove_heroes);
    let rm_skills = std::mem::take(&mut user.remove_skills);
    let host = shared.host_marches(&user.account);
    let refresh = attr_refresh_packet(user, &host, &rm_heroes, &rm_skills);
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

pub(crate) fn snapshot_of(u: &UserCtx) -> CharSnapshot {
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
pub(crate) fn reload_from_disk(u: &mut UserCtx, cfg: &Config) -> bool {
    let before = snapshot_of(u);
    let account = u.account.clone();
    u.load(&account, &cfg.data_dir, cfg);
    u.has_char && before != snapshot_of(u)
}

pub(crate) fn send(s: &mut TcpStream, peer: &SocketAddr, pkt: Packet) -> std::io::Result<()> {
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
pub(crate) fn lc_ret_char_login(cfg: &Config, user: &UserCtx) -> Packet {
    let mut b = Vec::new();
    wire::put_u32(&mut b, 0); // result
    wire::put_u32(&mut b, cfg.advertise_port as u32);
    wire::put_fixed_str(&mut b, &cfg.advertise_host, 50);
    wire::put_u32(&mut b, 0); // user key
    b.extend_from_slice(&(user.user_id as u64).to_le_bytes());
    Packet::new(wire::LC_RET_CHAR_LOGIN, b)
}

pub(crate) fn log_packet(peer: &SocketAddr, pkt: &Packet) {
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

// cmd 301 (CARD_RECRUIT) 抽卡：从**全部** DB_hero 里按品质权重随机，
// 不再只转固定几张。权重取自客户端 DB_card_extract（801 高级池）：
//   quality_prob   = "40,200;30,1300;20,8500;"  → 4星 200 / 3星 1300 / 2星 8500
//   quality_appear = "5,30;"                    → 5星额外权重 30
// 合计 10030：2星 ≈ 84.7%、3星 ≈ 13.0%、4星 ≈ 2.0%、5星 ≈ 0.3%。
// 品质 0/1 的卡是未开放/素材卡（DB_hero 里 0/1 品质共 117 张），不进卡池。
// 每个武将自带 skill_init 作为 1 级初始技能（DB_hero.skill_init），
// heroType 直接取 DB_hero.hero_type（客户端展示兵种）。
