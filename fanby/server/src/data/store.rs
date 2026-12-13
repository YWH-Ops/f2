//! 兼容层（过渡期）。
//!
//! 真正的实现在 `crate::data::chars`；这里保留旧的 `store::` 路径，
//! 让 27k 行存量代码可以分批迁移，不必一次性改 import。
//! 旧实现是 `fs::write` 直写（截断后写），现在统一走原子落盘。

pub use crate::data::chars::{ensure as ensure_chars, read as read_chars, update as update_chars};
