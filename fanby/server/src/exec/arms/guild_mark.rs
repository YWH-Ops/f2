//! 公会标记（`Tb_world_mark`）：`621` 新增 / `623` 编辑 / `622` 删除 /
//! `624` 清除「有新标记」红点。
//!
//! 客户端 `GuildUtil.requestGuildMarkAdd/Edit/Del` 的 payload 就是
//! `[wid,title,content]` 三元组；回包本身被忽略（无 callback），真正生效靠
//! `2121/2123/2122` 通知。权限：会长(1)/副会长(2)/官员(3)，上限 2 个，
//! 名称 10 字 / 描述 60 字；「谁插的旗谁才能改/删」由
//! `guild_mark::edit/delete` 的 uid 校验兜住。
//!
//! S28 从 `exec/dispatch.rs` 整段搬出，行为零变化。

use std::net::SocketAddr;

use crate::exec::json::{json_int_at, json_string_at};
use crate::exec::reply::{publish_operation, push_to_guild, push_union_attr};
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::{unix_now, Shared, UserCtx};

/// `621 | 623`：新增或编辑标记（`cmd_id` 决定走 `add` 还是 `edit`）。
pub(crate) fn add_or_edit(
    cmd_id: u32,
    user: &mut UserCtx,
    cfg: &Config,
    shared: &Shared,
    peer: &SocketAddr,
    text: &str,
) -> String {
    let wid = json_int_at(text, 0).unwrap_or(0) as i32;
    let title = json_string_at(text, 1).unwrap_or_default();
    let content = json_string_at(text, 2).unwrap_or_default();
    let official = crate::game::guild::member_of(&cfg.data_dir, user.guild_id, user.user_id)
        .map(|m| m.position)
        .unwrap_or(0);
    let now = unix_now();
    let res = if cmd_id == 621 {
        crate::game::guild_mark::add(
            &user.data_dir,
            user.guild_id,
            user.user_id,
            &user.name,
            official,
            wid,
            &title,
            &content,
            now,
        )
    } else {
        crate::game::guild_mark::edit(
            &user.data_dir,
            user.guild_id,
            user.user_id,
            wid,
            &title,
            &content,
            now,
        )
    };
    match res {
        Ok(m) => {
            let mut op_failed = false;
            // 增强请求：第 4 个 JSON 对象，或原生描述框里的 @OP 紧凑任务。
            if crate::flow::guild_operation::is_enhanced(text)
                || crate::flow::guild_operation::is_text_request(&title)
                || crate::flow::guild_operation::is_text_request(&content)
            {
                let mut op = crate::flow::guild_operation::Op {
                    guild_id: user.guild_id,
                    mark_id: m.id,
                    kind: crate::flow::guild_operation::KIND_CITY,
                    creator_uid: user.user_id,
                    creator_ai: false,
                    anchor_wid: wid,
                    radius: 10,
                    attack_start: now + 7200,
                    attack_end: now + 9000,
                    build_deadline: now + 3600,
                    ..Default::default()
                };
                crate::flow::guild_operation::apply_request(&mut op, text, now);
                let spec = format!("{title} {content}");
                crate::flow::guild_operation::apply_text_request(&mut op, &spec, now);
                if op.kind != crate::flow::guild_operation::KIND_FORT && op.targets.is_empty() {
                    op.targets = vec![wid];
                }
                let saved = if cmd_id == 621 {
                    crate::flow::guild_operation::create(&user.data_dir, op, now)
                } else if let Some(old) = crate::flow::guild_operation::by_mark(&user.data_dir, m.id)
                {
                    if old.is_done() {
                        // 旧任务已结束：先把旧记录与标记解绑，
                        // 同一点重新发布时生成新任务，保留历史。
                        crate::flow::guild_operation::detach_mark(&user.data_dir, old.id);
                        crate::flow::guild_operation::create(&user.data_dir, op, now)
                    } else {
                        op.id = old.id;
                        crate::flow::guild_operation::update(&user.data_dir, op, now)
                    }
                } else {
                    crate::flow::guild_operation::create(&user.data_dir, op, now)
                };
                match saved {
                    Ok(o) => {
                        crate::flow::guild_operation::event(
                            &user.data_dir,
                            o.id,
                            user.user_id,
                            "publish",
                            &o.summary(),
                            now,
                        );
                        publish_operation(cfg, shared, user, &user.data_dir, &o, now);
                        log_line(&format!(
                            "[{peer}] operation id={} kind={} gid={} radius={} forts={}+{}lm{} teams={}/{}",
                            o.id,
                            o.kind_name(),
                            user.guild_id,
                            o.radius,
                            o.fort_main,
                            o.fort_reserve,
                            o.fort_min_level,
                            o.main_total,
                            o.siege_total
                        ));
                    }
                    Err(e) => {
                        log_line(&format!(
                            "[{peer}] operation rejected: {e}; mark id={} kept but unlinked",
                            m.id
                        ));
                        op_failed = true;
                    }
                }
            }
            let push_cmd = if cmd_id == 621 { 2121 } else { 2123 };
            let payload = format!(
                "[{}]",
                crate::game::guild_mark::row_json_with_op(&user.data_dir, &m)
            );
            push_to_guild(cfg, shared, user.guild_id, push_cmd, &payload);
            if cmd_id == 621 {
                // 自己：冷却已由 add 写入，推一次让「发布标记」面板立刻
                // 显示「还需%d秒」；别人：置 new_union_mark=1 亮红点。
                push_union_attr(cfg, shared, &user.data_dir, user.user_id, user.guild_id);
                for mem in crate::game::guild::members_of(&cfg.data_dir, user.guild_id) {
                    if mem.uid != user.user_id {
                        crate::game::guild_mark::set_new(&user.data_dir, mem.uid, 1);
                        push_union_attr(cfg, shared, &user.data_dir, mem.uid, user.guild_id);
                    }
                }
            }
            log_line(&format!(
                "[{peer}] guild mark {} id={} wid={wid} title={:?} gid={} official={official}",
                if cmd_id == 621 { "add" } else { "edit" },
                m.id,
                m.title,
                user.guild_id
            ));
            if op_failed {
                "[-1]".to_string()
            } else {
                "[0]".to_string()
            }
        }
        Err(e) => {
            let left = if e == "cooldown" {
                crate::game::guild_mark::cooldown_left(&user.data_dir, user.user_id, now)
            } else {
                0
            };
            log_line(&format!(
                "[{peer}] guild mark {} wid={wid} rejected: {e} left={left}s",
                if cmd_id == 621 { "add" } else { "edit" }
            ));
            "[-1]".to_string()
        }
    }
}

