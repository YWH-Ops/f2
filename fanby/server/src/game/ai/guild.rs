//! AI 的公会行为：自建公会、申请人会、授职、定敌友、按令攻打与捐献。
//!
//! 这些规则要和玩家侧 `game/guild.rs` 的权限/编号语义保持一致，
//! 改这里前先看 `perm::roles`，别让 AI 干出玩家干不了的事。

use super::*;

// ---------------------------------------------------------------------------
// 公会、官员、敌对关系与联盟指令
// ---------------------------------------------------------------------------

pub(crate) const AI_GUILD_NAMES: [&str; 8] = [
    "烈焰盟", "苍龙会", "玄武堂", "逐日盟", "天罡阁", "山河社", "铁骑营", "流云阁",
];

/// 解析联盟指令（公告 / 频道 8 / 系统邮件都走同一套格式，人类也能照着写）：
///   [AI指令] v1
///   type=attack_city|march|defend
///   target=wid 或 x,y
///   time=+600 或 unix
/// 同时容忍中文写法：「目标 12345」「打城/攻城」「+10 分钟」。
pub fn parse_directive(text: &str) -> Option<(String, i32, u64)> {
    let low = text.to_lowercase();
    if !(text.contains("[AI指令]")
        || low.contains("type=")
        || text.contains("目标")
        || text.contains("打城")
        || text.contains("攻城"))
    {
        return None;
    }
    let kind = if low.contains("attack_city") || text.contains("打城") || text.contains("攻城") {
        "attack_city"
    } else if low.contains("defend") || text.contains("驻守") || text.contains("防守") {
        "defend"
    } else {
        "march"
    };
    // target
    let mut wid = 0i32;
    for key in ["target=", "target:", "目标=", "目标:", "目标"] {
        if let Some(i) = low.find(key) {
            let tail = &text[i + key.len()..];
            let digits: String = tail
                .trim_start_matches([' ', '=', ':', '：'])
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == ',')
                .collect();
            if digits.contains(',') {
                let mut it = digits.split(',');
                if let (Some(x), Some(y)) = (it.next(), it.next()) {
                    if let (Ok(x), Ok(y)) = (x.parse::<i32>(), y.parse::<i32>()) {
                        wid = x * 10000 + y;
                    }
                }
            } else if let Ok(w) = digits.parse::<i32>() {
                wid = w;
            }
            if wid > 0 {
                break;
            }
        }
    }
    if wid <= 0 {
        return None;
    }
    // time
    let mut due = 0u64;
    for key in ["time=", "时间=", "时间:"] {
        if let Some(i) = low.find(key) {
            let tail = &text[i + key.len()..];
            let t: String = tail
                .trim_start_matches([' ', '='])
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '+')
                .collect();
            if let Some(v) = t.strip_prefix('+') {
                if let Ok(n) = v.parse::<u64>() {
                    due = logic::unix_now() + n;
                }
            } else if let Ok(v) = t.parse::<u64>() {
                due = v;
            }
            break;
        }
    }
    Some((kind.to_string(), wid, due))
}

/// AI 武勋增加（PvP 胜负都记，赢得多）。
pub fn add_merit(cfg: &Config, account: &str, delta: u32) {
    let Some(h) = handle_of(cfg.instance_id) else {
        return;
    };
    let mut states = h.states.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = states.iter_mut().find(|s| s.account == account) {
        s.merit = s.merit.saturating_add(delta);
        save_states(&cfg.data_dir, &states);
    }
}

/// AI 被玩家攻击：记 24 小时仇怨，下一轮行动会尝试反击。
pub fn note_attacked(cfg: &Config, victim: &str, attacker: &str) {
    let Some(h) = handle_of(cfg.instance_id) else {
        return;
    };
    let now = logic::unix_now();
    let mut states = h.states.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = states.iter_mut().find(|s| s.account == victim) {
        s.grudge.retain(|(a, t)| *t > now && a != attacker);
        s.grudge.push((attacker.to_string(), now + 86_400));
        save_states(&cfg.data_dir, &states);
        log_line(&format!("[ai] {victim} remembers attack from {attacker}"));
    }
}

