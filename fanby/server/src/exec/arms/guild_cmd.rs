//! 公会（UNION_*）指令族：31 条走 `game::guild::json_reply` 的命令。
//!
//! 写类 cmd 的 JSON 是数组回包，PB 部分由 `reply_pb` 生成；读类
//! （100/103/104/111/112）的 json 保持 `"{}"`（非空，避免客户端重发），
//! 数据全在 pb 段——读类留在 `noop.rs` 的白名单里，不在这里。
//!
//! 除了回包，这一族有 **4 个后处理钩子**，全部收进 [`GuildOutcome`] 返回给
//! dispatch，由它决定推什么。这些钩子原来散在臂里的 5 个 `if`：
//!
//!   1. `102/106/120/108/109`（建会/入会/退会…）→ 重新读 `guild_id` /
//!      `guild_name` 并 `refresh_attr`，否则主界面公会名要重新登录才出现；
//!   2. `139/140/141/144/145/146`（编组变动）→ `push_introductions`（编号已
//!      重排写进 `player_intro.txt`，要把新介绍推给在线成员）+ `fort::resync_names`
//!      （要塞名牌里的编号一起改）+ `refresh_attr`；
//!   3. `101` 且回包以 `[1` 开头（捐献成功）→ `push_guild_overview`，经验条立刻走；
//!   4. `631` 且回包以 `[1` 开头（关系变更）→ 给公会每个在线成员排 2131
//!      （客户端据此更新关系缓存与地图框颜色）。
//!
//! `starts_with("[1")` 这个字符串判定**必须原样保留**：它是「回包是成功数组」
//! 的唯一判据（改成 bool 解析会漏掉 `[1,...]` 与 `[1` 两种历史形态）。
//!
//! S40 从 `exec/dispatch.rs` 整段搬出，行为零变化。

use std::net::SocketAddr;

use crate::exec::wire::{self, JsonCmd, Packet};
use crate::load::config::Config;
use crate::logic::{Shared, UserCtx};

/// 后处理钩子。dispatch 按字段依次执行，顺序与搬出前一致。
#[derive(Default)]
pub(crate) struct GuildOutcome {
    pub reply: String,
    /// 需要重推 `AttrUser`（公会名/编号/介绍变了）。
    pub refresh_attr: bool,
    /// 编组变动：把新介绍推给在线成员。
    pub push_intros: bool,
    /// 编组变动：要塞名牌编号重排后要广播世界。
    pub resync_forts: bool,
    /// 捐献成功：主动推公会主页（cmd 100）。
    pub overview: bool,
    /// 关系变更成功：给公会在线成员排 2131。
    pub relations: bool,
}

pub(crate) fn handle(
    cfg: &Config,
    user: &mut UserCtx,
    cmd_id: u32,
    text: &str,
) -> GuildOutcome {
    let uv = crate::game::guild::UserView {
        account: user.account.clone(),
        user_id: user.user_id,
        name: user.name.clone(),
        region: user.region as u32,
        power: user.forces_power() as u32,
    };
    let reply = crate::game::guild::json_reply(&cfg.data_dir, cmd_id, text, &uv);
    let mut out = GuildOutcome {
        reply,
        ..Default::default()
    };
    if matches!(cmd_id, 102 | 106 | 120 | 108 | 109) {
        user.guild_id = crate::game::guild::guild_id_of(&cfg.data_dir, &user.account);
        user.guild_name =
            crate::game::guild::guild_name_of(&cfg.data_dir, user.guild_id).unwrap_or_default();
        out.refresh_attr = true;
    }
    if matches!(cmd_id, 139 | 140 | 141 | 144 | 145 | 146) {
        out.push_intros = true;
        out.resync_forts = true;
        out.refresh_attr = true;
    }
    if cmd_id == 101 && out.reply.starts_with("[1") {
        out.overview = true;
    }
    if cmd_id == 631 && out.reply.starts_with("[1") {
        out.relations = true;
    }
    out
}

/// 231 关系变更广播：给公会每个成员账号排一条 2131。
pub(crate) fn queue_relations(
    cfg: &Config,
    shared: &Shared,
    gid: i32,
    peer: &SocketAddr,
) {
    let rel = crate::game::guild::relations_json(&cfg.data_dir, gid);
    for acc in crate::game::guild::member_accounts(&cfg.data_dir, gid) {
        let gp = JsonCmd {
            cmd_id: 2131,
            json: rel.clone().into_bytes(),
            pb: Vec::new(),
        };
        shared.queue_for(
            &acc,
            Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)),
        );
    }
    crate::log::log_line(&format!(
        "[{peer}] -> queue 2131 relations gid={gid}"
    ));
}
