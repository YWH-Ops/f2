//! AI 的一次行动：觉醒判定、学技能、加点、编队、补兵、占无主地、行军同步。
//!
//! 所有函数都只改 `UserCtx` 与 `data/` 下的记录，不发包；发包由调用方统一做。

use super::*;

// ---------------------------------------------------------------------------
// 单次行动
// ---------------------------------------------------------------------------

/// 领地实际上限：与真人同一条规则，不再给 AI 单独设节流阀。
/// 客户端 UserData.getLandCountMax() = floor(renownCur / 10000)，
/// 服务端给所有角色固定的 renownCur = 1_000_000（pb.rs AttrUser），
/// 所以真人与 AI 的上限都是 100。
/// 旧值 24 恰好等于 AI 出生时的地块数，`user.lands.len() < LAND_CAP` 永远为假，
/// 占地分支成了死代码：AI 永远 24 块地，地图上看不到任何扩张。
pub(crate) const LAND_CAP: usize = 100;
/// 两次「成长动作」的最小间隔（秒），所有 AI 一致。
pub(crate) const GROWTH_INTERVAL: u64 = 60;
/// AI 打地（占领）附带的免战时长（秒）。与旧版 logic.rs 的
/// 「占领时刻 + 3600」一致。客户端 2008 packet[2] 第 7 字段与
/// Tb_world_city.protect_end_time 都会画免战盾牌 + 倒计时。
/// 真人占领刻意不带免战（见 logic.rs cmd 6：扫荡分支无归属判断，
/// 已占地块带 protect 会把自己也挡了）；AI 的地对玩家来说是「他人地」，
/// 免战阻挡正是期望效果，所以只给 AI。
pub(crate) const AI_CONQUER_PROTECT: u64 = 3600;

/// 能打的地块等级上限：只由「最高武将等级」决定（1 级武将只能打 1 级地）。
/// 不再按强度档位封顶——档位只影响氦晶（抽卡量），不影响能打多硬的地。
pub(crate) fn land_level_cap(user: &UserCtx) -> i32 {
    let max_lv = user.heroes.iter().map(|h| h.level).max().unwrap_or(1);
    // 起步就能打 Lv2，之后每 8 级 +1（9级→3、16级→4 …）。
    // 旧公式 1+lv/8 让 9 级武将只够 Lv2，主城八邻域若全是 Lv3/Lv4 就一块都打不了，
    // 领地永远为 0 → 客户端把主城判成「在野」不画城池（看起来像城消失）。
    (2 + max_lv / 8).clamp(1, 7)
}

/// 本地小时（按 UTC+8 计，与游戏内时间一致）。
pub(crate) fn local_hour(now: u64) -> i32 {
    (((now / 3600) + 8) % 24) as i32
}

/// 测试/假服开关：置 true 时 AI 全天在线，否则按作息表（普通 06:00-24:00，
/// 夜猫子到次日 02:00）。假服里人类不在线，若再按作息休眠，AI 整晚不发育，
/// 看不到打地/出征过程，故默认常开。
pub const AI_ALWAYS_AWAKE: bool = true;

/// 该 AI 此刻是否「在线」：普通 06:00-24:00，夜猫子延到次日 02:00。
/// 正在打仗（最近 10 分钟有 PvP）时一律算在线——战争期活跃度提高。
pub(crate) fn is_awake_scheduled(st: &AiState, now: u64) -> bool {
    if now < st.last_attack + 600 {
        return true;
    }
    let h = local_hour(now);
    if st.owl {
        h >= 6 || h < 2
    } else {
        (6..24).contains(&h)
    }
}

pub(crate) fn is_awake(st: &AiState, now: u64) -> bool {
    if AI_ALWAYS_AWAKE {
        return true;
    }
    is_awake_scheduled(st, now)
}