/// 有仇怨或公会敌对时，挑一个敌方领地开战。返回行动说明。
pub(crate) fn try_attack_enemy(
    handle: &Arc<AiHandle>,
    user: &mut UserCtx,
    st: &mut AiState,
    now: u64,
    area: Option<(i32, i32, i32)>,
) -> Option<String> {
    let dir = handle.cfg.data_dir.clone();
    if user.guild_id <= 0 {
        return None;
    }
    st.grudge.retain(|(_, t)| *t > now);
    let mut targets: Vec<String> = st.grudge.iter().map(|(a, _)| a.clone()).collect();
    if targets.is_empty() {
        for g in crate::game::guild::all_guilds(&dir) {
            if g.id == user.guild_id {
                continue;
            }
            if crate::game::guild::hostile_between(&dir, user.guild_id, g.id) {
                targets.extend(crate::game::guild::member_accounts(&dir, g.id));
            }
        }
    }
    targets.retain(|a| a != &user.account);
    for acc in targets {
        // 同会成员不打（敌对表理论上不会包含自己人，这里兜底）。
        if crate::game::guild::guild_id_of(&dir, &acc) == user.guild_id {
            continue;
        }
        let mut def = UserCtx::new();
        def.load(&acc, &dir, &handle.cfg);
        if !def.has_char {
            st.grudge.retain(|(a, _)| a != &acc);
            continue;
        }
        let lands: Vec<i32> = def
            .lands
            .iter()
            .map(|(w, _, _)| *w)
            .filter(|wid| match area {
                Some((ax, ay, r)) => {
                    ((*wid / 10000 - ax).abs() <= r) && ((*wid % 10000 - ay).abs() <= r)
                }
                None => true,
            })
            .collect();
        for wid in lands {
            if crate::game::world::is_city(wid) {
                continue;
            }
            let won = logic::pvp_attack(&handle.cfg, user, &mut def, wid, now);
            handle.shared.request_reload(&acc);
            st.merit = st.merit.saturating_add(if won { 20 } else { 5 });
            st.grudge.retain(|(a, _)| a != &acc);
            log_line(&format!(
                "[ai] {} attacked {}'s land {wid} won={won}",
                user.account, acc
            ));
            return Some(format!("pvp#{acc}:{wid}:{won}"));
        }
        st.grudge.retain(|(a, _)| a != &acc);
    }
    None
}

