// AI 盟管/成员的作战任务执行层。
//
// 与人类共用同一份 guild_operation 数据：AI 不做第二套状态，只按
// 参与范围、时限、要塞/队伍门槛读取任务，再决定绑定、建要塞或出征。
use crate::flow::guild_operation::{self, Op, KIND_CITY, STATE_EXECUTING, STATE_WAITING_ATTACK};
use crate::logic::UserCtx;

#[derive(Clone, Debug)]
pub struct AiConfig {
    pub enabled: bool,
    pub dry_run: bool,
    pub guilds: Vec<i32>, // 空表示所有 AI 当会长的公会
    pub max_active: usize,
}

fn config_path(dir: &str) -> String {
    format!("{dir}/guild_ai_config.txt")
}

pub fn config(dir: &str) -> AiConfig {
    let mut c = AiConfig {
        enabled: true,
        dry_run: true,
        guilds: Vec::new(),
        max_active: 2,
    };
    let Ok(text) = std::fs::read_to_string(config_path(dir)) else {
        return c;
    };
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else {
            continue;
        };
        let v = v.trim();
        match k.trim() {
            "enabled" => c.enabled = v == "1" || v == "true",
            "dry_run" => c.dry_run = v == "1" || v == "true",
            "max_active" => c.max_active = v.parse().unwrap_or(2),
            "guilds" => {
                c.guilds = v
                    .split(',')
                    .filter_map(|x| x.trim().parse().ok())
                    .collect();
            }
            _ => {}
        }
    }
    c
}

pub fn allowed(c: &AiConfig, gid: i32) -> bool {
    c.enabled && (c.guilds.is_empty() || c.guilds.contains(&gid))
}

fn dist(a: i32, b: i32) -> i32 {
    let (ax, ay) = (a / 10000, a % 10000);
    let (bx, by) = (b / 10000, b % 10000);
    (ax - bx).abs().max((ay - by).abs())
}

/// AI 盟管选目标：阶段目标城优先，其次本州最近的非本会城池。
pub fn pick_target(dir: &str, user: &UserCtx, now: u64) -> Option<(i32, u8)> {
    if let Some(c) = crate::game::world::phase_target_city(dir, user.region, now) {
        if dist(c.wid, user.city_wid()) <= 60 && crate::game::world::state(dir, c.wid).owner != user.guild_id
        {
            return Some((c.wid, KIND_CITY));
        }
    }
    let mut best: Option<(i32, i32)> = None;
    for c in crate::game::world::cities().values() {
        if c.region != user.region {
            continue;
        }
        if crate::game::world::state(dir, c.wid).owner == user.guild_id {
            continue;
        }
        let d = dist(c.wid, user.city_wid());
        if d <= 50 && best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((c.wid, d));
        }
    }
    best.map(|(wid, _)| (wid, KIND_CITY))
}

/// 为 AI 盟管生成一份可直接 create 的任务草案（不含 mark_id）。
pub fn plan(dir: &str, user: &UserCtx, now: u64) -> Option<Op> {
    let (wid, kind) = pick_target(dir, user, now)?;
    let members = crate::game::guild::members_of(dir, user.guild_id)
        .iter()
        .filter(|m| m.uid >= crate::game::ai::AI_UID_BASE)
        .count() as u32;
    Some(Op {
        guild_id: user.guild_id,
        kind,
        creator_uid: user.user_id,
        creator_ai: true,
        anchor_wid: wid,
        targets: vec![wid],
        scope: guild_operation::SCOPE_ALL,
        radius: 15,
        fort_total: 2,
        fort_main: 1,
        fort_reserve: 1,
        fort_min_level: 1,
        // 工期与真实建塞对齐：Lv1 要塞要建 3600s，再留占地行军余量，
        // 否则 deadline 先到，要塞永远建不完（任务按失败口径走）。
        build_deadline: now + 4500,
        attack_start: now + 5400,
        attack_end: now + 7200,
        main_per: 1,
        siege_per: 1,
        main_total: members.clamp(1, 4),
        siege_total: members.clamp(1, 3),
        min_troops: 1000,
        min_main_attack: 30,
        min_main_intel: 20,
        min_main_power: 60,
        min_siege: 10,
        min_siege_troops: 800,
        state: guild_operation::STATE_RECRUITING,
        ..Default::default()
    })
}

