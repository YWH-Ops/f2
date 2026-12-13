//! 原子执行层：一条游戏 TCP 包 → 一个命令的处理器。
//!
//! 从 `logic.rs` 整块搬出（原样保留全部注释与分支，行为零变化）。这里只做
//! 分发与就地执行；跨命令的编排在组合层（`guild_operation` / `fort` 等），
//! 包格式在 `wire`，会话在 `session`。
//!
//! 结构（S26–S45 拆完后的形态）：
//!   1. `match pkt.id`：登录 / 连接 / 心跳等**包级**分支留在这里；
//!   2. `wire::CG_JSON_CMD` 分支：结算到期（城建 / 放弃 / 征兵 / 重伤）→
//!      `let reply = match cmd.cmd_id { … }`（**每个臂一行**，全部落在
//!      `exec/arms/*.rs`）→ 把 `reply` 与 `CmdCtx` 里的推送意图交给
//!      `exec/deliver.rs::deliver()`。
//!   3. 回包顺序、`2008` 视野重推、心跳全表重推都在 `deliver`，不在本文件。

use std::net::{SocketAddr, TcpStream};

use crate::load::config::Config;
use crate::log::log_line;
use crate::logic::*;
use crate::session::Session;
use crate::exec::ctx::CmdCtx;
use crate::exec::wire::{self, JsonCmd, Packet};

