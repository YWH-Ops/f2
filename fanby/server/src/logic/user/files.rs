// 建造队列、建筑、要塞部队的读写


use super::*;

pub(crate) fn build_queue_path(data_dir: &str) -> String {
    format!("{data_dir}/build_queue.txt")}

// account \t buildId:from:to:start:end:state
pub(crate) fn read_build_queue(data_dir: &str, account: &str) -> Option<BuildJob> {
    for line in store::read_chars(&build_queue_path(data_dir)).lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let mut it = l.split('\t');
        if it.next() != Some(account) {
            continue;
        }
        let f: Vec<i64> = it
            .next()
            .unwrap_or("")
            .split(':')
            .filter_map(|p| p.trim().parse().ok())
            .collect();
        if f.len() == 6 {
            return Some(BuildJob {
                build_id: f[0] as i32,
                from_level: f[1] as i32,
                to_level: f[2] as i32,
                start: f[3].max(0) as u64,
                end: f[4].max(0) as u64,
                state: f[5] as i32,
            });
        }
    }
    None
}

pub(crate) fn write_build_queue(data_dir: &str, account: &str, job: Option<&BuildJob>) {
    let path = build_queue_path(data_dir);
    let body = job
        .map(|j| {
            format!(
                "{}:{}:{}:{}:{}:{}",
                j.build_id, j.from_level, j.to_level, j.start, j.end, j.state
            )
        })
        .unwrap_or_default();
    let acct = account.to_string();
    let _ = store::update_chars(&path, move |cur| {
        let mut lines: Vec<String> = Vec::new();
        let mut touched = false;
        for l in cur.lines() {
            let l = l.trim_end();
            if l.trim().is_empty() || l.starts_with('#') {
                lines.push(l.to_string());
            } else if l.split('\t').next() == Some(acct.as_str()) {
                if !body.is_empty() {
                    lines.push(format!("{acct}\t{body}"));
                }
                touched = true;
            } else {
                lines.push(l.to_string());
            }
        }
        if !touched && !body.is_empty() {
            lines.push(format!("{acct}\t{body}"));
        }
        lines.join("\n") + "\n"
    });
}

pub(crate) fn read_builds(data_dir: &str, account: &str) -> Vec<(i32, i32)> {
    for line in store::read_chars(&builds_path(data_dir)).lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let mut it = l.split('\t');
        if it.next() != Some(account) {
            continue;
        }
        let rows: Vec<(i32, i32)> = it
            .next()
            .unwrap_or("")
            .split(';')
            .filter_map(|p| {
                let mut q = p.trim().split(':');
                Some((q.next()?.parse().ok()?, q.next()?.parse().ok()?))
            })
            .collect();
        if !rows.is_empty() {
            return rows;
        }
    }
    default_builds()
}

/// 训练状态落盘（exercise_cmd 各分支调用；UserCtx::save 也会带上它）。
pub(crate) fn save_exercise(user: &UserCtx, data_dir: &str) {
    crate::game::exercise::write_state(data_dir, &user.account, &user.exercise);
}

pub(crate) fn write_builds(data_dir: &str, account: &str, builds: &[(i32, i32)]) {
    let path = builds_path(data_dir);    let body = builds
        .iter()
        .map(|(b, l)| format!("{b}:{l}"))
        .collect::<Vec<_>>()
        .join(";");
    let acct = account.to_string();
    let _ = store::update_chars(&path, move |cur| {
        let mut lines: Vec<String> = Vec::new();
        let mut touched = false;
        for l in cur.lines() {
            let l = l.trim_end();
            if l.trim().is_empty() || l.starts_with('#') {
                lines.push(l.to_string());
            } else if l.split('\t').next() == Some(acct.as_str()) {
                lines.push(format!("{acct}\t{body}"));
                touched = true;
            } else {
                lines.push(l.to_string());
            }
        }
        if !touched {
            lines.push(format!("{acct}\t{body}"));
        }
        lines.join("\n") + "\n"
    });
}

pub(crate) fn fort_armies_path(data_dir: &str) -> String {
    format!("{data_dir}/fort_armies.txt")
}

pub(crate) fn load_fort_deploys(data_dir: &str, account: &str) -> Vec<(i32, i32, i32)> {
    for line in store::read_chars(&fort_armies_path(data_dir)).lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let mut it = l.split('\t');
        if it.next() != Some(account) {
            continue;
        }
        return it
            .next()
            .unwrap_or("")
            .split(';')
            .filter_map(|p| {
                let mut q = p.trim().split(':');
                Some((q.next()?.parse().ok()?, q.next()?.parse().ok()?, q.next()?.parse().ok()?))
            })
            .collect();
    }
    Vec::new()
}

pub(crate) fn save_fort_deploys(data_dir: &str, account: &str, rows: &[(i32, i32, i32)]) {
    let path = fort_armies_path(data_dir);
    let body = rows
        .iter()
        .map(|(w, s, h)| format!("{w}:{s}:{h}"))
        .collect::<Vec<_>>()
        .join(";");
    let acct = account.to_string();
    let _ = store::update_chars(&path, move |cur| {
        let mut lines: Vec<String> = Vec::new();
        let mut touched = false;
        for l in cur.lines() {
            let l = l.trim_end();
            if l.trim().is_empty() || l.starts_with('#') {
                lines.push(l.to_string());
            } else if l.split('\t').next() == Some(acct.as_str()) {
                lines.push(format!("{acct}\t{body}"));
                touched = true;
            } else {
                lines.push(l.to_string());
            }
        }
        if !touched {
            lines.push(format!("{acct}\t{body}"));
        }
        lines.join("\n") + "\n"
    });
}
