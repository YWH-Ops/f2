//! 原子执行层·命令臂：从 `dispatch()` 的巨型 `match cmd.cmd_id` 里整段搬出的
//! 命令组。搬一条就等于 `dispatch.rs` 少一段、编译单元小一块。
//!
//! 搬臂的两条门槛：
//!   - 组内自洽：不读写下一条命令的状态，只依赖 `user` / `cfg` / `text` / `peer`；
//!   - 跨命令结果一律走 `&mut CmdCtx`（`exec/ctx.rs`）回写，不在函数里偷偷改全局。
//!
//! 规矩（两次 E0603/E0365 之后确立）：凡是 `dispatch.rs` 用全路径调用的模块，
//! 一律写成 `pub(crate) mod`，不要用私有 `mod` + 别名 `pub(crate) use`。
//!
//! 目前：62/63/64 撤回（`retreat`）、261/262/263 迷你地图（`minimap`）、
//! 700 排行榜（`rank`）、6 出征/占领（`conquer`，S27）、56|307/308 放弃领地
//! （`land_drop`，S28）、621/623/622/624 公会标记（`guild_mark`，S28）、
//! 625~629 结构化作戦任务（`guild_task`，S29）、30/31/32 部队编成（`army`，S30）、
//! 21 地块面板（`land_pick`）、750|751 税收（`tax`）、91 战报一键已读
//! （`battle_read`）——后三个 S31；13|14|15 / 16 / 19 城建（`build`，S32）；
//! 33|37 / 35 征兵（`conscript`，S33）；202/204/208/211 邮件 + 22 守军数
//! （`mail`，S34）；10/11 战报（`report`）与 504 引导进度（`guide`，S35）。

pub(crate) mod ai_host;
pub(crate) mod army;
pub(crate) mod battle_read;
pub(crate) mod build;
pub(crate) mod character;
pub(crate) mod conquer;
pub(crate) mod conscript;
pub(crate) mod exercise;
pub(crate) mod fallback;
pub(crate) mod fort;
pub(crate) mod guide;
pub(crate) mod guild_cmd;
pub(crate) mod guild_mark;
pub(crate) mod guild_task;
pub(crate) mod land_drop;
pub(crate) mod land_pick;
pub(crate) mod mail;
pub(crate) mod minimap;
pub(crate) mod nation;
pub(crate) mod noop;
pub(crate) mod profile;
pub(crate) mod progress;
pub(crate) mod rank;
pub(crate) mod recruit;
pub(crate) mod report;
pub(crate) mod retreat;
pub(crate) mod task;
pub(crate) mod tax;

pub(crate) use conquer::conquer_field;
pub(crate) use minimap::{ally_map, region_map, world_map};
pub(crate) use rank::rank_list;
pub(crate) use retreat::retreat;
