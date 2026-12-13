//! 原子执行层的「回包骨架」：一条命令算完之后，怎么把它发出去、还要顺带推什么。
//!
//! `dispatch()` 只负责「算出 reply + 在 `CmdCtx` 里记下要推什么」，真正的
//! 发送顺序全部在这里，且顺序不能动——客户端的界面刷新、行军三阶段、放弃
//! 倒计时、心跳重推都依赖这个次序：
//!
//!   1. `substitute` 填占位符 → `reply_pb` 生成 pb 段 → 发 `GCJsonCmd`；
//!   2. `chat_echo`（聊天回显 + 公会/联盟频道逐账号入队）；
//!   3. `nation_new`：重推大地图 + 主城行 + `log_type=17`；
//!   4. `conquer`：登记 `MarchState` + `sync_field_armies` + `send_attr_refresh`；
//!      否则走 `pushes_for` 循环（2008 按玩家此刻视野重算），再补视野内城池行、
//!      放弃到期的 REMOVE 行、放弃开始的单行、心跳的全表重推；
//!   5. `build_finished` → 设施表行；`refresh_attr` → `send_attr_refresh`；
//!      `event_changed` → 地面事件表行。
//!
//! S44 从 `exec/dispatch.rs` 整段搬出，**一行逻辑没改**，只是参数化了。

use std::net::{SocketAddr, TcpStream};

use crate::exec::ctx::CmdCtx;
use crate::exec::reply::*;
use crate::exec::wire::{self, JsonCmd, Packet};
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::*;

