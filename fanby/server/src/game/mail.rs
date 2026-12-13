// 系统邮件（cmd 202/204/208/211）。
//
// 客户端只把 mail_type=1（system）的行放进「邮件」页，且详情页的发件人直接
// 显示 peer_name；本作没有同盟邮件 UI（210 无发送入口、type=2 不渲染），
// 所以这里的邮件只承担「系统消息 / 战报 / AI 指令通知」这类用途。
//
// 存储：<data_dir>/mail.txt，一行一封：
//   id \t to \t from_uid \t from_name \t title \t body \t time \t read \t type \t official_pos \t attach \t got
// title/body 里的 \t \n 在写盘前转义成 \\t \\n。
use std::sync::{Mutex, OnceLock};

const HEADER: &str = "# id\tto\tfrom_uid\tfrom_name\ttitle\tbody\ttime\tread\ttype\tofficial_pos\tattach\tgot\n";

#[derive(Clone, Debug)]
pub struct Mail {
    pub id: i64,
    pub to: String,
    pub from_uid: u32,
    pub from_name: String,
    pub title: String,
    pub body: String,
    pub time: u32,
    pub read: bool,
    pub kind: i32,
    pub official_pos: i32,
    pub attach: String,
    pub got: bool,
}

fn path(dir: &str) -> String {
    format!("{dir}/mail.txt")
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    static L: OnceLock<Mutex<()>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn unescape(s: &str) -> String {
    s.replace("\\t", "\t").replace("\\n", "\n")
}
fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n")
}

fn load(dir: &str) -> Vec<Mail> {
    let mut out = Vec::new();
    let Ok(text) = std::fs::read_to_string(path(dir)) else {
        return out;
    };
    for line in text.lines() {
        let l = line.trim_end();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 12 {
            continue;
        }
        let Ok(id) = f[0].parse::<i64>() else { continue };
        out.push(Mail {
            id,
            to: f[1].to_string(),
            from_uid: f[2].parse().unwrap_or(0),
            from_name: unescape(f[3]),
            title: unescape(f[4]),
            body: unescape(f[5]),
            time: f[6].parse().unwrap_or(0),
            read: f[7] == "1",
            kind: f[8].parse().unwrap_or(1),
            official_pos: f[9].parse().unwrap_or(0),
            attach: unescape(f[10]),
            got: f[11] == "1",
        });
    }
    out
}

fn save(dir: &str, mails: &[Mail]) {
    let mut out = String::from(HEADER);
    for m in mails {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            m.id,
            m.to,
            m.from_uid,
            escape(&m.from_name),
            escape(&m.title),
            escape(&m.body),
            m.time,
            if m.read { 1 } else { 0 },
            m.kind,
            m.official_pos,
            escape(&m.attach),
            if m.got { 1 } else { 0 },
        ));
    }
    let _ = std::fs::write(path(dir), out);
}

fn now() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0)
}

/// 首次打开邮箱时补 3 封历史系统信，保持旧存档的观感。
fn seed_legacy(_dir: &str, to: &str, mails: &mut Vec<Mail>) {
    let base = 900_001;
    for (i, (title, t)) in [
        ("欢迎加入燃烧之地", 1_794_197_000u32),
        ("领地扩张开启", 1_794_180_000),
        ("每日战报", 1_794_165_000),
    ]
    .iter()
    .enumerate()
    {
        let id = base + i as i64;
        if mails.iter().any(|m| m.to == to && m.id == id) {
            continue;
        }
        mails.push(Mail {
            id,
            to: to.to_string(),
            from_uid: 0,
            from_name: "系统消息".into(),
            title: (*title).into(),
            body: "欢迎来到燃烧之地！".into(),
            time: *t,
            read: i > 0,
            kind: 1,
            official_pos: 0,
            attach: String::new(),
            got: false,
        });
    }
}