pub(crate) fn act(handle: &Arc<AiHandle>, account: &str) {
    let dir = handle.cfg.data_dir.clone();
    land::set_cur_data_dir(&dir);
    let (mut st, plan) = {
        let states = handle.states.lock().unwrap_or_else(|e| e.into_inner());
        let Some(st) = states.iter().find(|s| s.account == account).cloned() else {
            return;
        };
        let plan = handle.plan.lock().unwrap_or_else(|e| e.into_inner()).clone();
        (st, plan)
    };
    if !st.active {
        return;
    }
    let now = logic::unix_now();
    let mut user = UserCtx::new();
    user.load(account, &dir, &handle.cfg);
    if !user.has_char {
        st.active = false;
        update_state(handle, &st);
        return;
    }
    let mut world_changed = false;
    let mut note = "idle".to_string();

    // 到期任务先结算（建造/征兵）。
    if user.finish_build_if_due(now) {
        note = "build_done".into();
    }
    user.finish_conscript_if_due(now as u32);
    // 要塞到点完工（state 0→1）要触发广播：Tb_world_city 行 building/end_time
    // 变了，客户端的施工状态与要塞建筑才会更新。
    if crate::flow::fort::finish_for(&dir, user.user_id, now) > 0 {
        world_changed = true;
        if note == "idle" {
            note = "fort_done".into();
        }
    }

    // 被动收入（会员加成）：按行动频率给一点，保证 AI 不会因资源归零卡死。
    let mult = if st.member > 0 { 130 } else { 100 };
    for r in user.res.iter_mut() {
        let base = 40 + user.level * 8;
        *r = (*r + base * mult / 100).min(500_000);
    }
    // 会员每日氦晶（月卡 200 / 首充再 +300）。
    if st.member > 0 && now >= st.last_bonus + 86_400 {
        user.diamond += 200 * st.member as i32;
        st.last_bonus = now;
    }

    // 在途/返程行军占用 1 队（conquer 走 attacker_cards(user, 1)），
    // 编制重排要把它锁住，只动空闲队伍。
    let locked_teams: Vec<i32> = if st.march.is_some() || st.ret.is_some() {
        vec![1]
    } else {
        vec![]
    };

    // 编制补齐/重排：官方预设整队 → 流派整队 → 残卡补位（见 auto_deploy）。
    auto_deploy(&mut user, &locked_teams);

    // 技能配置：研究 → 研习 → 学习 → 强化（见 configure_skills 注释）。
    let (researched, learned) = configure_skills(&mut user);
    if (researched > 0 || learned > 0) && note == "idle" {
        note = format!("skill+{researched}+{learned}");
    }

    // 属性加点：升级发的自由点按流派满点单属性（菜刀全攻/谋略全智/前锋全防）。
    let points_set = allocate_points(&mut user);
    if points_set > 0 && note == "idle" {
        note = format!("points+{points_set}");
    }

    // 补兵：按缺口征兵并立即结算（AI 不等真实倒计时）。
    if fill_troops(&mut user, now as u32) {
        note = "conscript".into();
    }

    // 成长：抽卡 → 占地 → 扫荡事件（练级）→ 建造，一次行动只推进一步。
    // 占地必须排在建造前面：否则 AI 会一直升级建筑，领地永远是 0
    // （排行榜只看 level/lands，看起来像一群不打地的挂机号）。
    let mut grew = false;
    // 任务面板给的行为目标：职位决定只做哪几类，取优先级最高的一条未完成。
    // 目标会直接改写本 tick 的行为（打首府 / 抢高级地 / 升指定设施）。
    let task_types = task_types_for_position(guild_position(&dir, user.guild_id, user.user_id));
    let task_goal = crate::game::task::next_goal(&user, &task_types);
    let goal_land_lv = match task_goal {
        Some(crate::game::task::Goal::LandLevel(lv)) => lv.clamp(1, 7),
        _ => 0,
    };
    // 作息：非活跃时段只低频 tick，不成长（夜猫子延到凌晨；战争期保持活跃）。
    let awake = is_awake(&st, now);
    let can_grow = awake && now >= st.last_growth + GROWTH_INTERVAL;
    // 返程到期：撤掉返程行军（客户端不再画返程箭头）。
    if let Some((_, due, _)) = st.ret {
        if now >= due {
            st.ret = None;
            sync_ai_field_army(handle, account, &user, &st, now);
        }
    }
    // 在途行军到期 → 真正打地。登记时只推行军（客户端画部队移动），
    // 到点才结算，地图上的 AI 扩张才是「有过程」的。
    if let Some((wid, due, army_id)) = st.march {
        if now >= due {
            st.march = None;
            if conquer_wid(&mut user, &dir, wid, now) {
                world_changed = true;
                if plan.land_diamond > 0 {
                    user.diamond += plan.land_diamond;
                }
                note = format!("conquer#{wid}(Lv{})", land::land_def(wid).level);
                grew = true;
            } else {
                note = format!("conquer_fail#{wid}");
                log_line(&format!("[ai] {account} failed to take land {wid}"));
            }
            // 无论打下的地是否易手，部队都要返程：客户端据此画返程箭头。
            st.ret = Some((wid, now + logic::AI_MARCH_SECONDS, army_id));
            sync_ai_field_army(handle, account, &user, &st, now);
            logic::broadcast_world(&handle.cfg, &handle.shared, user.region);
        }
    }
    // 抽卡：与真人同一个卡池（recruit_one），氦晶是唯一限制。
    if can_grow && user.heroes.len() < plan.card_max && user.diamond >= 300 {
        let drawn = logic::recruit_one(&mut user);
        let uid = drawn.uid;
        let bing = user.build_level(30);
        if let Some(h) = user.heroes.iter_mut().find(|x| x.uid == uid) {
            h.hp_cur = logic::hero_max_hp(h, bing);
        }
        user.diamond -= 300;
        auto_deploy(&mut user, &locked_teams);
        note = format!("draw_hero#{}", drawn.hero_id);
        grew = true;
    }
    if can_grow && !grew && st.march.is_none() {
        let land_cap = land_level_cap(&user).max(goal_land_lv);
        if user.lands.len() < LAND_CAP {
            if let Some(wid) = try_conquer(&user, &dir, land_cap, now) {
                st.march = Some((wid, now + logic::AI_MARCH_SECONDS, ai_army_id(user.user_id)));
                sync_ai_field_army(handle, account, &user, &st, now);
                world_changed = true;
                note = format!("march#{wid}(Lv{})", land::land_def(wid).level);
                grew = true;
            }
        } else {
            // 领地满 100：想升级地盘就得先放弃一块最差的地腾位置。
            // 只有当能打到比手里最差的地等级更高的候选时才动手，
            // 否则原地不动（不会拿 5 级地换 5 级地空折腾）。
            if let Some(cand) = try_conquer(&user, &dir, land_cap, now) {
                let cand_lv = land::land_def(cand).level;
                if let Some(drop_wid) = lowest_land_to_abandon(&user, &dir) {
                    if cand_lv > land::land_def(drop_wid).level {
                        user.lands.retain(|(w, _, _)| *w != drop_wid);
                        user.reports_read = user.reports_read.min(user.lands.len());
                        // 被放弃的地不能再当返程起点（否则地图上会出现
                        // 一条「从这块已不属于自己的地返回主城」的假箭头）。
                        if st.ret.map(|(w, _, _)| w) == Some(drop_wid) {
                            st.ret = None;
                        }
                        st.march = Some((cand, now + logic::AI_MARCH_SECONDS, ai_army_id(user.user_id)));
                        sync_ai_field_army(handle, account, &user, &st, now);
                        // 托管账号的连接线程有自己的 UserCtx，必须请求重载，
                        // 它才能看到 AI 线程删掉的这块地。
                        handle.shared.request_reload(account);
                        world_changed = true;
                        note = format!(
                            "abandon#{drop_wid}(Lv{}) -> march#{cand}(Lv{cand_lv})",
                            land::land_def(drop_wid).level
                        );
                        grew = true;
                    }
                }
            }
        }
    }
    // 任务驱动攻城：面板要「占首府 / 占关卡 / 占 N 座城」时，不必等会长公告，
    // 自己按职位去打（官员跟世界节奏推进的就是这一层）。5 分钟最多出手一次。
    if can_grow && !grew && st.march.is_none() {
        if let Some(crate::game::task::Goal::City {
            capital,
            pass_only,
            region,
            min_level,
        }) = task_goal
        {
            let gate = LAST_TASK_CITY.get_or_init(|| Mutex::new(HashMap::new()));
            let allowed = {
                let mut g = gate.lock().unwrap_or_else(|e| e.into_inner());
                let last = g.get(&user.account).copied().unwrap_or(0);
                if now >= last + 180 {
                    g.insert(user.account.clone(), now);
                    true
                } else {
                    false
                }
            };
            if allowed {
                if let Some(wid) =
                    goal_city_target(&user, &dir, capital, pass_only, region, min_level)
                {
                    // 官员（副会长/官员）按任务挑中的城，顺手下成公会作战目标：
                    // 同会 AI 一起去打，破城才快，这也是「公会官员按世界节奏推进」。
                    if user.guild_id > 0 && now >= st.last_order + 600 {
                        publish_order(handle, &user, user.guild_id, wid, now);
                        st.last_order = now;
                    }
                    let mut next_id =
                        user.battles.iter().map(|b| b.battle_id).max().unwrap_or(0) + 1;
                    if let Some((recs, captured, _hp)) =
                        crate::game::world::attack_city(&dir, &mut user, wid, now)
                    {
                        for mut rec in recs {
                            rec.battle_id = next_id;
                            next_id += 1;
                            logic::append_battle(&dir, &user.account, &rec);
                            user.battles.push(rec);
                        }
                        world_changed = true;
                        grew = true;
                        note = format!("task_city#{wid}");
                        if captured {
                            crate::game::guild::bump_city_count(&dir, user.guild_id, 1);
                            log_line(&format!(
                                "[ai] {} captured city {wid} for task goal",
                                user.account
                            ));
                        }
                    }
                }
            }
        }
    }
    // 练级：走真人同一条路径——主城周围刷经验箱，扫荡得经验升级。
    // 不再有 h.level += 1 这种直接跳级。
    if can_grow && !grew {
        if crate::game::event::refresh(&dir, &user.account, &user.lands, user.city_x, user.city_y, now) {
            note = "event_refresh".into();
        }
        if let Some(ev) = crate::game::event::pick(&dir, &user.account, now) {
            // 哪队弱练哪队（卡包抽到的新卡先进编，再靠练级补上来）。
            let team = weakest_army(&user);
            let army = logic::army_heroes(&user, team);
            let per_card = if logic::in_newbie(&user, now as u32) {
                logic::ENERGY_COST_NEWBIE
            } else {
                logic::ENERGY_COST_MOVE
            };
            let cost = logic::deduct_energy(&mut user, &army, per_card);
            let desc = logic::apply_event_reward(&mut user, &army, &ev);
            crate::game::event::drop_at(&dir, &user.account, ev.wid);
            auto_deploy(&mut user, &locked_teams);
            note = format!("sweep#t{team} {} kind={} cost={} {}", ev.wid, ev.kind, cost, desc);
            grew = true;
        }
    }
    if can_grow && !grew && user.build_job.is_none() {
        // 任务要「把某设施升到 X 级」时先满足它，其余按发育顺序补。
        let target = match task_goal {
            Some(crate::game::task::Goal::Build { bid, level })
                if bid > 0 && user.build_level(bid) < level =>
            {
                bid
            }
            _ => {
                if user.build_level(30) < 2 + st.tier as i32 {
                    30
                } else if user.build_level(10) < 3 + st.tier as i32 {
                    10
                } else {
                    40
                }
            }
        };
        let cur = user.build_level(target);
        let max = logic::build_max_level(target);
        if cur < max {
            let job = logic::BuildJob {
                build_id: target,
                from_level: cur,
                to_level: cur + 1,
                start: now,
                end: now + 5,
                state: 0,
            };
            user.build_job = Some(job);
            note = format!("build#{target}:{}->{}", cur, cur + 1);
            grew = true;
        }
    }

    if grew {
        st.last_growth = now;
    }

    // 公会/官员/敌对/联盟指令（可能顺手打一块地）。
    let (gnote, gworld) = guild_tick(handle, &mut user, &mut st, &plan, now);
    if !gnote.is_empty() {
        note = gnote;
    }
    if gworld {
        world_changed = true;
    }

    // 任务节奏：按世界阶段配额 + 公会职位分工，领掉已完成的任务。
    // 放在最后：本 tick 的占地/建造/征兵已经把条件推进了，顺手结一个任务。
    if let Some(tid) = claim_task_by_rhythm(handle, &dir, &mut user, now) {
        note = format!("task#{tid}");
    }

    // 托管账号也要让自己的客户端从 90005 AttrArmy 看到部队。
    sync_host_marches(handle, &mut user, &st, now);
    user.save(&dir);
    st.next_tick = now + interval(&st, now);
    update_state(handle, &st);
    if world_changed {
        logic::broadcast_world(&handle.cfg, &handle.shared, user.region);
    }
    log_line(&format!(
        "[ai] {account} tier={} member={} lv={} lands={} heroes={} awake={awake} note={note}",
        st.tier,
        st.member,
        user.level,
        user.lands.len(),
        user.heroes.len()
    ));
}

