//! 日志：`server.log` 的单行追加。
//!
//! 这里刻意放在**最底层**（不依赖任何其它层）。原先它住在 `gateway::http`，
//! 于是 ③ 原子执行层 / ④ 组合层 / ⑤ 玩法层 每次写日志都变成「依赖 ⑨ 网关层」
//! 的逆向引用：`tools/layer_audit.py` 一次就数出 29 处（exec→gateway）+
//! 13 处（game→gateway）。下沉到 `crate::log` 后这些逆向引用归零。
//!
//! 实现要点（来自原 gateway::http 的教训，原样保留）：
//!   * 进程内只持有一个 `File` 句柄：旧实现每次 `open/append/close`，客户端
//!     30 秒 6 连心跳时每秒几十次打开 32MB 的 server.log，Windows 上明显卡；
//!   * 单行截断到 480 字符：心跳会把整条 90005 表行（4~8KB）塞进日志；
//!   * 不再 `println!`：stdout 被重定向到文件时写失败会让连接线程 panic。

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

static LOG_FILE: OnceLock<Mutex<Option<File>>> = OnceLock::new();

fn log_file() -> &'static Mutex<Option<File>> {
    LOG_FILE.get_or_init(|| {
        let f = OpenOptions::new()
            .create(true)
            .append(true)
            .open("server.log")
            .ok();
        Mutex::new(f)
    })
}

pub fn log_line(msg: &str) {
    let ts = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    const MAX: usize = 480;
    let cut = msg
        .char_indices()
        .find(|(i, _)| *i >= MAX)
        .map(|(i, _)| i)
        .unwrap_or(msg.len());
    let line = if cut < msg.len() {
        format!("[{ts}] {}...(+{}B)", &msg[..cut], msg.len() - cut)
    } else {
        format!("[{ts}] {msg}")
    };
    if let Ok(mut g) = log_file().lock() {
        if let Some(f) = g.as_mut() {
            let _ = writeln!(f, "{line}");
        }
    }
}