pub fn active(dir: &str, gid: i32) -> Vec<Op> {
    guild_operation::for_guild(dir, gid)
        .into_iter()
        .filter(|o| o.is_active())
        .collect()
}

#[derive(Clone, Debug)]
pub enum Step {
    BindFort { op: i32, wid: i32, role: u8 },
    BuildFort { op: i32, wid: i32 },
    DemolishFort { wid: i32 },
    BindTeam { op: i32, team: i32, role: u8 },
    MarchToArea { op: i32, wid: i32 },
    Attack { op: i32, wid: i32, team: i32, role: u8 },
    None,
}

/// 任务圈定向占地（围城口径）：候选 = 与「自己领地或联盟成员蓝地」八邻域
/// 接壤的空地，排序 = 离锚点最近优先 → 等级最低。贴身圈地（距锚点 ≤4 格，
/// 围着目标城建塞的位置）允许打到自身能力上限的等级；远距离只打 Lv1~3，
/// 杜绝跑十万八千里射 4 级以上硬地。
/// `occupied` = 全服已占地 + 其他 AI 成员已锁定的在途目标（防多支部队射重）。
fn pick_op_march(
    dir: &str,
    user: &crate::logic::UserCtx,
    op: &Op,
    occupied: &std::collections::HashSet<i32>,
    ally: &std::collections::HashSet<i32>,
    cap: i32,
) -> Option<i32> {
    let (ax, ay) = (op.anchor_wid / 10000, op.anchor_wid % 10000);
    let mut origins: Vec<(i32, i32)> = vec![(user.city_x, user.city_y)];
    origins.extend(user.lands.iter().map(|(w, _, _)| (w / 10000, w % 10000)));
    origins.extend(ally.iter().map(|w| (w / 10000, w % 10000)));
    let mut frontier: Vec<i32> = Vec::new();
    for (ox, oy) in origins {
        for dx in -1i32..=1 {
            for dy in -1i32..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let (x, y) = (ox + dx, oy + dy);
                if x >= 1 && y >= 1 {
                    frontier.push(x * 10000 + y);
                }
            }
        }
    }
    frontier.sort_unstable();
    frontier.dedup();
    let mut best: Option<(i32, i32, i32, i32)> = None; // (dist, in_area, level, wid)
    for wid in frontier {
        if occupied.contains(&wid) || user.lands.iter().any(|(w, _, _)| *w == wid) {
            continue;
        }
        if crate::game::world::is_city(wid) || crate::game::world::is_city_area(wid) || crate::game::land::is_special(wid) {
            continue;
        }
        // 已有要塞（建成或在建，含他会的）的地不再作行军目标。
        if crate::flow::fort::level_of(dir, wid).is_some() || crate::flow::fort::is_building(dir, wid) {
            continue;
        }
        let (x, y) = (wid / 10000, wid % 10000);
        let d = (x - ax).abs().max((y - ay).abs());
        let def = crate::game::land::land_def(wid);
        // 围城口径：贴身（≤4 格）允许打到能力上限；远距离只打 Lv1~3。
        let lv_cap = if d <= 4 { cap } else { 3 };
        if def.level < 1 || def.level > lv_cap {
            continue;
        }
        // 最近距离优先：贴着目标城圈地，而不是挑远处的软地。
        let key = (d, op.in_area(wid) as i32, def.level, wid);
        let better = match best {
            None => true,
            Some(b) => key < b,
        };
        if better {
            best = Some(key);
        }
    }
    best.map(|(_, _, _, w)| w)
}