/// cmd 75（研究）语义：确保技能行存在、progress=100、researchNum 至少为
/// DB_skill_research.research_num。返回是否有实际变更。
pub(crate) fn ensure_researched(user: &mut UserCtx, skill_id: i32) -> bool {
    let gd = GameData::get();
    let base = gd.research_num(skill_id).max(1);
    if let Some(s) = user.skills.iter_mut().find(|s| s.skill_id == skill_id) {
        let mut ch = false;
        if s.progress < 100 {
            s.progress = 100;
            ch = true;
        }
        if s.research_num < base {
            s.research_num = base;
            ch = true;
        }
        ch
    } else if skill_id > 0 {
        let skill_type = gd.skill(skill_id).map(|b| b.skill_type).unwrap_or(3);
        let uid = user.skills.iter().map(|s| s.uid).max().unwrap_or(0) + 1;
        user.skills.push(UserSkill {
            uid,
            skill_id,
            research_num: base,
            leared_num: 0,
            progress: 100,
            skill_type,
        });
        true
    } else {
        false
    }
}

/// cmd 76（研习）语义：researchNum+1，让下一个英雄还能学同一技能。
/// 原版只要求材料武将存在（不消耗），这里照抄该行为。
pub(crate) fn improve_research(user: &mut UserCtx, skill_id: i32) -> bool {
    if user.heroes.is_empty() {
        return false;
    }
    if let Some(s) = user.skills.iter_mut().find(|s| s.skill_id == skill_id) {
        s.research_num += 1;
        s.progress = 100;
        true
    } else {
        false
    }
}

