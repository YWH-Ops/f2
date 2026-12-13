//! 测试专用临时目录：**每个测试一个唯一目录**。
//!
//! 起因：早期测试统一用 `sd_<tag>_<pid>` 建目录。Windows 会复用 pid，
//! 于是上一轮跑测留下的 `guilds.txt` / `characters.txt` 被这一轮当成初始
//! 状态读进来 —— `game::guild::members::tests` 的四条用例（断言成员数从 0
//! 开始）就周期性失败（`left: 7 right: 0`），S32/S33/S36 三次复发。
//!
//! 现在目录名的组成是 `sd_<tag>_<pid>_<纳秒>_<序号>`：pid 复用也不会撞名。
//! 建目录前若同名残留存在则先删（同一进程内重复调用同一 tag 时）。

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static SEQ: AtomicU64 = AtomicU64::new(0);

pub(crate) fn tmp(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "sd_{tag}_{}_{nanos}_{seq}",
        std::process::id()
    ));
    if dir.exists() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    let _ = std::fs::create_dir_all(&dir);
    dir
}