pub(crate) fn guild_tick(
    handle: &Arc<AiHandle>,
    user: &mut UserCtx,
    st: &mut AiState,
    plan: &Plan,
    now: u64,
) -> (String, bool) {
    let dir = handle.cfg.data_dir.clone();

    // 1) 没有公会：强 AI 建会，其余入会。
    if user.guild_id <= 0 {
        if plan.auto_guild && st.tier == 3 && try_create_ai_guild(handle, user) {
            return (format!("guild_create#{}", user.guild_id), false);
        }
        if try_join_guild(handle, user) {
            st.last_order = 0;
            return (format!("guild_join#{}", user.guild_id), false);
        }
        return ("no_guild".into(), false);
    }

    let gid = user.guild_id;
    // 统一推进任务状态：时限、要塞/队伍进度、目标归属都由同一口径计算。
    crate::flow::guild_operation::refresh_throttled(&dir, now);
    crate::game::guild::sync_member(
        &dir,
        gid,
        user.user_id,
        user.forces_power() as u32,
        st.merit,
    );

    let me = crate::game::guild::member_of(&dir, gid, user.user_id);
    // 作战任务（含围城要塞的施工单）由会长或副会长下：本服会长是真人，
    // AI 里最高职位是副会长，所以副会长要能自己发起作战，否则打完一仗
    // 就没有新的围城要塞可建（用户看到的就是「围城的塞全没了」）。
    let is_leader = me.map(|m| m.position == 1 || m.position == 2).unwrap_or(false);

    // AI 盟管的作战任务：与人类共用 guild_operation 数据，默认 dry-run 只记日志。
    let ai_cfg = crate::flow::guild_operation_ai::config(&dir);
    if is_leader
        && crate::flow::guild_operation_ai::allowed(&ai_cfg, gid)
        && now >= st.last_order + 600
        && crate::flow::guild_operation_ai::active(&dir, gid).len() < ai_cfg.max_active
    {
        if let Some(mut op) = crate::flow::guild_operation_ai::plan(&dir, user, now) {
            if ai_cfg.dry_run {
                log_line(&format!(
                    "[ai] dry-run operation gid={gid} kind={} target={} attack={}..{}",
                    op.kind_name(),
                    op.targets.first().copied().unwrap_or(0),
                    op.attack_start,
                    op.attack_end
                ));
                st.last_order = now;
            } else {
                match crate::game::guild_mark::add(
                    &dir,
                    gid,
                    user.user_id,
                    &user.name,
                    1,
                    op.anchor_wid,
                    "AI 作战任务",
                    &op.summary(),
                    now,
                ) {
                    Ok(m) => {
                        op.mark_id = m.id;
                        match crate::flow::guild_operation::create(&dir, op, now) {
                            Ok(o) => {
                                let payload = format!(
                                    "[{}]",
                                    crate::game::guild_mark::row_json_with_op(&dir, &m)
                                );
                                crate::logic::push_to_guild(
                                    &handle.cfg,
                                    &handle.shared,
                                    gid,
                                    2121,
                                    &payload,
                                );
                                for mem in crate::game::guild::members_of(&dir, gid) {
                                    crate::game::guild_mark::set_new(&dir, mem.uid, 1);
                                    crate::logic::push_union_attr(
                                        &handle.cfg,
                                        &handle.shared,
                                        &dir,
                                        mem.uid,
                                        gid,
                                    );
                                }
                                st.last_order = now;
                                log_line(&format!(
                                    "[ai] published operation #{} gid={gid} target={}",
                                    o.id,
                                    o.targets.first().copied().unwrap_or(0)
                                ));
                            }
                            Err(e) => {
                                let _ = crate::game::guild_mark::delete(
                                    &dir,
                                    gid,
                                    user.user_id,
                                    m.id,
                                );
                                log_line(&format!("[ai] operation create rejected: {e}"));
                            }
                        }
                    }
                    Err(e) => log_line(&format!("[ai] operation mark rejected: {e}")),
                }
            }
        }
    }

    // AI 成员：按任务范围/门槛绑定队伍与要塞，攻击窗口内按指定队出征。
    if !is_leader || crate::flow::guild_operation_ai::active(&dir, gid).is_empty() {
        // occupied = 全服已占地 + 其他 AI 成员已锁定的在途行军目标，
        // 多支部队同时圈地时不会重复射同一块。
        let mut occupied = owned_wids(&dir);
        {
            let states = handle.states.lock().unwrap_or_else(|e| e.into_inner());
            for s in states.iter() {
                if s.account != user.account {
                    if let Some((w, _, _)) = s.march {
                        occupied.insert(w);
                    }
                }
            }
        }
        // 联盟蓝地：接壤即可直接出兵占领。
        let ally = guild_ally_lands(&dir, gid);
        log_line(&format!(
            "[ai] {} gid={} ally_lands={} occupied={} cap={}",
            user.account, gid, ally.len(), occupied.len(), land_level_cap(user)
        ));
        match crate::flow::guild_operation_ai::member_step(&dir, user, now, &occupied, &ally, land_level_cap(user)) {
            crate::flow::guild_operation_ai::Step::BindTeam { op, team, role } => {
                if crate::flow::guild_operation::bind_team(&dir, op, user.user_id, team, role) {
                    crate::flow::guild_operation::event(
                        &dir,
                        op,
                        user.user_id,
                        "bind_team",
                        &format!("team={team} role={role}"),
                        now,
                    );
                }
                return (format!("op_bind_team#{op}:{team}"), false);
            }
            crate::flow::guild_operation_ai::Step::BindFort { op, wid, role } => {
                if crate::flow::guild_operation::bind_fort(&dir, op, wid, role, user.user_id).is_ok() {
                    crate::flow::guild_operation::event(
                        &dir,
                        op,
                        user.user_id,
                        "bind_fort",
                        &format!("wid={wid} role={role}"),
                        now,
                    );
                }
                return (format!("op_bind_fort#{op}:{wid}"), false);
            }
            crate::flow::guild_operation_ai::Step::BuildFort { op, wid } => {
                // 一城只围一圈。本会在这个作战区域里已经有自己的成品要塞，就直接
                // 把它绑到这次作战上复用，绝不为同一座城再起一圈新的。
                if let Some(o) = crate::flow::guild_operation::find(&dir, op) {
                    let reuse = crate::flow::fort::of_guild(&dir, gid)
                        .into_iter()
                        .filter(|f| f.owner_uid == user.user_id && f.state == 1 && o.in_area(f.wid))
                        .map(|f| f.wid)
                        .next();
                    if let Some(fw) = reuse {
                        if crate::flow::guild_operation::bind_fort(&dir, op, fw, 1, user.user_id).is_ok() {
                            crate::flow::guild_operation::event(
                                &dir,
                                op,
                                user.user_id,
                                "bind_fort",
                                &format!("wid={fw} reused=1"),
                                now,
                            );
                            return (format!("op_reuse_fort#{op}:{fw}"), false);
                        }
                    }
                }
                let owns = user.lands.iter().any(|(w, _, _)| *w == wid);
                if owns {
                    let _ = crate::flow::fort::build(
                        &dir,
                        user.user_id,
                        &user.name,
                        gid,
                        wid,
                        true,
                        user.region,
                        now,
                    );
                    crate::flow::guild_operation::event(
                        &dir,
                        op,
                        user.user_id,
                        "fort_build",
                        &format!("wid={wid}"),
                        now,
                    );
                    return (format!("op_build_fort#{op}:{wid}"), true);
                }
            }
            crate::flow::guild_operation_ai::Step::DemolishFort { wid } => {
                // 拆掉自己的圈外旧要塞，腾出 5 个/人的建塞名额给当前任务。
                if crate::flow::fort::remove(&dir, wid) {
                    crate::flow::guild_operation::event(
                        &dir,
                        0,
                        user.user_id,
                        "fort_demolish",
                        &format!("wid={wid}"),
                        now,
                    );
                    return (format!("op_demolish_fort#{wid}"), true);
                }
            }
            crate::flow::guild_operation_ai::Step::MarchToArea { op, wid } => {
                if st.march.is_none() {
                    // 任务圈定向占地：与普通扩张同一套「登记行军→到点 conquer_wid
                    // 结算」，地图上能看见部队开过去，到点逐波打驻军，不瞬占。
                    st.march = Some((wid, now + logic::AI_MARCH_SECONDS, ai_army_id(user.user_id)));
                    sync_ai_field_army(handle, &user.account, &user, &st, now);
                    crate::flow::guild_operation::event(
                        &dir,
                        op,
                        user.user_id,
                        "op_march",
                        &format!("wid={wid}"),
                        now,
                    );
                    return (format!("op_march#{op}:{wid}"), true);
                }
                return (format!("op_march_wait#{op}"), false);
            }
            crate::flow::guild_operation_ai::Step::Attack { op, wid, team, role } => {
                if role == 1 {
                    let area = crate::flow::guild_operation::load(&dir)
                        .into_iter()
                        .find(|o| o.id == op)
                        .map(|o| (o.anchor_wid / 10000, o.anchor_wid % 10000, o.radius));
                    if now >= st.last_attack + 60 {
                        if let Some(note) = try_attack_enemy(handle, user, st, now, area) {
                            st.last_attack = now;
                            crate::flow::guild_operation::event(
                                &dir,
                                op,
                                user.user_id,
                                "war_target",
                                &format!("team={team} {note}"),
                                now,
                            );
                            return (format!("op_war#{op}:{note}"), true);
                        }
                    }
                } else if now >= st.last_attack + 60 {
                    if let Some((recs, captured, _hp)) =
                        crate::game::world::attack_city_with_team(&dir, user, wid, team, now)
                    {
                        let mut next_id =
                            user.battles.iter().map(|b| b.battle_id).max().unwrap_or(0) + 1;
                        for mut rec in recs {
                            rec.battle_id = next_id;
                            next_id += 1;
                            logic::append_battle(&dir, &user.account, &rec);
                            user.battles.push(rec);
                        }
                        st.last_attack = now;
                        if captured {
                            crate::game::guild::bump_city_count(&dir, gid, 1);
                        }
                        crate::flow::guild_operation::event(
                            &dir,
                            op,
                            user.user_id,
                            "attack",
                            &format!("wid={wid} team={team} captured={captured}"),
                            now,
                        );
                        return (format!("op_attack#{op}:{wid}"), true);
                    }
                }
            }
            crate::flow::guild_operation_ai::Step::None => {}
        }
    }

    // 仇怨/敌对：每 5 分钟最多主动开战一次（被打后优先反击）。
    if now >= st.last_attack + 300 {
        if let Some(note) = try_attack_enemy(handle, user, st, now, None) {
            st.last_attack = now;
            return (note, true);
        }
    }

    if is_leader {
        // 官员：只安排 AI 成员，人类会长/官员不动。
        if now >= st.last_order + 600 {
            assign_officers(&dir, gid, user.user_id);
        }
        // 敌对：同州势力值最高的别家公会，每小时最多设一次。
        if now >= st.last_relation + 3600 {
            set_hostile_rival(&dir, user, gid);
            st.last_relation = now;
        }
        // 发布联盟指令（公告 + 联盟频道 + 系统邮件）。
        if now >= st.last_order + 600 {
            if let Some(wid) = pick_order_target(user, &dir, st.tier, now) {
                publish_order(handle, user, gid, wid, now);
                st.guild_intent = wid;
                st.last_order = now;
                return (format!("order#{wid}"), false);
            }
            st.last_order = now;
        }
    } else {
        // 跟随：公告优先，其次最近一条联盟频道。
        let mut text = crate::game::guild::notice_of(&dir, gid);
        if crate::game::ai::parse_directive(&text).is_none() {
            if let Some(m) = crate::game::chat::latest(&dir, gid) {
                text = m.content;
            }
        }
        if let Some((_kind, wid, _due)) = parse_directive(&text) {
            // 公告指令对全公会广播，但每个 AI 只能打与自己领地接壤的地：
            // 阶段目标城跨区攻城（is_city）保留，野地目标不接壤就无视。
            // 否则一个远端目标会让所有会员 AI 从主城跑几十格去打一块
            // 不连自己的地（日志里 1420911 距 ai_0006 主城 48 格）。
            let acceptable =
                crate::game::world::is_city(wid) || land_adjacent_to_owned(user, wid);
            if acceptable && st.guild_intent != wid {
                st.guild_intent = wid;
            }
        }
    }

    // 执行当前指令：NPC 城池走 world 攻击，中立野地走普通占地。
    if st.guild_intent > 0 {
        let wid = st.guild_intent;
        let owned_by_us = user.lands.iter().any(|(w, _, _)| *w == wid);
        if owned_by_us {
            st.guild_intent = 0;
        } else if crate::game::world::is_city(wid) {
            // 已经被自家公会占下的城：清掉指令，不再重复打。
            if crate::game::world::state(&dir, wid).owner == user.guild_id {
                st.guild_intent = 0;
                return (format!("city_owned#{wid}"), false);
            }
            let mut next_id = user.battles.iter().map(|b| b.battle_id).max().unwrap_or(0) + 1;
            if let Some((recs, captured, _hp)) =
                crate::game::world::attack_city(&dir, user, wid, now)
            {
                // 一次出征逐波连打，每波一条战报。
                for mut rec in recs {
                    rec.battle_id = next_id;
                    next_id += 1;
                    logic::append_battle(&dir, &user.account, &rec);
                    user.battles.push(rec);
                }
                if captured {
                    crate::game::guild::bump_city_count(&dir, user.guild_id, 1);
                    st.guild_intent = 0;
                    log_line(&format!(
                        "[ai] {} captured city {wid} for guild #{}",
                        user.account, user.guild_id
                    ));
                }
                return (format!("city_attack#{wid}"), true);
            }
        } else if land::land_def(wid).level <= 9 {
            // 野地指令目标必须与自己领地接壤：公告指令是给全公会广播的，
            // 会长可能点到几十格外的地，不校验就会从非己方地发起假行军
            // （地图上画一条穿越大片无主地的箭头）。
            if !land_adjacent_to_owned(user, wid) {
                st.guild_intent = 0;
                return (format!("order_skip_far#{wid}"), false);
            }
            let cap_level = match st.tier {
                1 => 3,
                3 => 7,
                _ => 5,
            };
            // 与主路径一致：先登记在途行军，到期才占地（地图可见）。
            if land::land_def(wid).level <= cap_level && st.march.is_none() {
                st.march = Some((wid, now + logic::AI_MARCH_SECONDS, ai_army_id(user.user_id)));
                sync_ai_field_army(handle, &user.account, user, st, now);
                st.guild_intent = 0;
                return (format!("order_march#{wid}"), true);
            }
        }
    }
    // 走到这里说明本 tick 的指令什么都没做成，也不必广播世界。
    (String::new(), false)
}

