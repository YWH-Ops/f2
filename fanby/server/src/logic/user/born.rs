// 出生时间/新手保护/钻石（含落盘辅助）


use super::*;

// ---------------------------------------------------------------------------
// 出生时间（新手保护期起点）
//
// 客户端 ConfigData.PROTECT_TIME_BORN = 172800（48 小时），主城保护区的到期
// 时间由服务端算好下发（Tb_world_city.protect_end_time + 2008 第 6 字段）。
// 单独一个文件，避免后台「保存玩家」重写 characters.txt 时把新列丢掉。
// ---------------------------------------------------------------------------
pub(crate) fn newbie_path(data_dir: &str) -> String {
    format!("{data_dir}/newbie.txt")
}

pub(crate) fn read_born(data_dir: &str, account: &str) -> Option<u32> {
    for line in store::read_chars(&newbie_path(data_dir)).lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let mut it = l.split('\t');
        if it.next() != Some(account) {
            continue;
        }
        return it.next().and_then(|v| v.trim().parse().ok());
    }
    None
}

/// 角色出生时间（新手免战按 born + 48h 计算）。
pub(crate) fn born_of(data_dir: &str, account: &str) -> u32 {
    read_born(data_dir, account).unwrap_or(0)
}

pub(crate) fn write_born(data_dir: &str, account: &str, born: u32) {
    let path = newbie_path(data_dir);
    let acct = account.to_string();
    let _ = store::update_chars(&path, move |cur| {
        let mut lines: Vec<String> = Vec::new();
        let mut touched = false;
        for l in cur.lines() {
            let l = l.trim_end();
            if l.trim().is_empty() || l.starts_with('#') {
                lines.push(l.to_string());
            } else if l.split('\t').next() == Some(acct.as_str()) {
                lines.push(format!("{acct}\t{born}"));
                touched = true;
            } else {
                lines.push(l.to_string());
            }
        }
        if !touched {
            lines.push(format!("{acct}\t{born}"));
        }
        lines.join("\n") + "\n"
    });
}

// ---------------------------------------------------------------------------
// 资源存量 / 势力状态（征兵消耗、捐献、建国标记）
//
// 与 newbie.txt 同样的思路：单独一个文件，后台「保存玩家」重写 characters.txt
// 时不会把这些运行时状态丢掉。
//   account \t wood \t stone \t iron \t food \t nation
// nation = 1 表示已在主城建立势力（NATION_ESTABLISH 成功）。
// ---------------------------------------------------------------------------
pub(crate) fn player_state_path(data_dir: &str) -> String {
    format!("{data_dir}/player_state.txt")
}

pub fn read_player_state(data_dir: &str, account: &str) -> Option<([i32; 4], bool)> {
    for line in store::read_chars(&player_state_path(data_dir)).lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        if f.first() != Some(&account) {
            continue;
        }
        let mut res = [RES_INIT; 4];
        for i in 0..4 {
            if let Some(v) = f.get(i + 1).and_then(|v| v.trim().parse::<i32>().ok()) {
                res[i] = v;
            }
        }
        let nation = f.get(5).map(|v| v.trim() == "1").unwrap_or(false);
        return Some((res, nation));
    }
    None
}

pub fn write_player_state(data_dir: &str, account: &str, res: &[i32; 4], nation: bool) {
    if account.is_empty() {
        return;
    }
    let path = player_state_path(data_dir);
    let acct = account.to_string();
    let line = format!(
        "{acct}\t{}\t{}\t{}\t{}\t{}",
        res[0], res[1], res[2], res[3], if nation { 1 } else { 0 }
    );
    let _ = store::update_chars(&path, move |cur| {
        let mut lines: Vec<String> = Vec::new();
        let mut touched = false;
        for l in cur.lines() {
            let t = l.trim_end();
            if t.trim().is_empty() || t.starts_with('#') {
                lines.push(t.to_string());
            } else if t.split('\t').next() == Some(acct.as_str()) {
                lines.push(line.clone());
                touched = true;
            } else {
                lines.push(t.to_string());
            }
        }
        if !touched {
            lines.push(line.clone());
        }
        lines.join("\n") + "\n"
    });
}

// 钻石余额（AttrUser.diamondCur）：data/diamond.txt，一行 account \t value。
// 单独文件的原因和 player_state.txt 一样——后台「保存玩家」按固定列重写
// characters.txt，新增列会被丢掉。
pub(crate) fn diamond_path(data_dir: &str) -> String {
    format!("{data_dir}/diamond.txt")
}

pub(crate) fn read_diamond(data_dir: &str, account: &str) -> Option<i32> {
    for line in store::read_chars(&diamond_path(data_dir)).lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        if f.first() != Some(&account) {
            continue;
        }
        return f.get(1).and_then(|v| v.trim().parse::<i32>().ok());
    }
    None
}

pub(crate) fn write_diamond(data_dir: &str, account: &str, value: i32) {
    if account.is_empty() {
        return;
    }
    let path = diamond_path(data_dir);
    let acct = account.to_string();
    let line = format!("{acct}\t{value}");
    let _ = store::update_chars(&path, move |cur| {
        let mut lines: Vec<String> = Vec::new();
        let mut touched = false;
        for l in cur.lines() {
            let t = l.trim_end();
            if t.trim().is_empty() || t.starts_with('#') {
                lines.push(t.to_string());
            } else if t.split('\t').next() == Some(acct.as_str()) {
                lines.push(line.clone());
                touched = true;
            } else {
                lines.push(t.to_string());
            }
        }
        if !touched {
            lines.push(line.clone());
        }
        lines.join("\n") + "\n"
    });
}