/// 202 回包：`[title, "", time, read, id, 0, has_attach, type, got_attach, official_pos]`。
pub fn inbox_json(dir: &str, to: &str) -> String {
    let _g = lock();
    let mut mails = load(dir);
    seed_legacy(dir, to, &mut mails);
    save(dir, &mails);
    let mut rows = Vec::new();
    for m in mails.iter().filter(|m| m.to == to && m.kind == 1) {
        rows.push(format!(
            "[\"{}\",\"\",{},{},{},0,{},{},{},{}]",
            escape_json(&m.title),
            m.time,
            if m.read { 1 } else { 0 },
            m.id,
            if m.attach.is_empty() { 0 } else { 1 },
            m.kind,
            if m.got { 1 } else { 0 },
            m.official_pos
        ));
    }
    format!("[{}]", rows.join(","))
}

/// 204 回包：`[id, text, attachment, confirm_content, url, reason, source]`，
/// source 必须是 0（客户端 SOUCE_RECEIVE），否则详情返回 undefined 直接抛错。
pub fn detail_json(dir: &str, to: &str, id: i64) -> String {
    let _g = lock();
    let mails = load(dir);
    let Some(m) = mails.iter().find(|m| m.to == to && m.id == id) else {
        return format!("[{id},\"\",\"\",\"\",\"\",0,0]");
    };
    format!(
        "[{id},\"{}\",\"{}\",\"\",\"\",0,0]",
        escape_json(&m.body),
        escape_json(&m.attach)
    )
}

pub fn mark_read(dir: &str, to: &str, id: i64) {
    let _g = lock();
    let mut mails = load(dir);
    if let Some(m) = mails.iter_mut().find(|m| m.to == to && m.id == id) {
        m.read = true;
        save(dir, &mails);
    }
}

pub fn set_all_read(dir: &str, to: &str) {
    let _g = lock();
    let mut mails = load(dir);
    let mut changed = false;
    for m in mails.iter_mut().filter(|m| m.to == to) {
        if !m.read {
            m.read = true;
            changed = true;
        }
    }
    if changed {
        save(dir, &mails);
    }
}

/// 208 领取附件：置 got=1，返回 [mailId]。
pub fn claim(dir: &str, to: &str, id: i64) -> String {
    let _g = lock();
    let mut mails = load(dir);
    if let Some(m) = mails.iter_mut().find(|m| m.to == to && m.id == id) {
        m.got = true;
        save(dir, &mails);
    }
    format!("[{id}]")
}

/// 写一封系统邮件（同目录下自增 id）。返回邮件 id。
pub fn send_system(dir: &str, to: &str, title: &str, body: &str, from_name: &str) -> i64 {
    let _g = lock();
    let mut mails = load(dir);
    let id = mails.iter().map(|m| m.id).max().unwrap_or(900_003) + 1;
    mails.push(Mail {
        id,
        to: to.to_string(),
        from_uid: 0,
        from_name: from_name.to_string(),
        title: title.to_string(),
        body: body.to_string(),
        time: now(),
        read: false,
        kind: 1,
        official_pos: 0,
        attach: String::new(),
        got: false,
    });
    save(dir, &mails);
    id
}

/// 给一批账号发同一封系统邮件（AI 指令的离线通知）。
pub fn send_many(dir: &str, to: &[String], title: &str, body: &str) -> usize {
    let mut n = 0;
    for acc in to {
        send_system(dir, acc, title, body, "系统消息");
        n += 1;
    }
    n
}

#[allow(dead_code)] // 未读角标：客户端未发对应 cmd
pub fn unread_count(dir: &str, to: &str) -> usize {
    let _g = lock();
    load(dir)
        .iter()
        .filter(|m| m.to == to && m.kind == 1 && !m.read)
        .count()
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mail_roundtrip_and_inbox() {
        let dir = crate::testutil::tmp("sd_mail");
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_str().unwrap();
        let id = send_system(d, "u1", "标题", "正文\t带制表", "系统消息");
        assert!(id > 900_000);
        let inbox = inbox_json(d, "u1");
        assert!(inbox.contains("标题"));
        // 种子邮件也会出现
        assert!(inbox.contains("欢迎加入燃烧之地"));
        let detail = detail_json(d, "u1", id);
        assert!(detail.contains("正文"));
        assert!(detail.ends_with(",0]"));
        // 1 封新邮件 + 种子里的「欢迎加入燃烧之地」（i==0 未读）
        assert_eq!(unread_count(d, "u1"), 2);
        set_all_read(d, "u1");
        assert_eq!(unread_count(d, "u1"), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
