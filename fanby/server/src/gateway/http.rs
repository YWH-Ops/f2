use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::load::config::Config;
use crate::logic::Shared;

// 日志已下沉到最底层的 `crate::log`（见该文件头注释：避免 ③④⑤ 层为了写日志
// 逆向依赖 ⑨ 网关层）。这里保留一条 `pub use` 让旧路径
// `gateway::http::log_line` 继续可用，本文件内部也照旧直接调用 `log_line`。
pub use crate::log::log_line;

pub fn bind_login(cfg: &Config) -> std::io::Result<TcpListener> {
    let addr = format!("{}:{}", cfg.bind, cfg.http_port);
    let l = TcpListener::bind(&addr)?;
    l.set_nonblocking(true)?;
    log_line(&format!(
        "[srv#{}] HTTP login listening on http://{addr}/paymentServer",
        cfg.instance_id
    ));
    Ok(l)
}

pub fn bind_update(cfg: &Config) -> std::io::Result<TcpListener> {
    let addr = format!("{}:{}", cfg.bind, cfg.update_port);
    let l = TcpListener::bind(&addr)?;
    l.set_nonblocking(true)?;
    log_line(&format!(
        "[srv#{}] HTTP update listening on http://{addr}/webserver/index.php",
        cfg.instance_id
    ));
    Ok(l)
}

/// Accept loop for one bound HTTP listener. Polls so `stop` can shut the
/// instance down without killing the whole process.
pub fn serve(
    l: TcpListener,
    cfg: Arc<Config>,
    update: bool,
    stop: Arc<AtomicBool>,
    shared: Arc<Shared>,
) {
    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match l.accept() {
            Ok((s, _)) => {
                let cfg = cfg.clone();
                let shared = shared.clone();
                std::thread::spawn(move || handle(s, cfg, update, shared));
            }
            Err(ref e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(e) => {
                log_line(&format!("[srv#{}] HTTP accept failed: {e}", cfg.instance_id));
                break;
            }
        }
    }
    log_line(&format!(
        "[srv#{}] HTTP {}:{} stopped",
        cfg.instance_id,
        if update { "update" } else { "login" },
        if update { cfg.update_port } else { cfg.http_port }
    ));
}

fn handle(mut s: TcpStream, cfg: Arc<Config>, update: bool, shared: Arc<Shared>) {
    // Accepted sockets must be blocking: the listener is non-blocking so the
    // accept loop can poll its stop flag.
    let _ = s.set_nonblocking(false);
    let _ = s.set_read_timeout(Some(Duration::from_secs(15)));
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        match s.read(&mut tmp) {
            Ok(0) => return,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 65536 {
                    break;
                }
            }
            Err(_) => return,
        }
    }
    // 收到完整请求头才计入请求数：后台健康探测的裸 TCP 连接直接 EOF，不算请求。
    shared.note_http();
    let head = String::from_utf8_lossy(&buf).to_string();
    let first = head.lines().next().unwrap_or("");
    log_line(&format!(
        "[srv#{}] HTTP {} {}",
        cfg.instance_id,
        if update { "update" } else { "login" },
        first
    ));

    let path = first.split_whitespace().nth(1).unwrap_or("/");
    let query = path.split('?').nth(1).unwrap_or("");
    let r = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("r="))
        .unwrap_or("");

    let body = if path.contains("askaccountinfo") {
        std::fs::read_to_string(cfg.fix("account.txt"))
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "0,10001,0,0,0".to_string())
    } else if update {
        // 冷启动的版本检查不带 ?r= 参数（GET /webserver/index.php），按参数
        // 匹配会掉进 default_reply，客户端直接报「网络不给力」。更新端口上
        // 无参数请求一律回 Updatelist；带 r= 的（LoginInfoList 等）照常分发。
        match r {
            "Updatelist" | "" => updatelist(),
            "LoginInfoList" => login_info_list(&cfg),
            "GotoServer" => goto_server(&cfg, query),
            "LeaveServer" => "{\"result\":0}".to_string(),
            _ => cfg.default_reply.clone(),
        }
    } else if path.contains("payment/request/transaction") {
        payment_transaction(&cfg, &shared, query)
    } else {
        match r {
            "LoginInfoList" => login_info_list(&cfg),
            "GotoServer" => goto_server(&cfg, query),
            "LeaveServer" => "{\"result\":0}".to_string(),
            "Updatelist" => updatelist(),
            _ => cfg.default_reply.clone(),
        }
    };

    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = s.write_all(resp.as_bytes());
    let _ = s.flush();
}

fn updatelist() -> String {
    "{\"latest_version\":\"0.2.30.7740\",\"latest-version\":\"0.2.30.7740\",\
\"binary_updated\":0,\"download_url\":\"\",\"patch_servers\":\"\",\"patch_server_url\":\"\",\
\"data_updated_list\":[]}"
        .to_string()
}

fn login_info_list(cfg: &Config) -> String {
    // The 区服列表 the client shows is generated from the admin registry
    // (data/servers.txt), so a 区服 created in the back office is selectable in
    // game right away. closed rows stay hidden, maintenance rows are flagged so
    // the client greys them out. The client parser (LoginLogic.js onRequestServerList)
    // reads a JSON ARRAY: [server_entries, bulletins, csv, null, login_time] —
    // csv entry = "id;name" joined by ',' with names percent-encoded.
    let rows = crate::gateway::admin_http::client_servers();
    if !rows.is_empty() {
        let entries: Vec<String> = rows
            .iter()
            .map(|r| {
                format!(
                    "{{\"server_id\":{},\"name\":\"{}\",\"server_host\":\"{}\",\"server_port\":{},\
\"open_time\":0,\"flag_new\":{},\"flag_maintain\":{},\"flag_recommand\":{}}}",
                    r.id,
                    escape(&r.name),
                    escape(&r.host),
                    r.port,
                    if r.maintain { 0 } else { 1 },
                    if r.maintain { 1 } else { 0 },
                    if r.id == rows[0].id { 1 } else { 0 },
                )
            })
            .collect();
        let entries = entries.join(",");
        let csv: Vec<String> = rows
            .iter()
            .map(|r| format!("{};{}", r.id, urlencode(&r.name)))
            .collect();
        return format!("[[{entries}],[],\"{csv}\",null,0]", csv = csv.join(","));
    }
    login_info_fixture(cfg)
}