/// 技能配置（研究 → 研习 → 学习 → 强化）。
///
/// 客户端技能学习面板的候选 = 账号「已研究」的技能（SkillDataUtil.getSkillList
/// = AttrUserSkill 的主动/被动两表），某个技能能否给某英雄学由
/// GameData::skill_learnable（DB_skill_research.allow_type，加上
/// DB_hero_type_effect 的 EFFECT_SKILL_LEARN 二次放宽）决定。所以 AI 按真人
/// 的同一条路径走：
///   1. 研究：把「已有英雄能学」的技能在 AttrUserSkill 里置 progress=100；
///   2. 学习：候选按品质从高到低填进英雄空槽（客户端 panelSkill 只有
///      img_skill_1..3，未觉醒 2 格、觉醒后 3 格）；共用同一技能时先研习
///      补足 researchNum（cmd 71 要求 learedNum < researchNum）；
///   3. 强化：把技能经验铺到已学技能上（与 cmd 70 同一条 strengthen_cost）。
///
/// 返回 (本次新研究数, 本次新学习数)。
pub(crate) fn configure_skills(user: &mut UserCtx) -> (usize, usize) {
    let gd = GameData::get();
    let mut researched = 0usize;
    let mut learned = 0usize;

    // 1) 学习候选：直接取 DB_skill_research 全表里「已有英雄能学」的技能按
    //    品质降序——不再先把全表研究一遍。旧行为会把 492 个可学技能全部灌
    //    进 AttrUserSkillList（progress=100），客户端技能页就显示全部技能；
    //    真人账号被托管时同样被灌满，而用户从未拆解/研究过这些技能。且
    //    DB_skill 无 icon 字段，SkillItem 按本地 DB_skill.skill_type∈[1,4]
    //    渲染固定类型图标（其余显示默认图），几百条同类型技能挤在列表里
    //    看起来「图标全都一样」。按需研究后列表只剩真实学习痕迹。
    let mut hero_types: Vec<i32> = user.heroes.iter().map(|h| h.hero_type).collect();
    hero_types.sort_unstable();
    hero_types.dedup();
    let cands: Vec<(i32, i32)> = gd
        .research
        .keys()
        .copied()
        .filter(|sid| hero_types.iter().any(|t| gd.skill_learnable(*t, *sid)))
        .filter_map(|sid| gd.skill(sid).map(|b| (sid, b.quality)))
        .collect();

    // 候选按英雄流派排亲和度：兵刃卡优先兵刃技能、谋略卡优先谋略技能
    // （skill_affinity 来自「自带该技能的武将五维」投票），同亲和度再比
    // 品质——这就是客户端「推荐」配技能的静态最优解，不是全队灌同一套。
    let aff_rank = |arch: i32, sid: i32| -> i32 {
        match gd.skill_affinity(sid) {
            Some(a) if a != 0 && a == arch => 0,
            Some(a) if a != 0 => 2,
            _ => 1,
        }
    };

    let mut plan: Vec<(i32, i32)> = Vec::new();
    for h in &user.heroes {
        let pairs = hero_skill_pairs(h);
        let known: HashSet<i32> = pairs.iter().map(|(id, _)| *id).collect();
        let cap = if h.awake_state == 1 { 3 } else { 2 };
        let arch = hero_archetype(h);
        let mut ranked: Vec<(i32, i32, i32)> = cands
            .iter()
            .map(|(sid, q)| (aff_rank(arch, *sid), -*q, *sid))
            .collect();
        ranked.sort_unstable();
        let mut n = pairs.len();
        for (_, _, sid) in ranked {
            if n >= cap {
                break;
            }
            if known.contains(&sid) || !gd.skill_learnable(h.hero_type, sid) {
                continue;
            }
            plan.push((h.uid, sid));
            n += 1;
        }
    }

    // 2) 按需研究：只为本次计划要学的技能走 cmd 75（研究）语义。
    //    槽位已满的英雄不产生新研究，AttrUserSkillList 保持最小集合。
    for (_, sid) in &plan {
        if ensure_researched(user, *sid) {
            researched += 1;
        }
    }
    for (uid, sid) in plan {
        // 研习补足：学习要求 researchNum > learedNum。
        let full = user
            .skills
            .iter()
            .find(|s| s.skill_id == sid)
            .map(|s| s.leared_num >= s.research_num)
            .unwrap_or(true);
        if full && !improve_research(user, sid) {
            continue;
        }
        let mut ok = false;
        if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == uid) {
            let mut pairs = hero_skill_pairs(h);
            if !pairs.iter().any(|(id, _)| *id == sid) {
                pairs.push((sid, 1));
                h.skill = join_skill_pairs(&pairs);
                ok = true;
            }
        }
        if ok {
            if let Some(s) = user.skills.iter_mut().find(|s| s.skill_id == sid) {
                s.leared_num += 1;
            }
            learned += 1;
        }
    }

    // 3) 强化：技能经验优先铺到「上阵队伍的高品质技能」上——先集中把
    //    主力队的技能拉满，再轮到二队三队，最后才轮到板凳卡。避免把
    //    有限经验平摊成全队技能都是半吊子。
    let mut reinforce: Vec<(i32, i32, i32, i32)> = Vec::new(); // (uid, sid, team, -quality)
    for h in &user.heroes {
        let team = user
            .deploys
            .iter()
            .find(|(_, u)| *u == h.uid)
            .map(|(s, _)| s / 10)
            .unwrap_or(9);
        for (sid, lv) in hero_skill_pairs(h) {
            if lv < gd.max_level(sid) {
                let q = gd.skill(sid).map(|b| b.quality).unwrap_or(0);
                reinforce.push((h.uid, sid, team, -q));
            }
        }
    }
    reinforce.sort_by(|a, b| (a.2, a.3, a.0).cmp(&(b.2, b.3, b.0)));
    for (uid, sid, _, _) in reinforce {
        loop {
            let cur = user
                .heroes
                .iter()
                .find(|h| h.uid == uid)
                .and_then(|h| hero_skill_pairs(h).iter().find(|(id, _)| *id == sid).copied());
            let Some((_, lv)) = cur else { break };
            if lv >= gd.max_level(sid) {
                break;
            }
            let cost = gd.strengthen_cost(sid, lv + 1);
            if cost > user.skill_value {
                break;
            }
            user.skill_value -= cost;
            if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == uid) {
                let mut pairs = hero_skill_pairs(h);
                for (id, l) in pairs.iter_mut() {
                    if *id == sid {
                        *l += 1;
                    }
                }
                h.skill = join_skill_pairs(&pairs);
            }
        }
    }

    (researched, learned)
}

/// 属性加点（cmd 80 同语义：attack_add/defence_add/intel_add/speed_add）。
/// AI 按流派满点单属性——流派静态最优解：
///   * 兵刃(菜刀) → 全攻击（攻击 = 兵刃伤害与普攻输出）；
///   * 谋略(法师) → 全智力（智力 = 谋略伤害系数）；
///   * 均衡卡在前锋位 → 全防御（前排吃伤害，防住才有输出）；
///   * 其余均衡卡 → 全攻击（当副输出用）。
/// 返回本次加点过的英雄数。
pub(crate) fn allocate_points(user: &mut UserCtx) -> usize {
    let pos_of: HashMap<i32, i32> = user
        .deploys
        .iter()
        .map(|(s, u)| (*u, s % 10))
        .collect();
    let mut n = 0usize;
    for h in user.heroes.iter_mut() {
        if h.point_left <= 0 {
            continue;
        }
        let pts = h.point_left;
        h.point_left = 0;
        match hero_archetype(h) {
            1 => h.attack_add += pts,
            2 => h.intel_add += pts,
            _ => {
                if pos_of.get(&h.uid).copied().unwrap_or(1) == 3 {
                    h.defence_add += pts;
                } else {
                    h.attack_add += pts;
                }
            }
        }
        n += 1;
    }
    n
}

pub(crate) fn interval(st: &AiState, now: u64) -> u64 {
    // 非活跃时段低频检查（真人离线时不会有任何动作）。
    if !is_awake(st, now) {
        return 240;
    }
    let base = match st.tier {
        1 => 45,
        3 => 20,
        _ => 30,
    };
    let jitter = (st.tier as u64 * 7 + st.member as u64 * 11) % 9;
    let v = base + jitter;
    if st.member > 0 { v * 7 / 10 } else { v }
}

