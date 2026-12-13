//! 纯文案回复与小工具：邮件详情、新手引导开关、默认回复、聊天回显、秒级时间戳。
//!
//! 这些函数不碰 socket，只把「请求参数 + 配置」拼成客户端要的 JSON 字符串。
//! 从 `logic/mod.rs` 下沉（S18b），路径由 `pub(crate) use replies::*;` 保持。

use super::*;

// data/skip_guide.txt: "0" 恢复新手引导；任意其他内容/缺省 = 跳过。
// 置 15 是因为 CommonData.NewbiePhases.PHASE_FINISH = 15，login pb 里
// AttrUser.newbieGuide >= 15 时客户端 isNewbieTaskFinished() 直接为真。
pub(crate) fn skip_guide(cfg: &Config) -> bool {
    let Ok(text) = fs::read_to_string(cfg.fix("skip_guide.txt")) else {
        return true;
    };
    text.trim() != "0"
}

// data/replies.txt: one "<cmd_id>=<json>" per line, or "default=<json>".
// Reloaded on every request so replies can be tuned without restarting.
pub(crate) fn replies_for(cmd_id: u32, cfg: &Config) -> String {
    let mut default = cfg.default_reply.clone();
    if let Ok(text) = fs::read_to_string(cfg.fix("replies.txt")) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let key = k.trim();
            let val = v.trim();
            if key == "default" {
                default = val.to_string();
            } else if key.parse::<u32>().ok() == Some(cmd_id) {
                return val.to_string();
            }
        }
    }
    default
}

// cmd 710 (CHAT) payload: [server_channel_id, sub_type, msg, param,
// channel_id_indeed?]. The reply itself is a no-op on the client, so echo the
// message as a 2100 (NOTIFY_CHAT_MSG) push to make it appear in the panel.
pub(crate) fn chat_echo(
    cmd_id: u32,
    arg_json: &str,
    u: &UserCtx,
    cfg: &Config,
) -> Option<(u32, String, i32)> {
    if cmd_id != 710 {
        return None;
    }
    let ch = json_int_at(arg_json, 0).unwrap_or(0) as i32;
    let sub = json_int_at(arg_json, 1).unwrap_or(0) as i32;
    let msg = json_string_at(arg_json, 2).unwrap_or_default();
    if msg.trim().is_empty() {
        return None;
    }
    let indeed = json_int_at(arg_json, 4).unwrap_or(ch as i64) as i32;
    let now = now_u32();
    let chat_id = now as u64 * 1000 + (u.user_id as u64 % 1000);
    let region = if ch == 3 { u.region } else { 0 };
    // 公会频道(3) / 联盟公告(8) 落盘：AI 要从这里读人类的指令，人类重登后
    // 也可以从公会公告面板看到最近的指令。
    if (ch == 3 || ch == 8) && u.guild_id > 0 {
        crate::game::chat::append(
            &cfg.data_dir,
            u.guild_id,
            u.user_id,
            &u.name,
            &msg,
            now,
            0,
        );
    }
    let vo = format!(
        "[{chat_id},{sub},{uid},\"{name}\",\"{msg}\",{now},{region},\"\",0,\"{{}}\",0,{indeed},1,0,\"\"]",
        uid = u.user_id,
        name = escape_json(&u.name),
        msg = escape_json(&msg),
        now = now,
        region = region,
        indeed = indeed,
        chat_id = chat_id
    );
    Some((2100, format!("[{ch},{vo}]"), ch))
}

pub(crate) fn now_u32() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0)
}


// 原子执行层：JSON 参数原语已迁到 `crate::exec::json`，这里只保留名字。
pub(crate) use crate::exec::json::{
    escape_json, json_elem_at, json_int_at, json_string_at, parse_account,
};

