//! 原子执行层：把一条命令「解析成参数 → 交给处理器」所需的原语。
//!
//! 这一层不持有会话、不读存档、不发包；纯字符串/数字处理，因此可以单测。
//! 目前落地的是 JSON 参数原语（`json`）；命令分发表（`logic.rs` 里的
//! `match cmd.cmd_id`）仍留在 logic，后续按域拆进来。

pub mod arms;
pub mod cmds;
pub mod ctx;
pub mod deliver;
pub mod dispatch;
pub mod json;
pub mod pb;
pub mod reply;
pub mod wire;