/// 武将流派（AI 组队/加点/配技能的统一口径）：
/// 0=均衡 1=兵刃(菜刀) 2=谋略(法师)。判定用客户端 DB_hero 五维按 40 级
/// 加权（base + grow*40，纯静态数据，与上阵状态无关），单边高出 15% 才算偏科。
pub(crate) fn hero_archetype(h: &logic::Hero) -> i32 {
    let gd = GameData::get();
    let Some(b) = gd.battle_hero(h.hero_id) else {
        return 0;
    };
    let a = b.attack_base + b.attack_grow * 40;
    let i = b.intel_base + b.intel_grow * 40;
    if a > i * 115 / 100 {
        1
    } else if i > a * 115 / 100 {
        2
    } else {
        0
    }
}

/// 卡面战力分：等级为主，进阶/品质加成。决定谁是队伍核心。
pub(crate) fn card_score(gd: &GameData, h: &logic::Hero) -> i32 {
    let quality = gd.hero(h.hero_id).map(|b| b.quality).unwrap_or(0);
    h.level + h.advance * 5 + quality * 3
}

/// 阵上编制（AI 学官方作业）：
///   1. 官方预设优先：DB_team 每武将最多 10 套官方 大营/中军/前锋 组合，
///      AI 卡库凑齐一整队官方阵容就直接照抄（国家队/菜刀队等流派本质
///      就是官方预设的整队搭配，抄作业比自己随机配强）。
///   2. 没有官方组合可抄时按流派组队：菜刀队(3 兵刃)、谋略队(3 谋略)、
///      国家队(3 同国)；残卡按阵位规则补位——前锋放最硬的，大营放主力
///      输出，中军放剩余里最强的。
/// 阵位 = deploys slot：pos1=大营(后排/base) pos2=中军 pos3=前锋(front)。
/// locked_teams 里的队伍原样保留（在途行军的队伍动不得）；
/// 其余队伍只在「新排法总分更高」时重排，避免每次 tick 折腾。
pub(crate) fn auto_deploy(user: &mut UserCtx, locked_teams: &[i32]) {
    let gd = GameData::get();

    // 锁定队伍的槽位原样带走，锁定的武将不参与重排。
    let locked: Vec<(i32, i32)> = user
        .deploys
        .iter()
        .filter(|(s, _)| locked_teams.contains(&(s / 10)))
        .copied()
        .collect();
    let locked_uids: HashSet<i32> = locked.iter().map(|(_, u)| *u).collect();
    let locked_ids: HashSet<i32> = user
        .heroes
        .iter()
        .filter(|h| locked_uids.contains(&h.uid))
        .map(|h| h.hero_id)
        .collect();

    // 卡池：每武将取最强一张（同武将多张时留等级/进阶最高的）。
    let mut best_of: HashMap<i32, i32> = HashMap::new(); // hero_id -> uid
    let mut pool: Vec<(i32, i32, i32, i32, i32)> = Vec::new(); // (uid, hero_id, score, arch, country)
    for h in user
        .heroes
        .iter()
        .filter(|h| !locked_uids.contains(&h.uid))
    {
        let score = card_score(&gd, h);
        let keep = best_of
            .get(&h.hero_id)
            .and_then(|old| user.heroes.iter().find(|x| x.uid == *old))
            .map(|old| card_score(&gd, old))
            .unwrap_or(-1);
        if score > keep {
            best_of.insert(h.hero_id, h.uid);
        }
    }
    for (hero_id, uid) in &best_of {
        let Some(h) = user.heroes.iter().find(|h| h.uid == *uid) else {
            continue;
        };
        if locked_ids.contains(hero_id) {
            continue;
        }
        let country = gd.hero(h.hero_id).map(|b| b.country).unwrap_or(0);
        pool.push((*uid, *hero_id, card_score(&gd, h), hero_archetype(h), country));
    }
    pool.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.cmp(&b.1)));

    let mut taken: HashSet<i32> = HashSet::new(); // hero_id 已入队
    let mut target: Vec<(i32, i32)> = locked.clone(); // (slot, uid)

    // 空队伍编号（锁定队伍不再排）。
    let open_teams: Vec<i32> = (1..=3i32)
        .filter(|t| !locked_teams.contains(t))
        .collect();

    // 1) 官方预设整队：按核心卡战力从高到低找「三张都在卡库」的官方组合。
    let mut team_trios: Vec<[i32; 3]> = Vec::new(); // 每队 (大营uid, 中军uid, 前锋uid)
    let find_uid = |hid: i32, taken: &HashSet<i32>| {
        pool.iter()
            .find(|(_, id, _, _, _)| *id == hid && !taken.contains(id))
            .map(|(u, ..)| *u)
    };
    let core_ids: Vec<i32> = pool.iter().map(|(_, id, ..)| *id).collect();
    for core in core_ids {
        if taken.contains(&core) || team_trios.len() >= open_teams.len() {
            continue;
        }
        let Some(presets) = gd.team_presets(core) else {
            continue;
        };
        for [a, m, q] in presets {
            if team_trios.len() >= open_teams.len() {
                break;
            }
            let (Some(ua), Some(um), Some(uq)) = (find_uid(*a, &taken), find_uid(*m, &taken), find_uid(*q, &taken))
            else {
                continue;
            };
            team_trios.push([ua, um, uq]);
            for hid in [*a, *m, *q] {
                taken.insert(hid);
            }
            break;
        }
    }

    // 2) 流派整队：菜刀(兵刃×3) > 谋略(谋略×3) > 国家队(同国×3)。
    let rest: Vec<&(i32, i32, i32, i32, i32)> = pool
        .iter()
        .filter(|(_, id, _, _, _)| !taken.contains(id))
        .collect();
    let mut groups: Vec<Vec<i32>> = vec![Vec::new(); 4]; // [0]=均衡 [1]=兵刃 [2]=谋略 [3]=暂存
    for (uid, _, _, arch, _) in &rest {
        if *arch == 1 || *arch == 2 {
            groups[*arch as usize].push(*uid);
        }
    }
    for arch in [1usize, 2] {
        if groups[arch].len() >= 3 && team_trios.len() < open_teams.len() {
            let trio: Vec<i32> = groups[arch].drain(..3).collect();
            team_trios.push([trio[0], trio[1], trio[2]]);
            for uid in trio {
                if let Some(h) = user.heroes.iter().find(|h| h.uid == uid) {
                    taken.insert(h.hero_id);
                }
            }
        }
    }
    if team_trios.len() < open_teams.len() {
        // 国家队：同国 3 张（从剩余卡里找最多的国家）。
        let mut by_country: HashMap<i32, Vec<i32>> = HashMap::new();
        for (uid, _, _, _, country) in &rest {
            if *country > 0 && !groups.iter().any(|g| g.contains(uid)) {
                by_country.entry(*country).or_default().push(*uid);
            }
        }
        if let Some((_, uids)) = by_country
            .iter()
            .filter(|(_, v)| v.len() >= 3)
            .max_by_key(|(_, v)| v.len())
        {
            let trio: Vec<i32> = uids[..3].to_vec();
            team_trios.push([trio[0], trio[1], trio[2]]);
            for uid in trio {
                if let Some(h) = user.heroes.iter().find(|h| h.uid == uid) {
                    taken.insert(h.hero_id);
                }
            }
        }
    }

    // 3) 残卡补位：凑满 3 张才成队（不足 3 张的零头留在卡库当进阶素材）。
    //    队内前锋放最硬的（defence base+grow*40），大营放输出最高的
    //    （按流派攻/智），中军兜底。
    let mut leftover: Vec<(i32, i32, i32, i32, i32)> = pool
        .iter()
        .filter(|(_, id, _, _, _)| !taken.contains(id))
        .cloned()
        .collect();
    while leftover.len() >= 3 && team_trios.len() < open_teams.len() {
        let trio: Vec<(i32, i32, i32, i32, i32)> = leftover.drain(..3).collect();
        let hard_first = trio
            .iter()
            .max_by_key(|(_, hid, ..)| {
                gd.battle_hero(*hid)
                    .map(|b| b.defence_base + b.defence_grow * 40)
                    .unwrap_or(0)
            })
            .map(|(u, ..)| *u);
        let carry_first = trio
            .iter()
            .max_by_key(|(_, hid, _, arch, _)| {
                let b = match gd.battle_hero(*hid) {
                    Some(b) => b,
                    None => return 0,
                };
                match *arch {
                    2 => b.intel_base + b.intel_grow * 40,
                    _ => b.attack_base + b.attack_grow * 40,
                }
            })
            .map(|(u, ..)| *u);
        let front = hard_first.unwrap_or(trio[0].0);
        let rear = carry_first.filter(|u| *u != front).unwrap_or_else(|| {
            trio.iter().map(|(u, ..)| *u).find(|u| *u != front).unwrap_or(front)
        });
        let mid = trio
            .iter()
            .map(|(u, ..)| *u)
            .find(|u| *u != front && *u != rear)
            .unwrap_or(rear);
        team_trios.push([rear, mid, front]);
    }

    // 落位：open_teams 依序放新队，锁定队伍不动。
    for (t, trio) in open_teams.iter().zip(team_trios.iter()) {
        for (pos, uid) in trio.iter().enumerate() {
            target.push((t * 10 + pos as i32 + 1, *uid));
        }
    }

    // 总分比较：官方整队 +100/队，国家队(同国) +30，同流派 +20，卡面战力求和。
    // 只有新排法严格更高才重排，避免每 tick 折腾。
    let arrangement_score = |deploys: &[(i32, i32)]| -> i32 {
        let mut total = 0;
        for t in 1..=3i32 {
            let trio: Vec<i32> = deploys
                .iter()
                .filter(|(s, _)| s / 10 == t)
                .map(|(_, u)| *u)
                .collect();
            if trio.is_empty() {
                continue;
            }
            let cards: Vec<&logic::Hero> = trio
                .iter()
                .filter_map(|u| user.heroes.iter().find(|h| h.uid == *u))
                .collect();
            total += cards.iter().map(|h| card_score(&gd, h)).sum::<i32>();
            let ids: Vec<i32> = cards.iter().map(|h| h.hero_id).collect();
            let preset_hit = ids.iter().any(|id| {
                gd.team_presets(*id).map(|ps| {
                    ps.iter().any(|p| p.iter().all(|x| ids.contains(x)))
                }).unwrap_or(false)
            });
            if preset_hit {
                total += 100;
            }
            let countries: HashSet<i32> = cards
                .iter()
                .map(|h| gd.hero(h.hero_id).map(|b| b.country).unwrap_or(0))
                .collect();
            if countries.len() == 1 {
                total += 30;
            }
            let archs: HashSet<i32> = cards.iter().map(|h| hero_archetype(h)).collect();
            if archs.len() == 1 && !archs.contains(&0) {
                total += 20;
            }
        }
        total
    };
    if arrangement_score(&target) > arrangement_score(&user.deploys) {
        // target 已含锁定槽位的原样拷贝，整体替换即可（不能 retain+extend，
        // 那会把锁定槽写两遍，客户端同格画两张卡）。
        user.deploys = target;
    }
}