/// `622`：删除标记（同时把绑定在这条标记上的作战任务置为已取消）。
pub(crate) fn delete(
    user: &mut UserCtx,
    cfg: &Config,
    shared: &Shared,
    peer: &SocketAddr,
    text: &str,
) -> String {
    let id = json_int_at(text, 0).unwrap_or(0) as i32;
    let linked = crate::flow::guild_operation::by_mark(&user.data_dir, id);
    match crate::game::guild_mark::delete(&user.data_dir, user.guild_id, user.user_id, id) {
        Ok(id) => {
            if let Some(o) = linked {
                crate::flow::guild_operation::set_state(
                    &user.data_dir,
                    o.id,
                    crate::flow::guild_operation::STATE_CANCELLED,
                    "mark deleted",
                    unix_now(),
                );
                crate::flow::guild_operation::event(
                    &user.data_dir,
                    o.id,
                    user.user_id,
                    "cancel",
                    "mark deleted",
                    unix_now(),
                );
            }
            push_to_guild(cfg, shared, user.guild_id, 2122, &format!("[{id}]"));
            log_line(&format!("[{peer}] guild mark del id={id} gid={}", user.guild_id));
            "[0]".to_string()
        }
        Err(e) => {
            log_line(&format!("[{peer}] guild mark del id={id} rejected: {e}"));
            "[-1]".to_string()
        }
    }
}

/// `624` `UNION_MARK_NOTIFY_CLEAR`：客户端打开标记列表后清「新标记」红点。
/// 回包被忽略；必须推 `Tb_user_union_attr` 才会真正灭掉红点。
pub(crate) fn clear_notify(user: &mut UserCtx, cfg: &Config, shared: &Shared) -> String {
    crate::game::guild_mark::set_new(&user.data_dir, user.user_id, 0);
    push_union_attr(cfg, shared, &user.data_dir, user.user_id, user.guild_id);
    "[0]".to_string()
}
