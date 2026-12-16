//! 邮件（`202/204/208/211`）的文件操作。
//!
//! 四条命令都不碰 `UserCtx` 的持久化字段、不推包；命令臂只解析邮件 id
//! 与拼回包（S48）。

use crate::game::mail;

pub fn inbox_json(data_dir: &str, account: &str) -> String {
    mail::inbox_json(data_dir, account)
}

pub fn mark_read(data_dir: &str, account: &str, id: i64) {
    mail::mark_read(data_dir, account, id);
}

pub fn detail_json(data_dir: &str, account: &str, id: i64) -> String {
    mail::detail_json(data_dir, account, id)
}

pub fn claim(data_dir: &str, account: &str, id: i64) -> String {
    mail::claim(data_dir, account, id)
}

pub fn set_all_read(data_dir: &str, account: &str) {
    mail::set_all_read(data_dir, account);
}
