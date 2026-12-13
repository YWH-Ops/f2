//! 玩法层：一条命令 / 一个系统的具体规则。
//!
//! 这一层不关心连接、不关心包格式，只吃「已经解析好的参数 + 存档里的状态」，
//! 返回「改了什么、要推什么表行」。世界视图、战斗结算、任务、内政税收、
//! 演习、聊天、邮件、英雄养成、地块与势力（xianxia）、AI 玩家行为都在这里。

pub mod ai;
pub mod battle;
pub mod chat;
pub mod combat;
pub mod event;
pub mod exercise;
pub mod guild;
pub mod guild_group;
pub mod guild_mark;
pub mod guild_number;
pub mod heroexp;
pub mod land;
pub mod mail;
pub mod place;
pub mod task;
pub mod tax;
pub mod world;
pub mod xianxia;
// 修仙版战斗模拟器（game/xianxia.rs，631 行）：曾因 `load::tables` 缺 XHero/XSkill
// 与 `GameData::x_hero/x_skill` 而无法编译，现已补齐类型与 `data/xianxia.txt` 解析
// （xhero/xskill 行），模块恢复编译。数据缺行时 xianxia 内部 fallback，不 panic。
