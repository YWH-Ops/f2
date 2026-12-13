//! 区服注册表 `data/servers.txt`（一行一个区服）。
//!
//! 从 `admin.rs` 整体迁出：后台 UI 只负责渲染，读写规则在这里。
//! 落盘走 `data::atomic`，避免后台保存时被强杀留下半截注册表 ——
//! 那会让自启时少起一个区服，且没有任何报错。

use crate::data::atomic;

const SERVERS_PATH: &str = "data/servers.txt";

const SERVERS_HEADER: &str = "\
# 区服注册表 —— 后台「区服管理」页读写这一个文件
# id\tname\tstatus\thost\tgame_port\thttp_port\tupdate_port\tnote
# status: open=开放（开机自启） maintenance=维护中（需手动启动） closed=关闭（禁止启动）
# 区服 #1 使用 data/ 作为数据目录（沿用原有夹具与存档），其余使用 data/server_<id>/
";

#[derive(Clone, Debug)]
pub struct ServerRow {
    pub id: u32,
    pub name: String,
    pub status: String,
    pub host: String,
    pub game_port: u16,
    pub http_port: u16,
    pub update_port: u16,
    pub note: String,
}

impl ServerRow {
    /// 区服 #1 keeps the original `data/` so the tuned fixtures and the
    /// existing characters.txt keep working untouched; every other 区服 gets
    /// its own directory.
    pub fn data_dir(&self) -> String {
        if self.id <= 1 {
            "data".to_string()
        } else {
            format!("data/server_{}", self.id)
        }
    }

    pub fn line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.id,
            self.name,
            self.status,
            self.host,
            self.game_port,
            self.http_port,
            self.update_port,
            self.note
        )
    }

    pub fn from_fields(f: &[String]) -> Option<ServerRow> {
        if f.len() < 5 {
            return None;
        }
        let id: u32 = f[0].trim().parse().ok()?;
        let game_port: u16 = f[4].trim().parse().unwrap_or(9100);
        // Legacy 6-column rows were `id name status host port note`, i.e. the
        // 6th column was free text. Anything that does not parse as a port is
        // read as the note and the ports default to the old offsets.
        let legacy = f.len() == 6 && f[5].trim().parse::<u16>().is_err();
        let shift = id.saturating_sub(1) as u16;
        let (http_port, update_port, note) = if legacy {
            (8090 + shift * 10, 8800 + shift * 10, f[5].trim().to_string())
        } else {
            (
                f.get(5).and_then(|v| v.trim().parse().ok()).unwrap_or(8090),
                f.get(6)
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(8800),
                f.get(7).cloned().unwrap_or_default(),
            )
        };
        Some(ServerRow {
            id,
            name: f[1].trim().to_string(),
            status: f[2].trim().to_string(),
            host: f[3].trim().to_string(),
            game_port,
            http_port,
            update_port,
            note,
        })
    }
}

pub fn load_servers() -> Vec<ServerRow> {
    let mut rows = Vec::new();
    if let Ok(text) = std::fs::read_to_string(SERVERS_PATH) {
        for l in text.lines() {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            let f: Vec<String> = l.split('\t').map(|s| s.to_string()).collect();
            if let Some(r) = ServerRow::from_fields(&f) {
                rows.push(r);
            }
        }
    }
    rows.sort_by_key(|r| r.id);
    rows
}

pub fn save_servers(rows: &[ServerRow]) {
    let body = rows
        .iter()
        .map(|r| r.line())
        .collect::<Vec<_>>()
        .join("\n");
    // 原子替换：注册表写坏会让开机自启少起区服，且静默无报错。
    let _ = atomic::write(SERVERS_PATH, &format!("{SERVERS_HEADER}{body}\n"));
}

pub fn find_server(id: u32) -> Option<ServerRow> {
    load_servers().into_iter().find(|r| r.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(s: &str) -> Vec<String> {
        s.split('\t').map(|v| v.to_string()).collect()
    }

    #[test]
    fn parses_current_eight_column_rows() {
        let r = ServerRow::from_fields(&fields("2\t风花雪月\topen\t0.0.0.0\t9110\t8100\t8810\t测试")).unwrap();
        assert_eq!(r.id, 2);
        assert_eq!(r.name, "风花雪月");
        assert_eq!(r.game_port, 9110);
        assert_eq!(r.http_port, 8100);
        assert_eq!(r.update_port, 8810);
        assert_eq!(r.note, "测试");
        assert_eq!(r.data_dir(), "data/server_2");
    }

    #[test]
    fn legacy_six_column_row_keeps_note_and_defaults_ports() {
        // 老格式：`id name status host port 备注`，第 6 列是备注不是 http_port
        let r = ServerRow::from_fields(&fields("3\t老区\topen\t0.0.0.0\t9130\t手写备注")).unwrap();
        assert_eq!(r.note, "手写备注");
        assert_eq!(r.http_port, 8110);
        assert_eq!(r.update_port, 8820);
    }

    #[test]
    fn row_with_too_few_columns_is_skipped() {
        assert!(ServerRow::from_fields(&fields("4\t缺列")).is_none());
    }

    #[test]
    fn first_server_uses_shared_data_dir() {
        let r = ServerRow::from_fields(&fields("1\t力挺扫雪\topen\t0.0.0.0\t9100\t8090\t8800\t")).unwrap();
        assert_eq!(r.data_dir(), "data");
    }
}