pub(crate) fn try_create_ai_guild(handle: &Arc<AiHandle>, user: &mut UserCtx) -> bool {
    let dir = handle.cfg.data_dir.clone();
    // 每州只允许一个 AI 公会：检查该州是否已有 AI 当会长的公会。
    let all = crate::game::guild::all_guilds(&dir);
    for g in &all {
        if g.region == user.region as u32 && g.leader_uid >= AI_UID_BASE {
            return false;
        }
    }
    let used: HashSet<String> = all.iter().map(|g| g.name.clone()).collect();
    let name = AI_GUILD_NAMES
        .iter()
        .find(|n| !used.contains(**n))
        .map(|n| n.to_string())
        .unwrap_or_else(|| format!("{}盟", user.name));
    let uv = crate::game::guild::UserView {
        account: user.account.clone(),
        user_id: user.user_id,
        name: user.name.clone(),
        region: user.region as u32,
        power: user.forces_power() as u32,
    };
    if let Some(gid) = crate::game::guild::ai_create_guild(&dir, &name, &uv) {
        user.guild_id = gid;
        user.guild_name = name;
        crate::game::guild::set_notice(
            &dir,
            gid,
            "本盟听令：公告与联盟频道会同步发布打城/集结指令。",
        );
        log_line(&format!(
            "[ai] {} created guild #{gid} {:?}",
            user.account, user.guild_name
        ));
        true
    } else {
        false
    }
}