/// 单个 AI 成员每 tick 选一步：先把已有要塞/合格队伍挂进任务，再按任务出征。
/// `occupied` = 全服已占地块 + 其他 AI 成员已锁定的在途目标（防射重）；
/// `ally` = 联盟成员蓝地（接壤即可直接占领，不必一格格爬）。
pub fn member_step(
    dir: &str,
    user: &mut UserCtx,
    now: u64,
    occupied: &std::collections::HashSet<i32>,
    ally: &std::collections::HashSet<i32>,
    cap: i32,
) -> Step {
    if user.guild_id <= 0 {
        return Step::None;
    }
    let _ = crate::flow::fort::finish_for(dir, user.user_id, now);
    let mut ops = active(dir, user.guild_id);
    ops.retain(|o| guild_operation::is_participant(dir, o, user.user_id));
    ops.sort_by_key(|o| (o.state, o.attack_start));
    let Some(op) = ops.first() else {
        return Step::None;
    };

    // 1) 绑定合格队伍（每队只挂一次）。主/攻两种角色都按个人配额绑：
    //    每成员出 main_per 支主力队 + siege_per 支攻城队；全队该角色总数
    //    达到 total 上限或该角色配额为 0 时跳过——S1,0（1主0攻）以前在
    //    这里死循环：非攻城战只试绑攻城队，而攻城配额 0 永远绑不上，
    //    mt>=main_total 的 teams_ok 也永远不成立（11-27 op9 实测）。
    let q = crate::flow::army_eval::qualify(
        user,
        op.min_troops,
        op.min_main_attack,
        op.min_main_intel,
        op.min_main_power,
        op.min_siege_troops,
        op.min_siege,
        op.dual_role,
    );
    let binds = guild_operation::team_binds(dir, op.id);
    for role in [1u8, 2u8] {
        let (per, total) = if role == 1 {
            (op.main_per, op.main_total)
        } else {
            (op.siege_per, op.siege_total)
        };
        let pool = if role == 1 { &q.main } else { &q.siege };
        if per == 0
            || total == 0
            || binds.iter().filter(|b| b.role == role).count() as u32 >= total
            || binds
                .iter()
                .filter(|b| b.uid == user.user_id && b.role == role)
                .count() as u32
                >= per
        {
            continue;
        }
        if let Some(team) = pool.iter().find(|t| {
            !binds
                .iter()
                .any(|b| b.uid == user.user_id && b.team == **t && b.role == role)
        }) {
            return Step::BindTeam {
                op: op.id,
                team: *team,
                role,
            };
        }
    }

    // 2) 要塞：每成员口径——每人要在圈内「自己占领的地」上建满 主X/备Y 个
    //    自己的要塞；绑塞只认本人的要塞，敌人的/没占领的地上的不算。
    //    建塞位置取「离锚点最近的自己圈内空地」（最近可建要塞的位置）；
    //    圈内没地才向任务圈行军占地（Lv1~3、防射重、逐段推进）。
    //    build_deadline 已过就不再投入要塞动作（工期不够，建了也白建）。
    let fort_open = op.build_deadline == 0 || now < op.build_deadline;
    let my_lands: std::collections::HashSet<i32> =
        user.lands.iter().map(|(w, _, _)| *w).collect();
    let (mm, mr) = guild_operation::member_fort_counts(dir, op, user.user_id, &my_lands);
    let need = fort_open && (mm < op.fort_main || mr < op.fort_reserve);
    // 满编/超编就近整理（每成员口径）：圈内要塞超过配额就裁掉离锚点最远的；
    // 恰好满编但手里还有「严格更近」的圈内空地，就拆最远的一个挪过去。
    // 低于配额的（练塞中/重建中）走下面 need 分支，两边互不干扰。
    let quota = op.fort_main + op.fort_reserve;
    let area_forts: Vec<i32> = crate::flow::fort::of_guild(dir, user.guild_id)
        .into_iter()
        .filter(|f| f.owner_uid == user.user_id && op.in_area(f.wid))
        .map(|f| f.wid)
        .collect();
    if fort_open && quota > 0 && !area_forts.is_empty() {
        let (ax, ay) = (op.anchor_wid / 10000, op.anchor_wid % 10000);
        let dkey = |w: i32| (w / 10000 - ax).abs().max((w % 10000 - ay).abs());
        let farthest = area_forts.iter().copied().max_by_key(|w| dkey(*w));
        if area_forts.len() as u32 > quota {
            if let Some(fw) = farthest {
                return Step::DemolishFort { wid: fw };
            }
        }
        if area_forts.len() as u32 >= quota {
            let near_own = user
                .lands
                .iter()
                .filter(|(w, _, _)| {
                    op.in_area(*w)
                        && !crate::game::world::is_city(*w)
                        && !crate::game::world::is_city_area(*w)
                        && crate::flow::fort::level_of(dir, *w).is_none()
                        && !crate::flow::fort::is_building(dir, *w)
                })
                .map(|(w, _, _)| *w)
                .min_by_key(|w| dkey(*w));
            if let (Some(fw), Some(nw)) = (farthest, near_own) {
                if dkey(nw) < dkey(fw) {
                    return Step::DemolishFort { wid: fw };
                }
            }
        }
    }
    if need {
        let bound = guild_operation::fort_binds(dir, op.id);
        // 悬空塞恢复（最优先）：圈内要塞脚下地块已不属于自己（历史 abandon
        // 造成的孤塞，绑塞会 land_not_owned 卡死）——脚下地还未被别人占且能
        // 从自己/盟友蓝地直连夺回，就出兵夺回；被别人占了或四周无蓝地接壤
        // （孤格，永远夺不回）就拆掉，走下面「最近可建位置」重建。
        for f in crate::flow::fort::of_guild(dir, user.guild_id) {
            if f.owner_uid != user.user_id || !op.in_area(f.wid) || my_lands.contains(&f.wid) {
                continue;
            }
            let (fx, fy) = (f.wid / 10000, f.wid % 10000);
            let adj = |w: i32| -> bool {
                let (x, y) = (w / 10000, w % 10000);
                (x - fx).abs() <= 1 && (y - fy).abs() <= 1 && !(x == fx && y == fy)
            };
            let reachable = !occupied.contains(&f.wid)
                && (ally.iter().any(|w| adj(*w)) || user.lands.iter().any(|(w, _, _)| adj(*w)));
            if reachable {
                return Step::MarchToArea {
                    op: op.id,
                    wid: f.wid,
                };
            }
            return Step::DemolishFort { wid: f.wid };
        }
        // 绑塞：只绑本人名下、圈内、建成、达标、建在自己占领地上的要塞。
        for f in crate::flow::fort::of_guild(dir, user.guild_id) {
            if f.owner_uid != user.user_id || !op.in_area(f.wid) || f.state != 1 {
                continue;
            }
            if (f.level as u32) < op.fort_min_level {
                continue;
            }
            if !my_lands.contains(&f.wid) {
                continue;
            }
            if bound.iter().any(|b| b.wid == f.wid) {
                continue;
            }
            let role = if mm < op.fort_main { 1 } else { 2 };
            return Step::BindFort {
                op: op.id,
                wid: f.wid,
                role,
            };
        }
        // 最近可建位置要求（也管已开工的）：自己在圈内「在建中」（未建成、
        // 未绑塞）的要塞如果严格远于最近可建位置（自己的圈内空地或可直占
        // 的蓝地接壤空地），拆掉就近重建。只动在建的——建成/已绑的要塞是
        // 任务进度，不碰，防止反复拆建空转。
        let (ax, ay) = (op.anchor_wid / 10000, op.anchor_wid % 10000);
        let dist_key =
            |w: i32| (w / 10000 - ax).abs().max((w % 10000 - ay).abs());
        let my_building = crate::flow::fort::of_guild(dir, user.guild_id).into_iter().find(|f| {
            f.owner_uid == user.user_id && op.in_area(f.wid) && f.state != 1
        });
        if let Some(bf) = my_building {
            let near_own = user.lands.iter().filter(|(w, _, _)| {
                op.in_area(*w)
                    && !crate::game::world::is_city(*w)
                    && !crate::game::world::is_city_area(*w)
                    && crate::flow::fort::level_of(dir, *w).is_none()
                    && !crate::flow::fort::is_building(dir, *w)
            }).map(|(w, _, _)| *w).min_by_key(|w| dist_key(*w));
            let near_march = pick_op_march(dir, user, op, occupied, ally, cap);
            let near = match (near_own, near_march) {
                (Some(a), Some(b)) => {
                    if dist_key(a) <= dist_key(b) { Some(a) } else { Some(b) }
                }
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            };
            if let Some(nw) = near {
                if dist_key(nw) < dist_key(bf.wid) {
                    return Step::DemolishFort { wid: bf.wid };
                }
            }
        }
        // 我的圈内要塞（建成+在建）已够个人配额就不再新建，防止铺满自己的地。
        let my_forts = crate::flow::fort::of_guild(dir, user.guild_id)
            .iter()
            .filter(|f| f.owner_uid == user.user_id && op.in_area(f.wid))
            .count() as u32;
        if my_forts < op.fort_main + op.fort_reserve {
            // 服务端上限每人 5 个要塞：满了就先拆一个「圈外」的旧要塞腾名额
            // （圈内的拆了反而卡个人配额）。没有圈外可拆就原地等待。
            let my_all = crate::flow::fort::of_guild(dir, user.guild_id)
                .iter()
                .filter(|f| f.owner_uid == user.user_id)
                .count() as u32;
            if my_all >= 5 {
                if let Some(f) = crate::flow::fort::of_guild(dir, user.guild_id)
                    .iter()
                    .find(|f| f.owner_uid == user.user_id && !op.in_area(f.wid))
                {
                    return Step::DemolishFort { wid: f.wid };
                }
            }
            // 最近可建位置：自己的圈内空地 vs 能直接打下来的蓝地接壤空地，
            // 两条路都算离锚点距离，谁近走谁——不许蹲在远处老地上将就。
            let (ax, ay) = (op.anchor_wid / 10000, op.anchor_wid % 10000);
            let own_best = user
                .lands
                .iter()
                .filter(|(w, _, _)| {
                    op.in_area(*w)
                        && !crate::game::world::is_city(*w)
                        && !crate::game::world::is_city_area(*w)
                        && crate::flow::fort::level_of(dir, *w).is_none()
                        && !crate::flow::fort::is_building(dir, *w)
                })
                .min_by_key(|(w, _, _)| {
                    let (x, y) = (w / 10000, w % 10000);
                    ((x - ax).abs().max((y - ay).abs()), *w)
                });
            let march_best = pick_op_march(dir, user, op, occupied, ally, cap);
            let dist_key =
                |w: i32| (w / 10000 - ax).abs().max((w % 10000 - ay).abs());
            // 蓝地接壤空地严格更近就先出兵占（到站后下个 tick 在这块近地上建）；
            // 远距离限 Lv1~3，贴身 ≤4 格可打能力上限。
            match (own_best, march_best) {
                (Some((owid, _, _)), Some(mwid)) if dist_key(mwid) < dist_key(*owid) => {
                    return Step::MarchToArea { op: op.id, wid: mwid };
                }
                (Some((owid, _, _)), _) => {
                    return Step::BuildFort {
                        op: op.id,
                        wid: *owid,
                    };
                }
                (None, Some(mwid)) => {
                    return Step::MarchToArea { op: op.id, wid: mwid };
                }
                (None, None) => {}
            }
        }
    }

    // 3) 攻击窗口内出征：主力队打敌对玩家，攻城队打标记坐标。
    let war = op.kind == guild_operation::KIND_WAR;
    if matches!(op.state, STATE_WAITING_ATTACK | STATE_EXECUTING) && now >= op.attack_start {
        let main = q.main.iter().copied().find(|t| {
            binds
                .iter()
                .any(|b| b.uid == user.user_id && b.team == *t && b.role == 1)
        });
        let siege = q.siege.iter().copied().find(|t| {
            binds
                .iter()
                .any(|b| b.uid == user.user_id && b.team == *t && b.role == 2)
        });
        if war {
            // 战争：优先主力队，没绑上主力（如全配给攻城）就回退攻城队。
            if let Some(team) = main.or(siege) {
                return Step::Attack {
                    op: op.id,
                    wid: op.targets.first().copied().unwrap_or(op.anchor_wid),
                    team,
                    role: if main.is_some() { 1 } else { 2 },
                };
            }
        } else if let Some(team) = siege.or(main) {
            // 攻城/据点：优先攻城队；S1,0（0 攻城队）时用主力队攻城。
            if let Some(wid) = op.targets.first().copied() {
                return Step::Attack {
                    op: op.id,
                    wid,
                    team,
                    role: if siege.is_some() { 2 } else { 1 },
                };
            }
        }
    }
    Step::None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_switch_and_whitelist() {
        let d = crate::testutil::tmp("sd_aicfg");
        let _ = std::fs::create_dir_all(&d);
        let ds = d.to_str().unwrap();
        std::fs::write(
            config_path(ds),
            "enabled=1\ndry_run=0\nguilds=3,9\nmax_active=1\n",
        )
        .unwrap();
        let c = config(ds);
        assert!(c.enabled && !c.dry_run);
        assert_eq!(c.guilds, vec![3, 9]);
        assert_eq!(c.max_active, 1);
        assert!(allowed(&c, 9));
        assert!(!allowed(&c, 7));
        let _ = std::fs::remove_dir_all(&d);
    }
}
