//! 原子落盘：同目录临时文件 → fsync → rename。
//!
//! 为什么必须这样做：旧实现是 `fs::write(path, next)`，先截断再写；
//! 进程被强杀 / 断电 / 盘满时就会留下半截 characters.txt，
//! 而 characters.txt 是所有账号的唯一存档（含 lands/deploys/heroes 全量）。

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// 同目录临时文件名：`<name>.tmp<pid>`，避免多实例互相覆盖。
fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "data".into());
    name.push_str(&format!(".tmp{}", std::process::id()));
    path.with_file_name(name)
}

/// 原子写文本。失败时清理临时文件，原文件保持不动。
pub fn write(path: &str, data: &str) -> std::io::Result<()> {
    let dst = Path::new(path);
    if let Some(dir) = dst.parent() {
        if !dir.as_os_str().is_empty() {
            fs::create_dir_all(dir)?;
        }
    }
    let tmp = tmp_path(dst);
    let res = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, dst)?;
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> String {
        let p = crate::testutil::tmp(&format!("sd_atomic_{}", tag));
        let _ = fs::create_dir_all(&p);
        p.to_string_lossy().to_string()
    }

    #[test]
    fn replaces_existing_file_and_leaves_no_tmp() {
        let dir = tmpdir("replace");
        let path = format!("{dir}/a.txt");
        write(&path, "first").unwrap();
        write(&path, "second").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn creates_missing_directories() {
        let dir = tmpdir("mkdir");
        let path = format!("{dir}/sub/deep/b.txt");
        write(&path, "ok").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "ok");
        let _ = fs::remove_dir_all(&dir);
    }
}