pub(crate) fn try_join_guild(handle: &Arc<AiHandle>, user: &mut UserCtx) -> bool {
    let dir = handle.cfg.data_dir.clone();
    let mut best: Option<(i32, u32, bool)> = None; // (gid, members, ai_led)
    for g in crate::game::guild::all_guilds(&dir) {
        if g.region != user.region as u32 || !g.apply_state || g.members.len() >= 50 {
            continue;
        }
        if g.members.iter().any(|m| m.uid == user.user_id) {
            continue;
        }
        let ai_led = g.leader_uid >= AI_UID_BASE;
        let better = best
            .map(|(_, n, ai)| (ai_led && !ai) || (ai_led == ai && g.members.len() < n as usize))
            .unwrap_or(true);
        if better {
            best = Some((g.id, g.members.len() as u32, ai_led));
        }
    }
    let Some((gid, _, _)) = best else {
        return false;
    };
    let uv = crate::game::guild::UserView {
        account: user.account.clone(),
        user_id: user.user_id,
        name: user.name.clone(),
        region: user.region as u32,
        power: user.forces_power() as u32,
    };
    if crate::game::guild::ai_join_guild(&dir, gid, &uv) {
        user.guild_id = gid;
        user.guild_name = crate::game::guild::guild_name_of(&dir, gid).unwrap_or_default();
        log_line(&format!("[ai] {} joined guild #{gid}", user.account));
        true
    } else {
        false
    }
}