/// `dropped_due` = 本次命令前到期、已真正移除的地块 `(wid, 旧 battleId)`；
/// `build_finished` = 本次命令前设施倒计时到期并已结算等级。
pub(crate) fn deliver(
    s: &mut TcpStream,
    peer: &SocketAddr,
    cfg: &Config,
    shared: &Shared,
    user: &mut UserCtx,
    cmd: &JsonCmd,
    text: &str,
    reply: String,
    build_finished: bool,
    dropped_due: &[(i32, i32)],
    cx: &mut CmdCtx,
) -> std::io::Result<()> {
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
    if let Some((push_cmd, push_json, ch)) = chat_echo(cmd.cmd_id, &text, user, cfg) {
        let gp = JsonCmd {
            cmd_id: push_cmd,
            json: push_json.clone().into_bytes(),
            pb: Vec::new(),
        };
        log_line(&format!("[{peer}] -> push GCJsonCmd cmd={push_cmd} json={}", String::from_utf8_lossy(&gp.json)));
        send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
        // 公会/联盟频道：同公会在线成员也要收到这条消息（服务端没有广播总线，
        // 逐账号排进待推队列，由各自连接线程取走）。
        if (ch == 3 || ch == 8) && user.guild_id > 0 {
            for acc in crate::game::guild::member_accounts(&cfg.data_dir, user.guild_id) {
                if acc == user.account {
                    continue;
                }
                let gp = JsonCmd {
                    cmd_id: push_cmd,
                    json: push_json.clone().into_bytes(),
                    pb: Vec::new(),
                };
                shared.queue_for(
                    &acc,
                    Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)),
                );
            }
        }
    }
    // 刚建立势力：重推大地图 + 主城行（union_id 从 0 变成势力 id，
    // 地块面板的「在野」随之消失、主城恢复完整样式），再补一条
    // log_type=17（langcn「成功建立势力」）的日志行，日志 tab 里就能
    // 看到「创建势力成功」。
    if cx.nation_new {
        let _ = push_world_view(s, peer, user, cfg, shared);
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
    if let Some((wid, army_id)) = cx.conquer {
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
        sync_field_armies(shared, &user.account, user);
        send_attr_refresh(s, peer, shared, user)?;
        log_line(&format!(
            "[{peer}] army slot={slot} marching to {wid} begin={begin} arrive={} in_flight={} (~{MARCH_SECONDS}s)",
            begin + MARCH_SECONDS as u32,
            user.marches.len()
        ));
    } else if !cx.conquer_denied {
        // 放弃/取消放弃只是改 Tb_world_city 的 state/end_time，夹具里的
        // 2008 + {build_packet} 就能表达，不再需要 {drop_wid} 之类的占位符。
        let drop_extra: Vec<(&str, String)> = Vec::new();
        // cmd 5 带视野矩形：2008 用请求矩形生成，而不是固定的主城 ±8。
        let view_rect = if cmd.cmd_id == 5 {
            view_rect_from_json(&text)
        } else {
            None
        };
        // 记下这个玩家此刻的视野：之后 AI 占地 / 攻城的世界广播都按
        // 这块地取 2008/90005，镜头停在 AI 片区就能看到实时变化。
        if let Some(r) = view_rect {
            shared.note_view(&user.account, r);
        }
        for (push_cmd, push_json) in pushes_for(cmd.cmd_id, cfg) {
            // 2008 世界视图一律按「玩家此刻的视野」下发：cmd 5 带来的是
            // 本次请求的矩形，其它包（尤其 90003 心跳）用最近一次记下的。
            // 否则心跳每 30 秒把主城 ±8 的旧视野推回来，镜头停在 AI 片区
            // 的人会看着 AI 的地块被心跳抹回原样。
            if push_cmd == 2008 {
                let rect = view_rect.or_else(|| shared.view_of(&user.account));
                if let Some(r) = rect {
                    let armies: Vec<FieldArmy> =
                        shared.field_armies().into_iter().map(|(_, f)| f).collect();
                    let json = world_view_rect_json(user, cfg, r, &armies);
                    let gp = JsonCmd {
                        cmd_id: 2008,
                        json: json.clone().into_bytes(),
                        pb: Vec::new(),
                    };
                    log_line(&format!(
                        "[{peer}] -> push GCJsonCmd cmd=2008 (view rect {},{},{},{}) len={} ai_cities={} ai_lands={} head={}",
                        r.0, r.2, r.1, r.3, json.len(), json.matches(",1,2000").count(), json.matches(",2,2000").count(), json.chars().take(200).collect::<String>()
                    ));
                    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                }
                continue;
            }
            // cmd 6 走到这里 = 没有落地占领（同槽位还在行军 / wid<=0 /
            // 目标归他人且公会不敌对 / 特殊地形与城池格）。地图没变，但
            // pushes.txt 里 cmd 6 的夹具是一条「新占地块」行，里面的
            // {target_wid}/{land_name}/{protect_end} 只有 conquer_extra()
            // 能替换；不替换就把占位符原样发给客户端（日志里能直接看到
            // `"wid":{target_wid}`），客户端会把地画成自己的、名字显示成
            // 「{land_name}」。所以这条不发；2008 上面已按视野重推过。
            if cmd.cmd_id == 6 {
                continue;
            }
            let push_json = substitute_with(&push_json, user, cfg, &drop_extra);
            let gp = JsonCmd {
                cmd_id: push_cmd,
                json: push_json.clone().into_bytes(),
                pb: Vec::new(),
            };
            log_line(&format!("[{peer}] -> push GCJsonCmd cmd={push_cmd} json={push_json}"));
            send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
        }
        // 视野矩形内的其他角色城/领地与已占 NPC 城（90005 表行）。
        if let Some(r) = view_rect {
            let rows = world_city_rows_rect(user, cfg, r);
            if !rows.is_empty() {
                let packet = format!("[{}]", rows.trim_start_matches(','));
                let gp = JsonCmd {
                    cmd_id: 90005,
                    json: packet.clone().into_bytes(),
                    pb: Vec::new(),
                };
                log_line(&format!(
                    "[{peer}] -> push GCJsonCmd cmd=90005 (view rect rows {})",
                    rows.len()
                ));
                send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
            }
        }
        // 放弃倒计时到期：地块真正消失。先重推 2008 让地块从大地图
        // 移除，再用 DataChangeType.REMOVE(=3) 删掉 Tb_world_city /
        // Tb_sys_world_res 行，最后把剩余领地行拼进同一个 90005 重推。
        // 战报行**不删不重排**：battleId 是战斗快照的递增 id，战报是
        // 历史记录（旧实现在这里把全部战报 REMOVE 后按剩余地块重建，
        // battleId 重排，看起来永远只有一条战报）。
        if !dropped_due.is_empty() {
            let _ = push_world_view(s, peer, user, cfg, shared);
            // 只推被移除地块的 REMOVE 行，不再把剩余领地全量重推：
            // 其余行没变，客户端按 wid 主键删行即可（全量重建 200 行
            // 就是「放弃到期那一刻卡一下」的来源）。
            let mut body = String::new();
            for (w, _) in dropped_due {
                body.push_str(&format!(
                    "[3,\"Tb_world_city\",{w}],[3,\"Tb_sys_world_res\",{w}],"
                ));
            }
            let json = format!("[{}]", body.trim_end_matches(','));
            let gp = JsonCmd { cmd_id: 90005, json: json.clone().into_bytes(), pb: Vec::new() };
            log_line(&format!("[{peer}] -> push GCJsonCmd cmd=90005 json={json}"));
            send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
            // 领地加成变了（FieldAdd），属性面板要立刻刷新。
            if !cx.refresh_attr {
                cx.refresh_attr = true;
            }
        }
        // 开始/取消放弃：地块还在，但 Tb_world_city 的 state(removing)
        // 与 end_time 变了。2008 重推一次让视野不残留旧状态；90005 只推
        // 受影响地块的那两行（客户端据此画/清倒计时并切换按钮）。
        // 旧实现全量 build_packet（100 块地 ≈ 200 行 JSON，每行都过
        // DbDataChange），点一下「放弃」客户端就卡一下 —— 已改单行推送。
        if let Some(drop_wid) = cx.drop_started {
            let _ = push_world_view(s, peer, user, cfg, shared);
            match land_rows_json(user, drop_wid) {
                Some(rows) => {
                    let gp = JsonCmd { cmd_id: 90005, json: rows.clone().into_bytes(), pb: Vec::new() };
                    log_line(&format!("[{peer}] -> push GCJsonCmd cmd=90005 (drop wid={drop_wid}) json={rows}"));
                    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                }
                None => log_line(&format!("[{peer}] drop wid={drop_wid} not in lands, skip 90005")),
            }
        }
        // The heartbeat (cmd 90003) re-pushes table rows because scene
        // transitions wipe client tables. Battle reports must ride along
        // too, otherwise the report list is empty after a relogin and the
        // guide stalls at the report steps.
        if cmd.cmd_id == 90003 {
            // 地面事件：按原版 50s 节奏刷新，并重推表行（客户端场景
            // 切换会清本地表，没有它重进地图事件全消失）。
            {
                crate::game::event::refresh(
                    &cfg.data_dir,
                    &user.account,
                    &user.lands,
                    user.city_x,
                    user.city_y,
                    unix_now(),
                );
                let evs = crate::game::event::load(&cfg.data_dir, &user.account);
                let row = crate::game::event::row_json(user.user_id, &evs);
                let gp = JsonCmd {
                    cmd_id: 90005,
                    json: format!("[{row}]").into_bytes(),
                    pb: Vec::new(),
                };
                send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
            }
            if !user.battles.is_empty() {
                let rows = battle_report_rows_json(user);
                let gp = JsonCmd { cmd_id: 90005, json: rows.clone().into_bytes(), pb: Vec::new() };
                log_line(&format!("[{peer}] -> push GCJsonCmd cmd=90005 json={rows}"));
                send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
            }
            // Tb_task 行随心跳重推：任务 is_completed 由服务端按当前存档
            // 实时判定（task.rs），场景切换清表后靠它恢复，达标变化也在
            // 下一次心跳自然出现。行幂等（主键 task_id），重复下发无害。
            {
                let tr = crate::game::task::task_rows(user);
                if !tr.is_empty() {
                    log_line(&format!(
                        "[{peer}] -> push GCJsonCmd cmd=90005 (tasks) {} rows, {} bytes",
                        tr.matches("[2,\"Tb_task\"").count(),
                        tr.len()
                    ));
                    let gp = JsonCmd {
                        cmd_id: 90005,
                        json: format!("[{}]", tr.trim_start_matches(',')).into_bytes(),
                        pb: Vec::new(),
                    };
                    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                }
            }
            // 训练表行随心跳重推：场景切换会清客户端本地表，
            // 没有它重进训练面板就是空地图。
            {
                let rows = crate::game::exercise::rows_json(user, &user.exercise);
                let gp = JsonCmd { cmd_id: 90005, json: rows.clone().into_bytes(), pb: Vec::new() };
                send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                if let Some(rep) = crate::game::exercise::exercise_report_push(user) {
                    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&rep)))?;
                }
            }
            // 城池行随心跳补推「有变化」的城：耐久/守军是服务端懒修复的，
            // 客户端只有收到新的 Tb_world_city 行才会刷新进度条，否则
            // 打完城、守军回满都看不见。
            {
                let rows = crate::game::world::changed_rows_all(&cfg.data_dir, user.guild_id.max(0));
                if !rows.is_empty() {
                    let n = rows.matches("[2,\"Tb_world_city\"").count();
                    log_line(&format!(
                        "[{peer}] -> push GCJsonCmd cmd=90005 (cities) {n} rows"
                    ));
                    let gp = JsonCmd {
                        cmd_id: 90005,
                        json: format!("[{}]", rows.trim_start_matches(',')).into_bytes(),
                        pb: Vec::new(),
                    };
                    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
                }
            }
            // 要塞行随心跳常推：2008 视图串里要塞格固定是 53（木栅工地贴图），
