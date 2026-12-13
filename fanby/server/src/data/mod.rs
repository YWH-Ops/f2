//! 数据层：所有持久化状态的唯一出入口。
//!
//! 规则（第 1 层）：
//! - 上层（exec / flow / game / gateway / session）**不允许**直接 `fs::write` 存档；
//! - 一处一个锁，读改写走 `chars::update`；
//! - 落盘统一走 `atomic::write`（同目录临时文件 + fsync + rename），杜绝半截文件。
//!
//! 目前的持久化仍是平面文本（`data/*.txt`），但入口收敛在这里，
//! 以后换 SQLite/嵌入式 KV 只改本层。

pub mod atomic;
pub mod chars;
/// `store` 是历史名字的兼容层（`store::read_chars` 等），映射到 `chars`。
pub mod store;