/// 选「平均等级最低」的队伍扫荡：哪队弱练哪队，所有阵上卡都能拿到经验。
pub(crate) fn weakest_army(user: &UserCtx) -> i32 {
    let mut best = 1;
    let mut best_avg = i32::MAX;
    for t in 1..=3i32 {
        let hs = logic::army_heroes(user, t);
        if hs.is_empty() {
            continue;
        }
        let sum: i32 = hs
            .iter()
            .map(|uid| {
                user.heroes
                    .iter()
                    .find(|h| h.uid == *uid)
                    .map(|h| h.level)
                    .unwrap_or(0)
            })
            .sum();
        let avg = sum / hs.len() as i32;
        if avg < best_avg {
            best_avg = avg;
            best = t;
        }
    }
    best
}

pub(crate) fn fill_troops(user: &mut UserCtx, now: u32) -> bool {
    let bing = user.build_level(30);
    let mut reqs: Vec<(i32, i32)> = Vec::new();
    for h in &user.heroes {
        if h.state != 0 {
            continue;
        }
        let max = logic::hero_max_hp(h, bing);
        let cur = logic::hero_eff_hp(h, max);
        if max > cur {
            reqs.push((h.uid, (max - cur).min(2000)));
        }
    }
    if reqs.is_empty() {
        return false;
    }
    let (ok, _) = user.start_conscript(now, &reqs);
    if ok {
        for h in user.heroes.iter_mut() {
            if h.state == 1 {
                h.recruit_end = now;
            }
        }
        user.finish_conscript_if_due(now + 1);
    }
    ok
}

pub(crate) fn owned_wids(dir: &str) -> HashSet<i32> {
    let mut set = HashSet::new();
    for line in store::read_chars(&format!("{dir}/characters.txt")).lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 9 || f[0].starts_with('#') {
            continue;
        }
        for part in f[8].split(';') {
            if let Some(w) = part.split(':').next().and_then(|s| s.parse::<i32>().ok()) {
                set.insert(w);
            }
        }
    }
    set
}

/// AI 的 army_id：与真人的队伍 id（1..N）不重叠，避免 fieldArmyData 键冲突。
pub(crate) fn ai_army_id(uid: u32) -> i32 {
    900_000 + uid as i32
}

