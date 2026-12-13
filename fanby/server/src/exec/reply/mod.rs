//! 回复组装：把存档状态渲染成客户端要的 JSON 与 90005 表行。
//!
//! 从 `logic.rs` 整块搬出（原有注释全部保留）。这一层不碰连接、不发包：
//! 输入 `&UserCtx` / `&Config`，输出字符串或 `Packet`；真正写 socket 仍在
//! `logic::send`。放这里是为了让「连接生命周期」和「字段怎么拼」分开看。

use std::net::{SocketAddr, TcpStream};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::load::config::Config;
use crate::logic::*;
use crate::data::store;
use crate::exec::wire::{self, JsonCmd, Packet};

// 90005 table rows for every conquered land's battle report. Both snake_case
// (ReportData.reportAddHelper reads battle_id) and camelCase (DbDataChange
// changeData keys by battleId per DbTableDesList) spellings are sent, because
// different client modules read different field spellings.
//
// armyid/join_id 必须显式给 0：ReportData.reportDataInit 不读行里的 relax，
// 而是 armyid!=0 && join_id!=0 时把 relax 置成 ""+armyid+join_id（连战分组键）。
// 字段缺失时 undefined!=0 为真，全部战报共用同一个假 relax，sortReport 会把
// 其余战报全塞进 m_reportLianxuData 子列表——列表永远只剩 1 行（最新一条），
// 新战报全部成为不可见的连战子条目。显式 0 使 relax=undefined，逐条独立显示。

// ---------------------------------------------------------------------------
// 子模块（S24 拆分，切点对齐条目起始行）
// ---------------------------------------------------------------------------

mod report;
mod power;
mod user;
mod packet;
mod init;
mod push;
mod world;
mod map;
mod shell;

pub(crate) use report::*;
pub(crate) use power::*;
pub(crate) use user::*;
pub(crate) use packet::*;
pub(crate) use init::*;
pub(crate) use push::*;
pub(crate) use world::*;
pub(crate) use map::*;
pub(crate) use shell::*;
