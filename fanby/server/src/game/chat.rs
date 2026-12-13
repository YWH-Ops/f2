// 联盟公告频道（频道 8 / 710 → 2100 推送）的持久化。
//
// 本作没有「同盟邮件」入口（cmd 210 无发送 UI，mail_type=2 也不渲染），
// 所以 AI 与人类之间的"指令"主要靠两条可见通道：
//   1) 公会公告（cmd 128，显示在公会信息面板，持久）；
//   2) 联盟公告频道（聊天页的「联盟公告」，710 发言 → 2100 推送）。
// 这里只负责第 2 条的落盘与读取；在线推送仍走 Shared::queue_for。
//
// 文件：<data_dir>/union_chat.txt
//   guild_id \t chat_id \t sub_type \t uid \t name \t content \t time \t position
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug)]
pub struct ChatMsg {
    pub chat_id: u64,
    pub gid: i32,
    pub sub_type: i32,
    pub uid: u32,
    pub name: String,
    pub content: String,
    pub time: u32,
    pub position: i32,
}

fn path(dir: &str) -> String {
    format!("{dir}/union_chat.txt")
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    static L: OnceLock<Mutex<()>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n")
}
fn unesc(s: &str) -> String {
    s.replace("\\t", "\t").replace("\\n", "\n")
}

pub fn append(
    dir: &str,
    gid: i32,
    uid: u32,
    name: &str,
    content: &str,
    time: u32,
    position: i32,
) -> u64 {
    let _g = lock();
    let mut msgs = load(dir);
    let chat_id = time as u64 * 1000 + (uid as u64 % 1000);
    msgs.push(ChatMsg {
        chat_id,
        gid,
        sub_type: 0,
        uid,
        name: name.to_string(),
        content: content.to_string(),
        time,
        position,
    });
    // 每个公会只留最近 200 条，文件不至于无限长。
    let mut keep: Vec<ChatMsg> = Vec::new();
    let mut n = 0usize;
    for m in msgs.iter().rev() {
        if m.gid == gid {
            n += 1;
            if n > 200 {
                continue;
            }
        }
        keep.push(m.clone());
    }
    keep.reverse();
    save(dir, &keep);
    chat_id
}

pub fn history(dir: &str, gid: i32, limit: usize) -> Vec<ChatMsg> {
    let _g = lock();
    let msgs = load(dir);
    let mut v: Vec<ChatMsg> = msgs.into_iter().filter(|m| m.gid == gid).collect();
    if v.len() > limit {
        v = v.split_off(v.len() - limit);
    }
    v
}

/// 最近一条公告内容（AI 解析指令用）。
pub fn latest(dir: &str, gid: i32) -> Option<ChatMsg> {
    history(dir, gid, 1).pop()
}

fn load(dir: &str) -> Vec<ChatMsg> {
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
        if f.len() < 8 {
            continue;
        }
        out.push(ChatMsg {
            gid: f[0].parse().unwrap_or(0),
            chat_id: f[1].parse().unwrap_or(0),
            sub_type: f[2].parse().unwrap_or(0),
            uid: f[3].parse().unwrap_or(0),
            name: unesc(f[4]),
            content: unesc(f[5]),
            time: f[6].parse().unwrap_or(0),
            position: f[7].parse().unwrap_or(0),
        });
    }
    out
}

fn save(dir: &str, msgs: &[ChatMsg]) {
    let mut out = String::from("# guild_id\tchat_id\tsub_type\tuid\tname\tcontent\ttime\tposition\n");
    for m in msgs {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            m.gid,
            m.chat_id,
            m.sub_type,
            m.uid,
            esc(&m.name),
            esc(&m.content),
            m.time,
            m.position
        ));
    }
    let _ = std::fs::write(path(dir), out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_append_and_latest() {
        let dir = crate::testutil::tmp("sd_chat");
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_str().unwrap();
        append(d, 7, 1, "甲", "第一句", 100, 1);
        append(d, 7, 2, "乙", "[AI指令] 目标 123", 101, 0);
        assert_eq!(history(d, 7, 10).len(), 2);
        assert!(latest(d, 7).unwrap().content.contains("AI指令"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