// 客户端只有收到 Tb_world_city(city_type=4,param=53) 这行才会切成石堡，
// 并且 `building` 到点后自动转 normal——围城那圈要塞就不会永远像在施工。
{
let mut rows = fort_rows_json(&cfg.data_dir, user.region);
// 要塞自己的设施表行（Tb_user_city / Tb_build / Tb_build_effect_city）。
// 与 Tb_world_city 同包下发，客户端进入要塞时才能查到 build_id=11。
rows.push_str(&fort_city_rows_json(
    &cfg.data_dir,
    user.user_id,
    user.guild_id.max(0),
));
if !rows.is_empty() {
    let n = rows.matches("[2,\"Tb_world_city\"").count();
    let m = rows.matches("[2,\"Tb_build\"").count();
    log_line(&format!(
        "[{peer}] -> push GCJsonCmd cmd=90005 (forts) {n} world_city + {m} build rows"
    ));
    let gp = JsonCmd {
        cmd_id: 90005,
        json: format!("[{}]", rows.trim_start_matches(',')).into_bytes(),
        pb: Vec::new(),
    };
    send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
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
                send_attr_refresh(s, peer, shared, user)?;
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
            if !cx.refresh_attr {
                cx.refresh_attr = true;
            }
        }
        if cx.refresh_attr {
            send_attr_refresh(s, peer, shared, user)?;
        }
        // 地面事件表（Tb_user_field_event）：扫荡领取/刷新后补推，
        // 否则客户端地图上的事件图标不消失、新事件不出现。
        if cx.event_changed {
            let evs = crate::game::event::load(&cfg.data_dir, &user.account);
            let row = crate::game::event::row_json(user.user_id, &evs);
            let gp = JsonCmd {
                cmd_id: 90005,
                json: format!("[{row}]").into_bytes(),
                pb: Vec::new(),
            };
            log_line(&format!("[{peer}] -> push GCJsonCmd cmd=90005 field_event row"));
            send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
        }
    }
    Ok(())
}
