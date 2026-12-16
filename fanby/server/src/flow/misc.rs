//! 任务 / 资料 / 天下大势 / 排行榜 / AI 托管 / 演武的玩法调用。
//!
//! 这几个命令臂各自只碰一条命令，但都要读玩法层；S48 统一收在这里，
//! `exec/arms` 只负责参数解析、回包与推送组装。

use crate::data::store;
use crate::game::{ai, exercise, guild, guild_number, task, world};
use crate::load::config::Config;
use crate::logic::{unix_now, UserCtx, CHARS_FILE};

/// `400` 任务奖励：真实发放 + `got_award` 标记，成功返回 true。
pub fn task_award(user: &mut UserCtx, task_id: i32) -> bool {
    task::grant(user, task_id).is_ok()
}

/// `501` 个人介绍：只改自定义原文，编组编号不被覆盖。
pub fn set_intro_base(data_dir: &str, uid: u32, base: &str) {
    guild_number::set_base(data_dir, uid, base);
}

/// `1001` AI 托管开关。
pub fn ai_host(cfg: &Config, account: &str, on: bool) -> bool {
    ai::set_host(cfg, account, on)
}

/// `871` 天下大势状态（该州一条）。
pub fn progress(cfg: &Config, user: &UserCtx) -> String {
    world::progress_json(&cfg.data_dir, user.region, unix_now())
}

/// `700` 排行榜：`[type,selfRank,...]`。
pub fn rank(cfg: &Config, user: &UserCtx, text: &str) -> String {
    let chars = store::read_chars(&format!("{}/{CHARS_FILE}", cfg.data_dir));
    let uv = guild::UserView {
        account: user.account.clone(),
        user_id: user.user_id,
        name: user.name.clone(),
        region: user.region.max(0) as u32,
        power: user.forces_power() as u32,
    };
    guild::rank_reply(&cfg.data_dir, text, &uv, &chars)
}

/// `821~827` 演武 / 训练命令族。
pub fn exercise_cmd(
    user: &mut UserCtx,
    cfg: &Config,
    cmd_id: u32,
    text: &str,
) -> Option<(String, Option<String>)> {
    exercise::exercise_cmd(user, cfg, cmd_id, text)
}

/// 演武战报行（打赢才有），返回 `90005` 的 json 段。
pub fn exercise_report_json(user: &UserCtx) -> Option<Vec<u8>> {
    exercise::exercise_report_push(user).map(|p| p.json)
}