pub(crate) fn assign_officers(dir: &str, gid: i32, leader_uid: u32) {
    let members = crate::game::guild::members_of(dir, gid);
    let mut ai: Vec<_> = members
        .iter()
        .filter(|m| m.uid >= AI_UID_BASE && m.uid != leader_uid)
        .collect();
    ai.sort_by(|a, b| {
        let sa = a.power as u64 * 6 + a.donate_weekly as u64 * 4;
        let sb = b.power as u64 * 6 + b.donate_weekly as u64 * 4;
        sb.cmp(&sa)
    });
    for (i, m) in ai.iter().take(4).enumerate() {
        let pos = if i == 0 { 2 } else { 3 + (i as u32 - 1) % 3 };
        crate::game::guild::set_position(dir, gid, m.uid, pos);
    }
}

pub(crate) fn set_hostile_rival(dir: &str, user: &UserCtx, gid: i32) {
    let mut rivals: Vec<(i32, u32)> = crate::game::guild::all_guilds(dir)
        .into_iter()
        .filter(|g| g.id != gid && g.region == user.region as u32)
        .map(|g| (g.id, g.power))
        .collect();
    rivals.sort_by_key(|(_, p)| std::cmp::Reverse(*p));
    let Some((target, _)) = rivals.first().copied() else {
        return;
    };
    let rel = crate::game::guild::relations_of(dir, gid);
    if rel.iter().any(|r| r.target == target && r.kind == 2) {
        return;
    }
    let now = logic::unix_now();
    match crate::game::guild::set_relation(dir, gid, target, 2, now) {
        Ok(()) => log_line(&format!(
            "[ai] guild #{gid} set hostile -> #{target} (by {})",
            user.name
        )),
        Err(_) => {}
    }
}