/// 把 AI 的在途行军同步到 Shared.field_armies（2008 packet[4] 的数据源）。
/// AI 没有连接线程，不能像真人那样由 send_attr_refresh 顺带刷新，
/// 必须在 tick 里显式登记/清除，否则镜头附近的真人看不到 AI 打地。
pub(crate) fn sync_ai_field_army(handle: &Arc<AiHandle>, account: &str, user: &UserCtx, st: &AiState, now: u64) {
    let mut list: Vec<logic::FieldArmy> = Vec::new();
    let owned: HashSet<i32> = user.lands.iter().map(|(w, _, _)| *w).collect();
    // 去程：主城 → 目标地，客户端画 state=1（chuzhenging）的行军箭头。
    // 目标若已归自己（如同公会其他队伍先占下），就别再画出去程，
    // 否则地图上会凭空多出一支打自己地的队伍。
    if let Some((wid, due, army_id)) = st.march {
        if !owned.contains(&wid) {
            list.push(logic::FieldArmy {
                army_id,
                state: 1,
                user_id: user.user_id as i32,
                wid_from: user.city_wid(),
                wid_to: wid,
                begin: due.saturating_sub(logic::AI_MARCH_SECONDS) as u32,
                end: due as u32,
            });
        }
    }
    // 返程：刚打下的地 → 主城。客户端（ArmySign）只对 state=1（chuzhenging）
    // 画行军虚线/部队/倒计时；state=4（returning）的 AI 行军不会显示。
    // 所以返程复用 state=1，靠 wid_from/wid_to 反向来表达「返回」。
    //
    // 起点必须**仍是自己的地**：AI 满领地时会主动放弃最差的一块
    // （abandon#），也可能被其他玩家抢走；此时 st.ret 还指着那块地，
    // 客户端就会画出一条「从一块不属于自己的野地出发」的箭头 ——
    // 这正是「不连地出征」的来源。这里直接把这种返程过滤掉。
    if let Some((wid, due, army_id)) = st.ret {
        if now < due && owned.contains(&wid) {
            list.push(logic::FieldArmy {
                army_id,
                state: 1,
                user_id: user.user_id as i32,
                wid_from: wid,
                wid_to: user.city_wid(),
                begin: due.saturating_sub(logic::AI_MARCH_SECONDS) as u32,
                end: due as u32,
            });
        }
    }
    handle.shared.set_field_armies(account, list);
}

/// 把 AI 托管的在途行军同步进 user.marches：客户端画「自己的」部队只认
/// 90005 AttrArmy（ArmyOcc 按 slot 匹配），2008 packet[4] 只给旁观者看。
/// 不登记的话，被托管的真实账号在自己的地图上永远看不到 AI 队伍跑动
/// （别人却能看到，正是「ai 盟友可见、自己不可见」的根因）。
pub(crate) fn sync_host_marches(handle: &Arc<AiHandle>, user: &mut UserCtx, st: &AiState, now: u64) {
    // ai_ 存档号没有自己的客户端，只有真实账号需要。
    if user.account.starts_with("ai_") {
        return;
    }
    let ai_army = ai_army_id(user.user_id);
    // 先清掉上一轮的 AI 条目，再按当前状态重建。
    user.marches.retain(|m| m.army_id != ai_army);
    // 与 sync_ai_field_army 同一套口径：行军起点/目标必须还是自己的地，
    // 否则放弃/易主后会画出「从野地出发」的假箭头。
    let owned: HashSet<i32> = user.lands.iter().map(|(w, _, _)| *w).collect();
    let item = if let Some((wid, due, _)) = st.march {
        (!owned.contains(&wid)).then_some((wid, 0u8, due))
    } else if let Some((wid, due, _)) = st.ret {
        (due > now && owned.contains(&wid)).then_some((wid, 1u8, due))
    } else {
        None
    };
    // 没有托管行军（或 5 个槽位都被真人占满）时清单为空，清掉 Shared 残留，
    // 否则客户端会一直画着已归队的队伍。
    let new_list: Vec<logic::MarchState> = match item {
        Some((wid, phase, due)) => {
            // AttrArmy 的 occ 只覆盖 1..=5 支队伍，选一个真人没占用的 slot。
            match (1..=5).find(|s| !user.marches.iter().any(|m| m.slot == *s)) {
                Some(slot) => {
                    let m = logic::MarchState {
                        wid,
                        army_id: ai_army,
                        slot,
                        phase,
                        due,
                    };
                    user.marches.push(m);
                    vec![m]
                }
                None => Vec::new(),
            }
        }
        None => Vec::new(),
    };
    // 关键：AI 在独立线程的 UserCtx 上跑，连接线程的 user.marches 里没有
    // 这条行军。90005 AttrArmy 由连接线程生成，必须从 Shared 合并，
    // 被托管的账号自己才能看到 AI 队伍跑动。
    let old = handle.shared.host_marches(&user.account);
    let changed = old != new_list;
    handle.shared.set_host_marches(&user.account, new_list.clone());
    // 变化时立刻通知连接线程补推 90005（不用等最长 30s 的心跳）。
    if changed {
        handle.shared.mark_host_dirty(&user.account);
    }
    // 诊断用：确认「自己能看到」这条通道（90005 AttrArmy）确实登记了 occ。
    if let Some(m) = new_list.first() {
        log_line(&format!(
            "[ai] host {} self-view occ slot={} wid={} phase={} due={}",
            user.account, m.slot, m.wid, m.phase, m.due
        ));
    }
}

/// 满领地时挑一块要放弃的地：等级最低；同级里挑离主城最远的（换掉外侧
/// 低级地不破坏内侧连片）；主城九宫格绝不放（主城样式/「创建势力」判定
/// 依赖它们）；已经在放弃倒计时中的不再选。
pub(crate) fn lowest_land_to_abandon(user: &UserCtx, dir: &str) -> Option<i32> {
    // 进行中任务的圈内地不参与换地：圈内地是任务推进的根据地，
    // 被成长逻辑放弃会让玩家看到「占了的地问空消失」。
    let ops = crate::flow::guild_operation::load(dir);
    let op_areas: Vec<&crate::flow::guild_operation::Op> = ops
        .iter()
        .filter(|o| o.guild_id == user.guild_id)
        .collect();
    let mut best: Option<(i32, i32, i32)> = None; // (level, dist, wid)
    for (w, _, del) in &user.lands {
        if *del != 0 {
            continue;
        }
        // 要塞地块（本人或盟友的，建成或在建）绝不能丢：要塞跟着地走，
        // 地一丢要塞就作废，任务个人配额跟着卡死（11-27 op9 ai_0006 实测）。
        if crate::flow::fort::level_of(dir, *w).is_some() || crate::flow::fort::is_building(dir, *w) {
            continue;
        }
        if op_areas.iter().any(|o| o.in_area(*w)) {
            continue;
        }
        let x = w / 10000;
        let y = w % 10000;
        if (x - user.city_x).abs() <= 1 && (y - user.city_y).abs() <= 1 {
            continue;
        }
        let lv = land::land_def(*w).level;
        let dist = (x - user.city_x).abs() + (y - user.city_y).abs();
        let better = match best {
            None => true,
            Some((blv, bdist, _)) => lv < blv || (lv == blv && dist > bdist),
        };
        if better {
            best = Some((lv, dist, *w));
        }
    }
    best.map(|(_, _, w)| w)
}