pub(crate) fn dispatch(
    s: &mut TcpStream,
    peer: &SocketAddr,
    cfg: &Config,
    shared: &Shared,
    user: &mut UserCtx,
    stat: &mut Session,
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
            // 鉴权层判定：AI 号不接受真人登录（防止顶号/改档）。
            if let Err(deny) = crate::auth::policy::check_login(&account, false) {
                log_line(&format!(
                    "[{peer}] CLAskLogin rejected: {account:?} {}",
                    deny.reason()
                ));
                return Ok(());
            }
            if !account.is_empty() {
                shared.remember(&account);
            }
            user.load(&account, &cfg.data_dir, cfg);
            // 封禁账号到这里才拿得到状态（banned 存在 characters.txt 第 12 列）：
            // 直接不回 LCRetCharLogin，客户端停在登录失败，不进入世界。
            if !account.is_empty() {
                if let Err(deny) = crate::auth::policy::check_login(&account, user.banned) {
                    log_line(&format!(
                        "[{peer}] CLAskLogin rejected: account={account} {}",
                        deny.reason()
                    ));
                    return Ok(());
                }
            }
            log_line(&format!(
                "[{peer}] CLAskLogin login_info={info:?} account={} has_char={} name={:?} region={} guide={}",
                user.account, user.has_char, user.name, user.region, user.guide
            ));
            send(s, peer, lc_ret_char_login(cfg, user))?;
        }
        wire::CG_CONNECT => {
            let hex: String = pkt.body.iter().map(|b| format!("{b:02x}")).collect();
            log_line(&format!("[{peer}] CGConnect body={hex}"));
            // 只有这条长连接算「游戏内」，托管行军的补推只发给它。
            stat.game = true;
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
                // 切号/重登时客户端 onPacketLogin 已移除 cmd=1 的 PlayerAttr
                // 回调，Msg.Login 里那份全量属性会被静默丢弃（pb.rs 注释）。
                // 只靠 cmd 1 的话 AttrHero/AttrArmy 会残留上一个账号的数据：
                // 队伍卡按 baseHeroUid 取英雄取到旧账号的卡（名字/兵力对不上），
                // 取不到就回退成 BLADE OF W... 默认占位卡 —— 表现为「主城的
                // 队伍一会一个样」。这里补推一次 90005 全量属性，
                // AttrChangeUtil 用 upsert 覆盖当前账号的英雄/队伍行。
                let _ = send_attr_refresh(s, peer, shared, user);
                // 真人登录也回写公会成员势力值：AI 每次行动都调 sync_member，
                // 真人若不回写，公会列表里 AI 的 valMight 在更新、真人恒为旧值，
                // 两列不可比。这里用同一口径（forces_power + 现有武勋）。
                if user.guild_id > 0 {
                    let merit = crate::game::guild::member_of(&cfg.data_dir, user.guild_id, user.user_id)
                        .map(|m| m.donate_weekly)
                        .unwrap_or(0);
                    crate::game::guild::sync_member(
                        &cfg.data_dir,
                        user.guild_id,
                        user.user_id,
                        user.forces_power() as u32,
                        merit,
                    );
                }
                for (push_cmd, push_json) in pushes_for(90003, cfg) {
                    // 2008 必须带 fog 串：客户端只在收到非空 fog 时才标记迷雾、
                    // 画视野线（fog_line）与视野中心（FOGCENTER）。模板里的 fog
                    // 是空的，登录首帧若用模板，玩家进来就是「没有任何视野」。
                    let push_json = if push_cmd == 2008 {
                        let armies: Vec<FieldArmy> =
                            shared.field_armies().into_iter().map(|(_, f)| f).collect();
                        world_view_rect_json(user, cfg, default_view_rect(user), &armies)
                    } else {
                        substitute(&push_json, user, cfg)
                    };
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
                        crate::game::exercise::write_state(&cfg.data_dir, &user.account, &user.exercise);
                    }
                    let rows = crate::game::exercise::rows_json(user, &user.exercise);
                    let gp = JsonCmd {
                        cmd_id: 90005,
                        json: rows.clone().into_bytes(),
                        pb: Vec::new(),
                    };
                    log_line(&format!("[{peer}] -> login push GCJsonCmd cmd=90005 (exercise)"));
                    log_line(&format!("[{peer}] EXROWS {}", &rows[..rows.len().min(500)]));
                    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                    if let Some(rep) = crate::game::exercise::exercise_report_push(user) {
                        send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&rep)))?;
                    }
                }
                // 地面事件表（Tb_user_field_event）：登录即刷一次并推，
                // 否则要等第一个心跳（30s）地图上才开始出现经验箱/卡包。
                crate::game::event::refresh(
                    &cfg.data_dir,
                    &user.account,
                    &user.lands,
                    user.city_x,
                    user.city_y,
                    unix_now(),
                );
                {
                    let evs = crate::game::event::load(&cfg.data_dir, &user.account);
                    let row = crate::game::event::row_json(user.user_id, &evs);
                    let gp = JsonCmd {
                        cmd_id: 90005,
                        json: row.clone().into_bytes(),
                        pb: Vec::new(),
                    };
                    log_line(&format!("[{peer}] -> login push GCJsonCmd cmd=90005 (field_event)"));
                    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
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
            let mut cx = CmdCtx::default();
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
            // reply 后是否再推一次 cmd 90005 attr 刷新（见 CmdCtx 字段注释）。
            cx.refresh_attr = conscript_done;
            // 重伤到期：客户端 getHeroStateInArmy 只判 hurtEndTime != 0，
            // 不比较时间，所以到点必须由服务端清零，否则卡片永远红着「重伤」。
            if user.clear_hurt_if_due(now_u32()) {
                user.save(&cfg.data_dir);
                cx.refresh_attr = true;
                log_line(&format!("[{peer}] hero hurt ended -> state back to normal"));
            }
            let reply = match cmd.cmd_id {
                // MINI_MAP_WORLD_INFO / MINI_MAP_REGION_INFO：
                // 大地图“我方势力/公会作战”里的成员蓝点依赖 262 的
                // unionMemberList，原先落到通用分支只回 {"result":0}，
                // 客户端 data[2] 不存在，drawUnionMemberNode 一个点都画不出来。
                261 => crate::exec::arms::world_map(cfg),
                262 => crate::exec::arms::region_map(user, cfg, &text),
                263 => crate::exec::arms::ally_map(user, cfg),
                // 改名 3 → `exec/arms/character.rs::rename`（S41）。
                3 => crate::exec::arms::character::rename(cfg, user, &text),
                // 创建角色 2 → `exec/arms/character.rs::create`（S41）。
                2 => crate::exec::arms::character::create(cfg, user, &text),
                // 任务奖励 400 → `exec/arms/task.rs::award`（S42）。
                400 => {
                    let (r, refresh) = crate::exec::arms::task::award(cfg, user, peer, &text);
                    if refresh { cx.refresh_attr = true; }
                    r
                }
                // AI 托管开关 1001 → `exec/arms/ai_host.rs::toggle`（S42）。
                1001 => crate::exec::arms::ai_host::toggle(cfg, user, peer, &text),
                // 抽卡 301 → `exec/arms/recruit.rs::draw`（S42）。
                301 => {
                    let (r, refresh) =
                        crate::exec::arms::recruit::draw(cfg, user, peer, &text);
                    if refresh { cx.refresh_attr = true; }
                    r
                }
                // 收件箱 202 → `exec/arms/mail.rs`（S34）。
                202 => crate::exec::arms::mail::inbox(cfg, user),
                // 邮件已读+详情 204 → `exec/arms/mail.rs`（S34）。
                204 => crate::exec::arms::mail::read(cfg, user, peer, &text),
                // 邮件领取附件 208 → `exec/arms/mail.rs`（S34）。
                208 => crate::exec::arms::mail::claim(cfg, user, peer, &text),
                // 邮件全部已读 211 → `exec/arms/mail.rs`（S34）。
                211 => crate::exec::arms::mail::all_read(cfg, user, peer),
                // 战报列表心跳 10 → `exec/arms/report.rs::list`（S35）。
                10 => crate::exec::arms::report::list(user, cfg),
                // 单条战报 11 → `exec/arms/report.rs::detail`（S35）。
                11 => crate::exec::arms::report::detail(user, cfg, &text),
                // 引导 checkpoint 504 → `exec/arms/guide.rs::record`（S35）。
                504 => crate::exec::arms::guide::record(user, cfg, peer, &text),
                // 地块面板 21 → `exec/arms/land_pick.rs`（S31）。
                21 => crate::exec::arms::land_pick::field_info(user, cfg, peer, &text),
                // GET_NPC_RECRUIT_INFO_CMD(22) → `exec/arms/land_pick.rs::militia`（S34）。
                22 => crate::exec::arms::land_pick::militia(user, peer, &text),
                // 放弃领地 56|307 / 取消放弃 308 → `exec/arms/land_drop.rs`（S28）。
                56 | 307 => crate::exec::arms::land_drop::start(user, cfg, peer, &text, &mut cx),
                308 => crate::exec::arms::land_drop::cancel(user, cfg, peer, &text, &mut cx),
                // 部队编成 30 上阵 / 31 下阵 / 32 拖拽换位 → `exec/arms/army.rs`（S30）。
                30 => crate::exec::arms::army::add_hero(user, cfg, peer, &text, &mut cx),
                31 => crate::exec::arms::army::remove_hero(user, cfg, peer, &text, &mut cx),
                32 => crate::exec::arms::army::switch_hero(user, cfg, peer, &text, &mut cx),
                // CONQUER_FIELD_CMD(6) → `exec/arms/conquer.rs`（S27）。
                6 => crate::exec::arms::conquer_field(user, cfg, peer, &text, &mut cx),
            // 征兵 33 ARMY_RECRUIT / 37 ARMY_RECRUIT_BATCH → `exec/arms/conscript.rs`（S33）。
            33 | 37 => {
                let (r, refresh) = crate::exec::arms::conscript::start(user, cfg, peer, &text);
                if refresh { cx.refresh_attr = true; }
                r
            }
            // 取消征兵 35 → `exec/arms/conscript.rs`（S33）。
            35 => {
                let (r, refresh) = crate::exec::arms::conscript::cancel(user, cfg, peer);
                if refresh { cx.refresh_attr = true; }
                r
            }
            // NATION_ESTABLISH (641)：建立势力。客户端在「筑城/建立势力」面板
            // 里点确认后发出。前置条件是主城九宫格全部占领；占满时主城地块会
            // 建立势力 641 → `exec/arms/nation.rs::establish`（S41）。
            641 => {
                let (r, created) = crate::exec::arms::nation::establish(cfg, user, peer);
                if created { cx.nation_new = true; }
                r
            }
            // SET_BATTLE_REPORT_ALL_READ（一键已读）→ `exec/arms/battle_read.rs`（S31）。
            91 => crate::exec::arms::battle_read::mark_all_read(user, cfg, peer),
            // EXERCISE 命令族：训练（演武）系统。
            //   824 EXERCISE_NEXT [nextId]      下一轮训练（重置 16 格地图）
            //   825 EXERCISE_NEXT_ARMY [landId] 记录目标格（客户端随后 826 拉阵容）
            //   826 EXERCISE_GET_ARMY_INFO [armyId, mode] 敌军/回放英雄列表
            //   827 EXERCISE_FIGHT []           开战（复用 battle::simulate，
            //                                   战报走 Tb_battle_report_exersice）
            //   821/822/823 ADD/REMOVE/SWITCH_HERO 训练布阵三排
            //     （写 Tb_user_exercise 的 base/middle/front_heroid_u），
            //     必须回 90005 user_exercise 行才能刷新槽位。
            // 训练/演武命令族 821~827 → `exec/arms/exercise.rs`（S39）。
            821..=827 => {
                let (reply, pushes) =
                    crate::exec::arms::exercise::cmd(user, cfg, cmd.cmd_id, peer, &text);
                for p in pushes {
                    send(s, peer, p)?;
                }
                reply
            }
            // 内政税收 750 REVENUE / 751 REVENUE_CLEAR_CD → `exec/arms/tax.rs`（S31）。
            750 | 751 => crate::exec::arms::tax::revenue(s, peer, cfg, user, cmd.cmd_id, &text)?,
            // BUILDING_BUILD(13) / UPGRADE(14) / DEGRADE(15) → `exec/arms/build.rs`（S32）。
            13 | 14 | 15 => {
                let (r, refresh) = crate::exec::arms::build::upsert(user, cfg, peer, cmd.cmd_id, &text);
                if refresh { cx.refresh_attr = true; }
                r
            }
            // 取消建造 16 → `exec/arms/build.rs`（S32）。
            16 => {
                let (r, refresh) = crate::exec::arms::build::cancel(user, cfg);
                if refresh { cx.refresh_attr = true; }
                r
            }
            // 立即完成 19 → `exec/arms/build.rs`（S32）。
            19 => {
                let (r, refresh) = crate::exec::arms::build::finish_now(user, cfg);
                if refresh { cx.refresh_attr = true; }
                r
            }
            // 出征中途撤回 ARMY_MOVE_CANCEL(62) / ARMY_CALL_BACK(63) /
            // ARMY_BACK_IMMEDIATELY(64) → `exec/arms/retreat.rs`（S26）。
            62 | 63 | 64 => {
                let (reply, refresh) = crate::exec::arms::retreat(user, shared, cfg, peer, &text);
                if refresh {
                    cx.refresh_attr = true;
                }
                reply
            }
            // 结构化作戦任务 625 详情 / 626 报名 / 627 列表 / 628 取消 / 629 绑定
            // → `exec/arms/guild_task.rs`（S29）。
            625 => crate::exec::arms::guild_task::detail(user, &text),
            626 => crate::exec::arms::guild_task::join_or_leave(user, &text),
            627 => crate::exec::arms::guild_task::list(user),
            628 => crate::exec::arms::guild_task::cancel(user, cfg, &text),
            629 => crate::exec::arms::guild_task::bind(user, &text),
            // 公会标记 621|623 增改 / 622 删除 / 624 清红点 → `exec/arms/guild_mark.rs`（S28）。
            621 | 623 => crate::exec::arms::guild_mark::add_or_edit(
                cmd.cmd_id, user, cfg, shared, peer, &text,
            ),
            622 => crate::exec::arms::guild_mark::delete(user, cfg, shared, peer, &text),
            624 => crate::exec::arms::guild_mark::clear_notify(user, cfg, shared),
            // 前线要塞 53 建造 / 54 拆除 / 55 取消建造 → `exec/arms/fort.rs`（S36）。
            53 => crate::exec::arms::fort::build(cfg, shared, user, peer, &text),
            54 => crate::exec::arms::fort::remove(cfg, shared, user, peer, &text),
            55 => crate::exec::arms::fort::cancel(cfg, shared, user, peer, &text),
            // 科技树、扩建等面板目前仍只需关闭确认框（16/19 已在上面处理）。
            // 科技/扩建等只关确认框 → `exec/arms/noop.rs` 白名单（S37），成员表见 RESULT_ONLY。
            552 | 85 | 87 | 610 => crate::exec::arms::noop::OK.to_string(),
            // 个人介绍 501 → `exec/arms/profile.rs::set_intro`（S38）。
            501 => {
                let (r, refresh) = crate::exec::arms::profile::set_intro(cfg, user, peer, &text);
                if refresh { cx.refresh_attr = true; }
                r
            }
            // 读个人资料 502 → `exec/arms/profile.rs::get`（S38）。
            502 => crate::exec::arms::profile::get(cfg, user),
            // 公会（UNION_*）写类 cmd：JSON 数组回包；PB 部分由 reply_pb 生成。
            // 读类（100/103/104/111/112）json 保持 "{}"（非空，避免客户端重发），
            // 数据全在 pb 段。
            100 | 103 | 104 | 111 | 112 | 121 | 136 | 148 => crate::exec::arms::noop::EMPTY_OBJ.to_string(),
            // 公会指令族 31 条 → `exec/arms/guild_cmd.rs::handle`（S40）。
            102 | 101 | 106 | 108 | 109 | 128 | 180 | 114 | 120 | 110 | 632 | 631 | 105 | 107
            | 113 | 116 | 117 | 122 | 123 | 124 | 125 | 126 | 129 | 139 | 140 | 141 | 142 | 143
            | 144 | 145 | 146 | 147 => {
                let out = crate::exec::arms::guild_cmd::handle(cfg, user, cmd.cmd_id, &text);
                if out.push_intros {
                    push_introductions(cfg, shared, user.guild_id);
                }
                if out.resync_forts
                    && crate::flow::fort::resync_names(&cfg.data_dir, user.guild_id) > 0
                {
                    broadcast_world(cfg, shared, user.region);
                }
                if out.refresh_attr {
                    cx.refresh_attr = true;
                }
                if out.overview {
                    push_guild_overview(cfg, shared, user.guild_id);
                }
                if out.relations {
                    crate::exec::arms::guild_cmd::queue_relations(cfg, shared, user.guild_id, peer);
                }
                out.reply
            }
            // 排行榜 RANK_LIST [offset,count,type] → `exec/arms/rank.rs`（S26）。
            700 => crate::exec::arms::rank_list(cfg, user, &text),
            // 135 UNION_NPC_CITY_LIST：pb 段是 GuildNpcCityList（见 reply_pb），
            // json 段给一个合法的非空对象，避免客户端把包当空回包重发。
            135 => crate::exec::arms::noop::EMPTY_OBJ.to_string(),
            // 天下大势状态 871 → `exec/arms/progress.rs::info`（S38）。
            871 => crate::exec::arms::progress::info(cfg, user),
            // 天下大势奖励 872 → `exec/arms/progress.rs::reward`（S38）。
            872 => {
                let (r, refresh) = crate::exec::arms::progress::reward(cfg, user, peer, &text);
                if refresh { cx.refresh_attr = true; }
                r
            }
            // 兜底：武将/技能指令优先，其余走通用夹具 → `exec/arms/fallback.rs`（S43）。
            _ => {
                let (r, refresh) =
                    crate::exec::arms::fallback::handle(cfg, user, cmd.cmd_id, &text);
                if refresh { cx.refresh_attr = true; }
                r
            }
            };
            crate::exec::deliver::deliver(
                s, peer, cfg, shared, user, &cmd, &text, reply, build_finished, &dropped_due,
                &mut cx,
            )?;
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