pub(crate) fn pick_order_target(user: &UserCtx, dir: &str, tier: u8, now: u64) -> Option<i32> {
    // 攻城目标必须在本公会主城「附近」：本州 NPC 城的坐标可能散落在地图另一端
    // （region 10 的城有一批在 x≈150,y≈940），而 AI 主城被挪到了 (600,570) 一带。
    // 若照单全收阶段目标，全公会会一直被指令带去打够不着的远城，note 永远
    // city_attack，正常占地/练级被挤掉——看起来就像「领地是预设的、不发育」。
    // 这里只接纳半径 ORDER_CITY_RADIUS 内、尚未被占领的阶段目标城。
    pub(crate) const ORDER_CITY_RADIUS: i32 = 40;
    if let Some(c) = crate::game::world::phase_target_city(dir, user.region, now) {
        let cx = c.wid / 10000;
        let cy = c.wid % 10000;
        if (cx - user.city_x).abs() <= ORDER_CITY_RADIUS
            && (cy - user.city_y).abs() <= ORDER_CITY_RADIUS
        {
            return Some(c.wid);
        }
    }
    let cap = match tier {
        1 => 3,
        3 => 7,
        _ => 5,
    };
    let occupied = owned_wids(dir);
    for r in 1..=15i32 {
        for dx in -r..=r {
            for dy in -r..=r {
                if dx.abs() != r && dy.abs() != r {
                    continue;
                }
                let (x, y) = (user.city_x + dx, user.city_y + dy);
                if x < 1 || y < 1 {
                    continue;
                }
                let wid = x * 10000 + y;
                if crate::game::world::is_city(wid) {
                    continue;
                }
                if occupied.contains(&wid) || user.lands.iter().any(|(w, _, _)| *w == wid) {
                    continue;
                }
                let def = land::land_def(wid);
                if def.level == cap {
                    return Some(wid);
                }
            }
        }
    }
    None
}

/// 把作战单写进公会公告、联盟频道（在线推 2100）和每个成员的系统邮件。
/// 注意：对外文本必须是给人看的短句。早期这里直接把内部指令串
/// `[AI指令] v1 | type=attack_city | target=...` 原样塞进公告和聊天，
/// 客户端「最近聊天」快捷条会拿到这条超长串做单行渲染，结果就是一个
/// 空白浮框（控件在、文本没了），并且把整条联盟频道刷满内部字段。
pub(crate) fn publish_order(handle: &Arc<AiHandle>, user: &UserCtx, gid: i32, wid: i32, now: u64) {
    let dir = handle.cfg.data_dir.clone();
    let (x, y) = (wid / 10000, wid % 10000);
    let text = format!("【公会作战】攻城目标 ({x},{y})，请各队按作战单集结");
    crate::game::guild::set_notice(&dir, gid, &text);
    let chat_id = crate::game::chat::append(&dir, gid, user.user_id, &user.name, &text, now as u32, 1);
    let vo = format!(
        "[{chat_id},0,{uid},\"{name}\",\"{msg}\",{now},{region},\"\",0,\"{{}}\",0,1,1,0,\"\"]",
        uid = user.user_id,
        name = logic::escape_json(&user.name),
        msg = logic::escape_json(&text),
        now = now,
        region = user.region,
    );
    let push_json = format!("[8,{vo}]");
    for acc in crate::game::guild::member_accounts(&dir, gid) {
        if acc == user.account {
            continue;
        }
        let gp = crate::exec::wire::JsonCmd {
            cmd_id: 2100,
            json: push_json.clone().into_bytes(),
            pb: Vec::new(),
        };
        handle.shared.queue_for(
            &acc,
            crate::exec::wire::Packet::new(crate::exec::wire::GC_JSON_CMD, crate::exec::wire::encode_gc_json(&gp)),
        );
    }
    // 离线成员靠系统邮件看到指令。
    let members = crate::game::guild::member_accounts(&dir, gid);
    let _ = crate::game::mail::send_many(
        &dir,
        &members,
        "[联盟指令] 打城",
        &format!(
            "目标：({},{})  wid={wid}\n请在 2 分钟内到场；详情见公会公告 / 联盟公告频道。",
            wid / 10000,
            wid % 10000
        ),
    );
    log_line(&format!(
        "[ai] guild #{gid} order -> wid={wid} by {}",
        user.name
    ));
}
