//! 公会指令族（`100~148` 写类 + `621~629` 标记形任务）的玩法调用。
//!
//! 回包与 4 个后处理钩子（重读公会、推介绍、要塞名牌、主页、关系广播）由
//! `handle()` 一并给出；命令臂只负责把 `CmdReply` 映射成 `GuildOutcome`，
//! 以及把 `2121/2122` 这类通知包发出去（S48）。

use crate::game::{guild, guild_mark};

/// 一条公会命令的多段回包意图。字段语义与 `exec/arms/guild_cmd.rs` 的
/// `GuildOutcome` 一致，多一个 `reload_guild`（是否重读 `guild_id` /
/// `guild_name`，只有建会/入会/退会一族需要）。
pub struct CmdReply {
    pub reply: String,
    pub reload_guild: bool,
    pub refresh_attr: bool,
    pub push_intros: bool,
    pub resync_forts: bool,
    pub overview: bool,
    pub relations: bool,
}

/// 31 条 `UNION_*` 写类命令 + `631` 关系变更。
///
/// `starts_with("[1")` 是「回包是成功数组」的唯一判据，必须原样保留：
/// 改成 bool 解析会漏掉 `[1,...]` 与 `[1` 两种历史形态。
#[allow(clippy::too_many_arguments)]
pub fn handle(
    data_dir: &str,
    cmd_id: u32,
    text: &str,
    account: &str,
    user_id: u32,
    name: &str,
    region: i32,
    power: u32,
) -> CmdReply {
    let uv = guild::UserView {
        account: account.to_string(),
        user_id,
        name: name.to_string(),
        region: region.max(0) as u32,
        power,
    };
    let reply = guild::json_reply(data_dir, cmd_id, text, &uv);
    let mut out = CmdReply {
        reply,
        reload_guild: false,
        refresh_attr: false,
        push_intros: false,
        resync_forts: false,
        overview: false,
        relations: false,
    };
    // 建会 / 入会 / 退会：公会名与编号变了，主界面要重新读。
    if matches!(cmd_id, 102 | 106 | 120 | 108 | 109) {
        out.reload_guild = true;
        out.refresh_attr = true;
    }
    // 编组变动：介绍编号已重排，要塞名牌要一起改。
    if matches!(cmd_id, 139 | 140 | 141 | 144 | 145 | 146) {
        out.push_intros = true;
        out.resync_forts = true;
        out.refresh_attr = true;
    }
    // 捐献成功：主动推公会主页，经验条立刻走。
    if cmd_id == 101 && out.reply.starts_with("[1") {
        out.overview = true;
    }
    // 关系变更成功：给公会在线成员排 2131。
    if cmd_id == 631 && out.reply.starts_with("[1") {
        out.relations = true;
    }
    out
}

/// 重读 (guild_id, guild_name)，对应建会/入会/退会后的 `refresh_attr`。
pub fn guild_of(data_dir: &str, account: &str) -> (i32, String) {
    let gid = guild::guild_id_of(data_dir, account);
    (
        gid,
        guild::guild_name_of(data_dir, gid).unwrap_or_default(),
    )
}

/// `631` 关系表 JSON（推 2131 用）。
pub fn relations_json(data_dir: &str, gid: i32) -> String {
    guild::relations_json(data_dir, gid)
}

/// 公会成员的账号列表（按 uid 反查 characters.txt）。
pub fn member_accounts(data_dir: &str, gid: i32) -> Vec<String> {
    guild::member_accounts(data_dir, gid)
}

/// 公会成员 uid 列表（标记红点逐人置位用）。
pub fn member_uids(data_dir: &str, gid: i32) -> Vec<u32> {
    guild::members_of(data_dir, gid)
        .into_iter()
        .map(|m| m.uid)
        .collect()
}

/// 成员职位（会长 1 / 副会长 2 / 官员 3 / 指挥官 5），非成员返回 0。
pub fn position_of(data_dir: &str, gid: i32, uid: u32) -> u32 {
    guild::member_of(data_dir, gid, uid)
        .map(|m| m.position)
        .unwrap_or(0)
}

/// `621` 新增标记：成功返回 (标记 id, 标题)。
#[allow(clippy::too_many_arguments)]
pub fn mark_add(
    data_dir: &str,
    gid: i32,
    uid: u32,
    name: &str,
    official: u32,
    wid: i32,
    title: &str,
    content: &str,
    now: u64,
) -> Result<(i32, String), &'static str> {
    guild_mark::add(data_dir, gid, uid, name, official, wid, title, content, now)
        .map(|m| (m.id, m.title))
}

/// `623` 编辑标记：成功返回 (标记 id, 标题)。
pub fn mark_edit(
    data_dir: &str,
    gid: i32,
    uid: u32,
    wid: i32,
    title: &str,
    content: &str,
    now: u64,
) -> Result<(i32, String), &'static str> {
    guild_mark::edit(data_dir, gid, uid, wid, title, content, now).map(|m| (m.id, m.title))
}

/// `622` 删除标记（「谁插的旗谁才能删」由 uid 校验兜住）。
pub fn mark_delete(data_dir: &str, gid: i32, uid: u32, id: i32) -> Result<i32, &'static str> {
    guild_mark::delete(data_dir, gid, uid, id)
}

/// 标记冷却剩余秒数（`add` 拒绝时回包带 0，只用于日志）。
pub fn mark_cooldown_left(data_dir: &str, uid: u32, now: u64) -> u64 {
    guild_mark::cooldown_left(data_dir, uid, now)
}

/// `Tb_user_union_attr.new_union_mark`：1 = 有新标记红点。
pub fn mark_set_new(data_dir: &str, uid: u32, flag: u32) {
    guild_mark::set_new(data_dir, uid, flag);
}

/// 标记行 + 可选结构化任务（`Tb_world_mark` 推送载荷）。
pub fn mark_row_with_op(data_dir: &str, gid: i32, id: i32) -> String {
    match guild_mark::find_id(data_dir, gid, id) {
        Some(m) => guild_mark::row_json_with_op(data_dir, &m),
        None => String::new(),
    }
}
