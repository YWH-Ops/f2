//! 建角色 / 改名：`3` CREATE_ROLE_NAME（改名）与 `2` 创建角色。
//!
//! `2` 的语义是**把账号重置成新角色**：
//!   - `skip_guide=1` 时新角色直接 post-guide（15 = PHASE_FINISH），
//!     `NewGuideManager` 就不会进入新手引导；
//!   - lands / deploys / heroes / skills / tasks_done 全部清空——账号行可能带着
//!     上一次测试或手动跑的残留，不清的话第一次 cmd 6 就会 `lands.len() > 1`，
//!     引导直接跳到 phase 8，整段新手流程被跳过；
//!   - 出生时间重置为此刻（主城 48h 保护区、放弃土地更快都从这一刻算）。
//!
//! **但不能清 `name`**：cmd 3（CREATE_ROLE_NAME）在创建请求之前就带着玩家刚输入
//! 的昵称，清掉会让世界视图和战报里的名字变成空。
//!
//! S41 从 `exec/dispatch.rs` 整段搬出，行为零变化。

use crate::exec::json::{json_int_at, json_string_at};
use crate::exec::reply::{game_info_json, spawn_for_region};
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::{now_u32, replies_for, skip_guide, write_born, UserCtx, CHARS_FILE};

/// `3` CREATE_ROLE_NAME：只改昵称，回包走通用夹具（`replies_for`）。
pub(crate) fn rename(cfg: &Config, user: &mut UserCtx, text: &str) -> String {
    if let Some(name) = json_string_at(text, 0) {
        if !name.trim().is_empty() {
            user.name = name;
        }
    }
    replies_for(3, cfg)
}

/// `2` 创建角色：重置成新角色，回 `[1,{gameInfo}]`。
pub(crate) fn create(cfg: &Config, user: &mut UserCtx, text: &str) -> String {
    user.region = json_int_at(text, 0).unwrap_or(1) as i32;
    if let Some((x, y)) = spawn_for_region(user.region, cfg) {
        user.city_x = x;
        user.city_y = y;
    }
    user.has_char = true;
    user.guide = if skip_guide(cfg) { 15 } else { 0 };
    user.lands.clear();
    user.deploys.clear();
    user.heroes.clear();
    user.reports_read = 0;
    user.skill_value = 1200;
    user.skills.clear();
    user.tasks_done.clear();
    user.seed_base_skills();
    user.born = now_u32();
    write_born(&cfg.data_dir, &user.account, user.born);
    user.save(&cfg.data_dir);
    log_line(&format!(
        "[srv#{}] created character user_id={} name={:?} region={} city={},{} -> {}/{CHARS_FILE}",
        cfg.instance_id,
        user.user_id,
        user.name,
        user.region,
        user.city_x,
        user.city_y,
        cfg.data_dir
    ));
    format!("[1,{}]", game_info_json(user))
}
