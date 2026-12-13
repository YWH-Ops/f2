//! 角色存档（characters.txt）的数据访问层。
//!
//! 原 `store.rs` 的注释保留在下面，改动只有一处：落盘从 `fs::write`
//! 换成 `data::atomic::write`，其余 API 与语义不变（调用方无需修改）。

use crate::data::atomic;
use std::fs;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

// Character-file storage shared by the game server and the admin backend.
//
// Both live in the same process, so a single mutex is enough to make
// read-modify-write atomic. Before this existed the admin UI and a running
// game server could each read characters.txt, then write back, and whichever
// wrote last silently dropped the other's change (a ban set from the UI
// disappeared on the next login).
static CHARS_LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    CHARS_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

pub const CHARS_HEADER: &str = "\
# account\tuser_id\tname\tregion\tx\ty\tguide\tlevel\tlands\tdeploys\theroes\tbanned\treports_read\tskill_value\tskills
# 角色持久化数据（制表符分隔）。删掉某行即可让该账号重走创建势力流程。
# guide: 0=未开始；1-14=NewbiePhases 检查点；15=PHASE_FINISH
# lands=wid:protect_end;... deploys=槽位:heroUid;...
# heroes=uid:heroId:level:advance:type[:skill(:pLeft:awake:lock:atkAdd:defAdd:dstAdd:intAdd:spdAdd)];...
#   skill 内部用 '|' 分隔 \"skillId,level\" 条目（避免与 ';' 行分隔冲突）
# banned: 1=封禁（仅记录，客户端封禁拦截尚未实现）
# reports_read: 已读战报数（cmd 10/11/91 推进；心跳 90005 重推时生成 read 字段）
# skill_value: 技能经验（AttrUserRes.skillValueCur）
# skills: uid:skillId:researchNum:learedNum:progress:skillType;...
";

fn parent_of(path: &str) -> Option<&Path> {
    Path::new(path).parent().filter(|p| !p.as_os_str().is_empty())
}

/// Create the file (and its directory) with a header when it does not exist.
pub fn ensure(path: &str) {
    let _g = lock();
    if Path::new(path).exists() {
        return;
    }
    if let Some(dir) = parent_of(path) {
        let _ = fs::create_dir_all(dir);
    }
    let _ = atomic::write(path, CHARS_HEADER);
}

pub fn read(path: &str) -> String {
    let _g = lock();
    // 去掉 UTF-8 BOM：手工用记事本/PowerShell 5 改过的 .txt 常带 BOM，
    // 而 BOM 不是空白字符（Rust 的 trim 不认 U+FEFF），第一行的首列会变成
    // "\u{feff}10001"，于是「按账号匹配」永远匹配不到第一行 —— 读的时候
    // 悄悄跳过、写的时候悄悄不改，表现出来就是「资源加了不落盘 / 存档改了没
    // 生效」。S46 在 data/player_state.txt 上就是这么踩的。
    let raw = fs::read_to_string(path).unwrap_or_default();
    match raw.strip_prefix('\u{feff}') {
        Some(s) => s.to_string(),
        None => raw,
    }
}

/// Atomic (under the lock) read-modify-write of a character file.
pub fn update<F>(path: &str, f: F) -> std::io::Result<()>
where
    F: FnOnce(&str) -> String,
{
    let _g = lock();
    let cur = fs::read_to_string(path).unwrap_or_default();
    let cur = cur.strip_prefix('\u{feff}').unwrap_or(&cur).to_string();
    let next = f(&cur);
    atomic::write(path, &next)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> String {
        let p = crate::testutil::tmp(&format!("sd_chars_{}", tag));
        let _ = fs::create_dir_all(&p);
        p.to_string_lossy().to_string()
    }

    #[test]
    fn ensure_then_update_roundtrip() {
        let dir = tmp("roundtrip");
        let path = format!("{dir}/characters.txt");
        ensure(&path);
        assert!(read(&path).starts_with("# account\tuser_id"));
        update(&path, |cur| format!("{cur}\nalice\t10001\tA\t5\t600\t600\t15\t10\t\t\t\t0\t0\t0\t\n")).unwrap();
        let body = read(&path);
        assert!(body.contains("alice"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn update_is_read_modify_write() {
        let dir = tmp("rmw");
        let path = format!("{dir}/c.txt");
        atomic::write(&path, "a\n").unwrap();
        update(&path, |cur| format!("{cur}b\n")).unwrap();
        update(&path, |cur| format!("{cur}c\n")).unwrap();
        assert_eq!(read(&path), "a\nb\nc\n");
        let _ = fs::remove_dir_all(&dir);
    }

    /// 带 UTF-8 BOM 的文件，第一行也必须能被「按账号匹配」读到、改到。
    ///
    /// `\u{feff}` 不是空白字符，Rust 的 `trim` 不会去掉它，于是首列会变成
    /// `"\u{feff}10001"`：读的时候静默跳过第一行、写的时候静默不改第一行
    /// （S46 在 `data/player_state.txt` 上表现为「资源加了但永远读回旧值」）。
    #[test]
    fn bom_prefixed_first_row_is_reachable() {
        let dir = tmp("bom");
        let path = format!("{dir}/c.txt");
        atomic::write(&path, "\u{feff}10001\t1\t2\t3\t4\t0\n20002\t7\t7\t7\t7\t0\n").unwrap();
        assert!(
            read(&path).starts_with("10001\t1\t2\t3\t4\t0"),
            "read() 没剥掉 BOM"
        );
        update(&path, |cur| {
            let mut out = String::new();
            for l in cur.lines() {
                if l.split('\t').next() == Some("10001") {
                    out.push_str("10001\t9\t9\t9\t9\t1\n");
                } else {
                    out.push_str(l);
                    out.push('\n');
                }
            }
            out
        })
        .unwrap();
        let body = read(&path);
        assert!(body.starts_with("10001\t9\t9\t9\t9\t1"), "update() 没改到首行: {body:?}");
        assert!(body.contains("20002\t7\t7\t7\t7\t0"), "其余行不该被改: {body:?}");
        let _ = fs::remove_dir_all(&dir);
    }
}