/// Percent-encode everything except unreserved characters (encodeURIComponent).
fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Fallback for a registry-less data dir: the hand-tuned single-server fixture.
fn login_info_fixture(cfg: &Config) -> String {
    if let Ok(s) = std::fs::read_to_string(cfg.fix("login_info_list.json")) {
        if !s.trim().is_empty() {
            return s
                .trim()
                .replace("{host}", &cfg.advertise_host)
                .replace("{port}", &cfg.advertise_port.to_string())
                .replace("{name}", &escape(&cfg.server_name));
        }
    }
    let host = escape(&cfg.advertise_host);
    let name = escape(&cfg.server_name);
    let port = cfg.advertise_port;
    // One entry: id,name,host,port,open_time,flag_new,flag_maintain,flag_recommand
    let csv = match std::fs::read_to_string(cfg.fix("serverlist.csv")) {
        Ok(s) if !s.trim().is_empty() => s
            .trim()
            .replace("{host}", &cfg.advertise_host)
            .replace("{port}", &port.to_string())
            .replace("{name}", &cfg.server_name),
        _ => format!("1,{name},{host},{port},0,1,0,1"),
    };
    let info = format!(
        "{{\"server_id\":1,\"name\":\"{name}\",\"server_host\":\"{host}\",\"server_port\":{port},\
\"open_time\":0,\"flag_new\":1,\"flag_maintain\":0,\"flag_recommand\":1}}"
    );
    format!(
        "{{\"result\":0,\"code\":0,\"strLoginServerList\":\"{csv}\",\"loginServerList\":\"{csv}\",\
\"loginServerInfoList\":[{info}],\"lastServerInfoList\":[{info}],\"lastServerInfo\":{info},\
\"lastServerId\":1,\"loginServerListLen\":1,\"loginServerListSeq\":\"1\",\
\"loginServerListMap\":\"1:{name};\",\"loginServerListUserNameMap\":\"\",\
\"server_id\":1,\"server_host\":\"{host}\",\"server_port\":{port},\"name\":\"{name}\",\
\"open_time\":0,\"flag_new\":1,\"flag_maintain\":0,\"flag_recommand\":1}}"
    )
}

fn goto_server(cfg: &Config, query: &str) -> String {
    // `?r=GotoServer&server_id=<id>`: answer with the address of the 区服 the
    // player just picked, so choosing 区服 #2 really lands on #2's game port.
    let want: Option<u32> = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("server_id="))
        .and_then(|v| v.parse().ok());
    let picked = crate::gateway::admin_http::client_servers()
        .into_iter()
        .find(|r| Some(r.id) == want);
    let (id, name, host, port) = match picked {
        Some(r) => (r.id, r.name, r.host, r.port),
        None => (
            cfg.instance_id,
            cfg.server_name.clone(),
            cfg.advertise_host.clone(),
            cfg.advertise_port,
        ),
    };
    format!(
        "{{\"result\":0,\"code\":0,\"server_host\":\"{}\",\"server_port\":{port},\
\"server_id\":{id},\"name\":\"{}\"}}",
        escape(&host),
        escape(&name)
    )
}

/// 渠道支付下单（客户端 PurchaseData.requestPurchase 的 GET）。单机渠道包
/// 没有 Google 结算环境，SDK payProduct 不会回调，所以「请求到达」即视为
/// 支付成功：给角色加钻石并推送 90005 属性刷新。返回值会被客户端当成订单号
/// 传给原生 SDK，任意非 "fail" 字符串即可；账号无角色时回 "fail" 让客户端
/// 走 cant_get_orderid 提示，而不是静默扣款。
fn payment_transaction(cfg: &Config, shared: &Shared, query: &str) -> String {
    let param = |key: &str| -> String {
        query
            .split('&')
            .find_map(|kv| kv.strip_prefix(&format!("{key}=")))
            .unwrap_or("")
            .to_string()
    };
    let account = ["accountId", "accountName", "playerId"]
        .iter()
        .map(|k| param(k))
        .find(|v| !v.is_empty())
        .unwrap_or_default();
    if account.is_empty() {
        return "fail".to_string();
    }
    let diamond: i32 = param("diamond").parse().unwrap_or(0);
    let product = param("productId");
    match crate::logic::grant_purchase(shared, cfg, &account, &product, diamond) {
        crate::logic::PurchaseOutcome::Delivered(pkt) => {
            shared.queue_for(&account, pkt);
            let order = format!("mock-{}-{}", account, crate::logic::unix_now());
            log_line(&format!(
                "[srv#{}] [purchase] order {} product {} diamond +{diamond}",
                cfg.instance_id, order, product
            ));
            order
        }
        // 重复请求：仍回一个订单号让客户端继续走 SDK，但不重复加钻石。
        crate::logic::PurchaseOutcome::Duplicate => {
            format!("mock-{}-dup-{}", account, crate::logic::unix_now())
        }
        crate::logic::PurchaseOutcome::NoChar => "fail".to_string(),
    }
}

fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out
}