pub(crate) fn try_conquer(user: &UserCtx, dir: &str, cap_level: i32, now: u64) -> Option<i32> {
    // 自己这队能打多硬的守军：按上阵卡当前兵力估算，避免一直撞打不过的 7 级地
    // （旧实现失败也返回 Some，日志永远 conquer#，领地一直不涨）。
    let (cards, _, _) = logic::attacker_cards(user, 1);
    let power: i32 = cards.iter().map(|c| c.hp_before).sum();
    let occupied = owned_wids(dir);

    // 领地必须从主城连片扩张：只把「主城 + 已有领地」的八邻域当作可打目标，
    // 绝不跳过打不过的高级地到十几格外去占低级飞地（那在地图上是凭空冒出来的）。
    // 周边没有能打的地时返回 None，交给外层练级分支提升武将等级后再来。
    let mut frontier: Vec<(i32, i32)> = Vec::new(); // (x, y)
    let mut origins: Vec<(i32, i32)> = vec![(user.city_x, user.city_y)];
    origins.extend(user.lands.iter().map(|(w, _, _)| (w / 10000, w % 10000)));
    for (ox, oy) in origins {
        for dx in -1i32..=1 {
            for dy in -1i32..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let (x, y) = (ox + dx, oy + dy);
                if x >= 1 && y >= 1 {
                    frontier.push((x, y));
                }
            }
        }
    }
    frontier.sort_unstable();
    frontier.dedup();

    let mut cands: Vec<(i32, i32, i32)> = Vec::new(); // (wid, level, garrison)
    for (x, y) in frontier {
        let wid = x * 10000 + y;
        if occupied.contains(&wid) || user.lands.iter().any(|(w, _, _)| *w == wid) {
            continue;
        }
        if crate::game::world::is_city(wid) || crate::game::world::is_city_area(wid) {
            continue;
        }
        // 特殊地形（水面/山体）不可占领：客户端标题就是「特殊地形，不可占领」。
        if land::is_special(wid) {
            continue;
        }
        let def = land::land_def(wid);
        if def.level >= 1 && def.level <= cap_level {
            cands.push((wid, def.level, def.garrison_hp));
        }
    }
    if cands.is_empty() {
        return None;
    }
    // 优先打「打得过且等级高」的；全打不过就挑守军最少的练手。
    let mut beatable: Vec<(i32, i32, i32)> = cands
        .iter()
        .copied()
        .filter(|(_, _, g)| *g <= power * 3 / 2)
        .collect();
    beatable.sort_by_key(|(w, l, _)| (-(*l), *w));
    let pool = if beatable.is_empty() {
        cands.sort_by_key(|(w, _, g)| (*g, *w));
        &cands
    } else {
        &beatable
    };
    let pick = (now as usize + user.user_id as usize) % pool.len().min(3);
    // 只选目标，不在这里结算：登记成在途行军，到期才打。这样地图上能看到
    // AI 的部队从主城移动到目标地，而不是地块毫无过程地突然易主。
    Some(pool[pick].0)
}

/// 对指定 wid 打一场（逐波）并占地；返回是否最终占领。
/// 目标地块与主城/任一已有领地八邻域接壤，或与任一联盟成员领地（蓝地）
/// 接壤——蓝地接壤即可直接出兵占领，不必从自己领地一格格爬。
pub(crate) fn land_adjacent_to_owned(user: &UserCtx, wid: i32) -> bool {
    let (tx, ty) = (wid / 10000, wid % 10000);
    let touches = |(ox, oy): (i32, i32)| {
        (tx - ox).abs() <= 1 && (ty - oy).abs() <= 1 && !(tx == ox && ty == oy)
    };
    if touches((user.city_x, user.city_y)) {
        return true;
    }
    user.lands
        .iter()
        .any(|(w, _, _)| touches((w / 10000, w % 10000)))
}

/// 联盟成员（蓝地）的占领地块集合：与蓝地接壤的空地可直接出兵占领。
pub(crate) fn guild_ally_lands(dir: &str, gid: i32) -> HashSet<i32> {
    let map = crate::flow::guild_operation::lands_by_uid(dir);
    let mut out = HashSet::new();
    for m in crate::game::guild::members_of(dir, gid) {
        if let Some(l) = map.get(&m.uid) {
            out.extend(l.iter().copied());
        }
    }
    out
}

/// wid 是否与任一联盟成员领地八邻域接壤。
pub(crate) fn land_adjacent_to_ally(user: &UserCtx, dir: &str, wid: i32) -> bool {
    if user.guild_id <= 0 {
        return false;
    }
    let (tx, ty) = (wid / 10000, wid % 10000);
    guild_ally_lands(dir, user.guild_id).iter().any(|&w| {
        let (ox, oy) = (w / 10000, w % 10000);
        (tx - ox).abs() <= 1 && (ty - oy).abs() <= 1 && !(tx == ox && ty == oy)
    })
}

pub(crate) fn conquer_wid(user: &mut UserCtx, dir: &str, wid: i32, now: u64) -> bool {
    // 城池本体/城墙码头附属格不可作为普通地块占领。
    if crate::game::world::is_city(wid) || crate::game::world::is_city_area(wid) {
        return false;
    }
    // 最终闸门：特殊地形（水面/山体）不可占领。
    if land::is_special(wid) {
        return false;
    }
    // 最终闸门：任何占地路径都必须接壤（自家或联盟蓝地），杜绝隔空/凭空占领。
    if !land_adjacent_to_owned(user, wid) && !land_adjacent_to_ally(user, dir, wid) {
        return false;
    }
    let waves = land::land_def(wid).garrison_armies.len().max(1);
    let mut next_id = user.battles.iter().map(|b| b.battle_id).max().unwrap_or(0) + 1;
    let mut won_all = true;
    for wave in 0..waves {
        let mut rec = user.settle_battle(now as u32, 1, wid, wave);
        rec.battle_id = next_id;
        next_id += 1;
        logic::append_battle(dir, &user.account, &rec);
        let won = rec.won;
        user.battles.push(rec);
        if !won {
            won_all = false;
            break;
        }
    }
    if !won_all {
        return false;
    }
    if !user.lands.iter().any(|(w, _, _)| *w == wid) {
        // AI 打地附带 1 小时免战：客户端会在这块地上画免战盾牌 + 倒计时，
        // 玩家扫荡/攻击它会被「免战期间不能扫荡土地」挡住。
        user.lands.push((wid, (now + AI_CONQUER_PROTECT) as u32, 0));
    }
    user.level = user.level.max(1 + user.lands.len() as i32 / 2);
    true
}
