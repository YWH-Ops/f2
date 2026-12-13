// Admin backend: one HTTP service (default 127.0.0.1:8091) that serves the
// management UI and a small REST API. It owns three things:
//
//   1. admin accounts      -> data/admins.txt   (username \t salt \t hash)
//   2. the server registry -> data/servers.txt  (one row per 区服)
//   3. the running 区服     -> this process hosts every game server as a set of
//                             threads with its own TCP/HTTP listeners and its
//                             own data dir, so "一个后台管多个区服" is real
//                             rather than a CSV with ports in it.
//
// Registry row (tab separated):
//   id \t name \t status \t host \t game_port \t http_port \t update_port \t note
// `status` is the operator intent (open / maintenance / closed); `running` is
// runtime truth and is never persisted.
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::load::config::Config;
use crate::gateway::http;
use crate::log::log_line;
use crate::logic;
use crate::data::store;

const ADMINS_PATH: &str = "data/admins.txt";
const ADMIN_HTML: &str = include_str!("admin.html");
const SESSION_TTL_SECS: u64 = 8 * 3600;

static BASE: OnceLock<Arc<Config>> = OnceLock::new();

fn base() -> Arc<Config> {
    BASE.get()
        .cloned()
        .unwrap_or_else(|| Arc::new(Config::default()))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn counter() -> &'static AtomicU64 {
    static C: AtomicU64 = AtomicU64::new(0);
    &C
}

// ---------------------------------------------------------------- sha256 ---
// Compact public-domain style SHA-256 so the crate stays dependency-free.
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bitlen = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut ff, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & ff) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = ff;
            ff = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(ff);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hash_password(salt: &str, pass: &str) -> String {
    hex(&sha256(format!("{salt}:{pass}").as_bytes()))
}

fn new_salt() -> String {
    let n = counter().fetch_add(1, Ordering::Relaxed);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64 ^ d.as_secs())
        .unwrap_or(0);
    hex(&sha256(format!("{now}-{n}-salt").as_bytes()))[..16].to_string()
}

fn new_token(user: &str) -> String {
    let n = counter().fetch_add(1, Ordering::Relaxed);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    hex(&sha256(format!("{user}-{now}-{n}-token").as_bytes()))[..32].to_string()
}

// --------------------------------------------------------------- admins ----
fn read_admin_rows() -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    if let Ok(t) = std::fs::read_to_string(ADMINS_PATH) {
        for l in t.lines() {
            if l.trim().is_empty() || l.trim_start().starts_with('#') {
                continue;
            }
            let f: Vec<String> = l.trim().split('\t').map(|s| s.to_string()).collect();
            if f.len() >= 3 {
                rows.push(f);
            }
        }
    }
    rows
}

fn write_admin_rows(rows: &[Vec<String>]) {
    let body = rows
        .iter()
        .map(|r| r.join("\t"))
        .collect::<Vec<_>>()
        .join("\n");
    let _ = std::fs::write(ADMINS_PATH, body + "\n");
}

// -------------------------------------------------------------- sessions ---
struct Session {
    user: String,
    expires: u64,
}

fn sessions() -> &'static Mutex<HashMap<String, Session>> {
    static S: OnceLock<Mutex<HashMap<String, Session>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

fn session_user(token: &str) -> Option<String> {
    let mut m = sessions().lock().unwrap_or_else(|e| e.into_inner());
    let t = now();
    m.retain(|_, s| s.expires > t);
    m.get(token).map(|s| s.user.clone())
}

// ------------------------------------------------------------ registry -----
// 注册表读写整体在 load 层（`crate::load::registry`）；后台这里只做 UI。
pub use crate::load::registry::{find_server, load_servers, save_servers, ServerRow};

/// One row of the 区服列表 the game client renders on its login screen.
#[derive(Clone, Debug)]
pub struct ClientServer {
    pub id: u32,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub maintain: bool,
}

/// The client-visible 区服列表, derived from this registry so that a 区服 the
/// operator creates in the back office shows up in game without editing any
/// fixture. `closed` rows are hidden entirely; `maintenance` rows are still
/// listed but flagged so the client greys them out.
pub fn client_servers() -> Vec<ClientServer> {
    load_servers()
        .into_iter()
        .filter(|r| r.status != "closed")
        .map(|r| ClientServer {
            id: r.id,
            name: r.name,
            host: r.host,
            port: r.game_port,
            maintain: r.status == "maintenance",
        })
        .collect()
}

// ------------------------------------------------------- instance runtime --
struct Running {
    stop: Arc<AtomicBool>,
    threads: Vec<std::thread::JoinHandle<()>>,
    /// 运行时统计：连接数 / 最后连接时间 / HTTP 请求数 / 最近来源
    shared: Arc<logic::Shared>,
    /// 启动时的注册表快照（端口/地址，供健康探测与诊断用）
    row: ServerRow,
    started_at: u64,
}

fn running() -> &'static Mutex<HashMap<u32, Running>> {
    static R: OnceLock<Mutex<HashMap<u32, Running>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(HashMap::new()))
}

fn is_running(id: u32) -> bool {
    running()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains_key(&id)
}

/// 区服真实状态：Stopped=不在运行表；Faulty=服务线程退出或端口探测失败
/// （UI 显示「异常」，可停止后重启）；Running=三个端口都能建立 TCP 连接。
enum Health {
    Running,
    Faulty(String),
    Stopped,
}

fn health_str(h: &Health) -> &'static str {
    match h {
        Health::Running => "running",
        Health::Faulty(_) => "faulty",
        Health::Stopped => "stopped",
    }
}

fn health_msg(h: &Health) -> &str {
    match h {
        Health::Running | Health::Stopped => "",
        Health::Faulty(m) => m.as_str(),
    }
}

/// 本机 127.0.0.1 对端口的 TCP 探测：能建立连接 = 该端口确实在监听。
fn probe_port(port: u16) -> bool {
    let Ok(addr) = format!("127.0.0.1:{port}").parse::<SocketAddr>() else {
        return false;
    };
    TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(1500)).is_ok()
}

fn health_of(id: u32) -> Health {
    let m = running().lock().unwrap_or_else(|e| e.into_inner());
    let Some(r) = m.get(&id) else {
        return Health::Stopped;
    };
    // 线程存活：三个线程的顺序是 game / login / update（start_instance 中的顺序）
    let names = ["game", "login", "update"];
    let dead: Vec<&str> = r
        .threads
        .iter()
        .enumerate()
        .filter(|(_, t)| t.is_finished())
        .map(|(i, _)| names.get(i).copied().unwrap_or("?"))
        .collect();
    if !dead.is_empty() {
        return Health::Faulty(format!(
            "{} 服务线程已退出，实例实际已停止（点「停止」清理后重新启动）",
            dead.join("、")
        ));
    }
    for (name, port) in [
        ("游戏", r.row.game_port),
        ("登录", r.row.http_port),
        ("更新", r.row.update_port),
    ] {
        if !probe_port(port) {
            return Health::Faulty(format!(
                "{name}端口 {port} 探测失败：本机 127.0.0.1:{port} 无法建立 TCP 连接"
            ));
        }
    }
    Health::Running
}

/// 清理已全部退出的实例：接受线程都结束时立即从运行表移除，
/// 避免 UI 把死实例一直显示为「运行中」。
fn reap_dead() {
    let mut m = running().lock().unwrap_or_else(|e| e.into_inner());
    let dead: Vec<u32> = m
        .iter()
        .filter(|(_, r)| r.threads.iter().all(|t| t.is_finished()))
        .map(|(id, _)| *id)
        .collect();
    for id in dead {
        if let Some(r) = m.remove(&id) {
            for t in r.threads {
                let _ = t.join();
            }
            log_line(&format!(
                "[admin] 区服 #{} 的服务线程已全部退出，实例自动标记为已停止",
                id
            ));
        }
    }
}

/// (活跃连接, 累计连接, 最后连接 unix 秒, HTTP 请求数, 最近来源) for one 区服
fn stats_of(id: u32) -> (u64, u64, u64, u64, Vec<String>) {
    let m = running().lock().unwrap_or_else(|e| e.into_inner());
    m.get(&id)
        .map(|r| {
            let s = &r.shared.stats;
            (
                s.conn_active.load(Ordering::Relaxed),
                s.conn_total.load(Ordering::Relaxed),
                s.last_conn.load(Ordering::Relaxed),
                s.http_reqs.load(Ordering::Relaxed),
                s.peers(),
            )
        })
        .unwrap_or((0, 0, 0, 0, Vec::new()))
}

fn ago_text(ts: u64) -> String {
    if ts == 0 {
        return "从未".into();
    }
    let s = now().saturating_sub(ts);
    if s < 60 {
        format!("{s} 秒前")
    } else if s < 3600 {
        format!("{} 分钟前", s / 60)
    } else if s < 86400 {
        format!("{} 小时前", s / 3600)
    } else {
        format!("{} 天前", s / 86400)
    }
}

fn uptime_text(secs: u64) -> String {
    if secs < 60 {
        format!("{secs} 秒")
    } else if secs < 3600 {
        format!("{} 分 {} 秒", secs / 60, secs % 60)
    } else if secs < 86400 {
        format!("{} 小时 {} 分", secs / 3600, (secs % 3600) / 60)
    } else {
        format!("{} 天 {} 小时", secs / 86400, (secs % 86400) / 3600)
    }
}

/// 给「对外 host」的可达性提示：客户端 NetworkState 失败时最常见的就是这里配错。
fn advertise_hint(host: &str) -> String {
    match host {
        "127.0.0.1" | "localhost" => {
            "回环地址：只有本机能连。模拟器需要 adb reverse 端口转发；真机需要改成本机局域网 IP（或配 hosts / 端口映射）。".to_string()
        }
        "10.0.2.2" => {
            "10.0.2.2 是安卓模拟器（NAT 网络）中宿主机的网关地址：仅模拟器内部可达。真机要改为宿主机局域网 IP，或配置 hosts / 端口转发。".to_string()
        }
        "0.0.0.0" | "::" | "" => {
            "0.0.0.0 是监听通配地址，不能作为客户端连接地址，请改成具体 IP 或域名。".to_string()
        }
        h => format!(
            "客户端将从 {h}:<游戏端口> 连接。请确认设备到宿主机网络可达（同一局域网 / 已配 hosts / 已做端口转发）。"
        ),
    }
}

/// 最近与该实例相关的日志行（server.log 中 [srv#<id>] 的行，最新在后）
fn recent_log(id: u32, max: usize) -> Vec<String> {
    let text = std::fs::read_to_string("server.log").unwrap_or_default();
    let pat = format!("[srv#{id}");
    let mut out: Vec<String> = text
        .lines()
        .filter(|l| l.contains(&pat))
        .map(|l| l.to_string())
        .collect();
    // 只保留最后 max 行，且保持时间顺序（旧→新）
    if out.len() > max {
        out = out.split_off(out.len() - max);
    }
    out
}

/// Bind every listener first, then spawn the accept loops. Binding up front
/// means a port clash is reported to the UI instead of dying inside a thread.
fn start_instance(row: &ServerRow) -> Result<(), String> {
    if is_running(row.id) {
        return Err("该区服已经在运行".into());
    }
    if row.status == "closed" {
        return Err("区服状态为「关闭」，请先改成「开放」".into());
    }
    let dir = row.data_dir();
    let _ = std::fs::create_dir_all(&dir);
    store::ensure_chars(&format!("{dir}/characters.txt"));

    let cfg = Arc::new(base().instance(
        row.id,
        &row.name,
        &row.host,
        row.game_port,
        row.http_port,
        row.update_port,
        &dir,
    ));

    let game = logic::bind_game(&cfg)
        .map_err(|e| format!("游戏端口 {} 绑定失败：{e}", cfg.game_port))?;
    let login = http::bind_login(&cfg)
        .map_err(|e| format!("登录端口 {} 绑定失败：{e}", cfg.http_port))?;
    let update = http::bind_update(&cfg)
        .map_err(|e| format!("更新端口 {} 绑定失败：{e}", cfg.update_port))?;

    let stop = Arc::new(AtomicBool::new(false));
    let shared = Arc::new(logic::Shared::new(&cfg.data_dir));

    let mut threads = Vec::with_capacity(3);
    {
        let (l, c, s, sh) = (game, cfg.clone(), stop.clone(), shared.clone());
        threads.push(std::thread::spawn(move || logic::serve(l, c, sh, s)));
    }
    {
        let (l, c, s, sh) = (login, cfg.clone(), stop.clone(), shared.clone());
        threads.push(std::thread::spawn(move || http::serve(l, c, false, s, sh)));
    }
    {
        let (l, c, s, sh) = (update, cfg.clone(), stop.clone(), shared.clone());
        threads.push(std::thread::spawn(move || http::serve(l, c, true, s, sh)));
    }
    // AI 玩家（第 4 个线程）：按 data/ai_plan.txt 补号并起 tick 循环。
    // 没有配置时它只空转（enabled=0），不影响区服启动。
    threads.push(crate::game::ai::start(cfg.clone(), shared.clone(), stop.clone()));

    // 占城数按真实城池状态校正一次：累加字段在城池状态重置后会残留成
    // 「公会已占领 N 座城」的假象（用户反馈「没占领城池却显示占领」）。
    crate::game::guild::sync_city_counts(&dir);

    running()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(
            row.id,
            Running {
                stop,
                threads,
                shared,
                row: row.clone(),
                started_at: now(),
            },
        );
    log_line(&format!(
        "[admin] 区服 #{} 「{}」已启动 game={} login={} update={} data={}",
        row.id, row.name, row.game_port, row.http_port, row.update_port, dir
    ));
    Ok(())
}

fn stop_instance(id: u32) -> Result<(), String> {
    let r = running()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&id)
        .ok_or_else(|| "该区服没有在运行".to_string())?;
    r.stop.store(true, Ordering::Relaxed);
    for t in r.threads {
        let _ = t.join();
    }
    log_line(&format!("[admin] 区服 #{id} 已停止"));
    Ok(())
}

/// Make sure a registry exists; 区服 #1 is seeded from the command line so
/// `run-server.bat` keeps working exactly as before.
pub fn bootstrap(base: &Arc<Config>) {
    let _ = BASE.set(base.clone());
    if load_servers().is_empty() {
        let row = ServerRow {
            id: 1,
            name: base.server_name.clone(),
            status: "open".into(),
            host: base.advertise_host.clone(),
            game_port: base.game_port,
            http_port: base.http_port,
            update_port: base.update_port,
            note: "由命令行参数创建".into(),
        };
        save_servers(&[row]);
        log_line("[admin] 已创建 data/servers.txt 并写入区服 #1");
    }
}

/// Start every 区服 the operator marked open.
pub fn autostart(_base: &Arc<Config>) {
    for row in load_servers() {
        if row.status == "open" {
            if let Err(e) = start_instance(&row) {
                log_line(&format!("[admin] 区服 #{} 启动失败：{e}", row.id));
            }
        }
    }
}

// ------------------------------------------------------------- http glue ---
struct Req {
    method: String,
    path: String,
    query: HashMap<String, String>,
    auth: String,
    body: String,
    peer: SocketAddr,
}

/// Bind the admin port and run the accept loop forever.
pub fn serve(base: Arc<Config>) {
    let _ = BASE.set(base.clone());
    if base.admin_port == 0 {
        log_line("[admin] --admin-port 0, 管理后台已禁用，进程保持运行");
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
    let addr = format!("{}:{}", base.admin_bind, base.admin_port);
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            log_line(&format!("[admin] bind {addr} failed: {e}"));
            return;
        }
    };
    log_line(&format!("[admin] 管理后台 http://{addr}/"));
    for s in listener.incoming() {
        if let Ok(s) = s {
            std::thread::spawn(move || handle(s));
        }
    }
}

fn handle(mut s: TcpStream) {
    let peer = s
        .peer_addr()
        .unwrap_or_else(|_| "0.0.0.0:0".parse().unwrap());
    let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(15)));
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let head_end = loop {
        match s.read(&mut tmp) {
            Ok(0) => return,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break p + 4;
                }
                if buf.len() > 1 << 20 {
                    return;
                }
            }
            Err(_) => return,
        }
    };
    // keep reading until the full body (Content-Length) has arrived
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let clen = head
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case("content-length")
                .then(|| v.trim().parse::<usize>().ok())?
        })
        .unwrap_or(0);
    while buf.len() < head_end + clen {
        match s.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(_) => break,
        }
    }
    let first = head.lines().next().unwrap_or("");
    let method = first.split_whitespace().next().unwrap_or("").to_string();
    let full_path = first.split_whitespace().nth(1).unwrap_or("/");
    let (path, qs) = full_path.split_once('?').unwrap_or((full_path, ""));
    let query: HashMap<String, String> = qs
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), urldecode(v)))
        .collect();
    let auth = head
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case("authorization")
                .then(|| v.trim().to_string())
        })
        .unwrap_or_default();
    let body = String::from_utf8_lossy(&buf[head_end..head_end + clen.min(buf.len() - head_end)])
        .to_string();
    let req = Req {
        method,
        path: path.to_string(),
        query,
        auth,
        body,
        peer,
    };
    let (ctype, resp) = route(&req);
    let r = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {ctype}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{}",
        resp.len(),
        resp
    );
    let _ = s.write_all(r.as_bytes());
    let _ = s.flush();
}

fn urldecode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 3 <= b.len() => {
                let hexv = std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("");
                out.push(u8::from_str_radix(hexv, 16).unwrap_or(b'%'));
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn json_ok(v: &str) -> (String, String) {
    ("application/json".into(), v.to_string())
}
fn json_err(msg: &str) -> (String, String) {
    (
        "application/json".into(),
        format!("{{\"ok\":false,\"error\":\"{}\"}}", jescape(msg)),
    )
}

fn jescape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

// tiny JSON field getter: works for "key":"value" and "key":123
fn jstr(body: &str, key: &str) -> String {
    let pat = format!("\"{key}\"");
    let Some(p) = body.find(&pat) else {
        return String::new();
    };
    let rest = &body[p + pat.len()..];
    let Some(c) = rest.find(':') else {
        return String::new();
    };
    let rest = rest[c + 1..].trim_start();
    if let Some(stripped) = rest.strip_prefix('"') {
        let mut out = String::new();
        let mut it = stripped.chars();
        while let Some(ch) = it.next() {
            match ch {
                '\\' => match it.next() {
                    Some('n') => out.push('\n'),
                    Some('u') => {
                        let hexs: String = it.by_ref().take(4).collect();
                        if let Some(ch) = u32::from_str_radix(&hexs, 16).ok().and_then(char::from_u32)
                        {
                            out.push(ch);
                        }
                    }
                    Some(other) => out.push(other),
                    None => {}
                },
                '"' => break,
                ch => out.push(ch),
            }
        }
        out
    } else {
        let end = rest
            .find(|ch: char| ch == ',' || ch == '}' || ch.is_whitespace())
            .unwrap_or(rest.len());
        rest[..end].trim().to_string()
    }
}

// ---------------------------------------------------------------- routing --
fn route(req: &Req) -> (String, String) {
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => ("text/html".into(), ADMIN_HTML.to_string()),
        ("POST", "/api/register") => api_register(req),
        ("POST", "/api/login") => api_login(req),
        (_, "/api/logout") => {
            let t = bearer(req);
            sessions()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&t);
            json_ok("{\"ok\":true}")
        }
        ("GET", "/api/bootstrap") => api_bootstrap(),
        _ if req.path.starts_with("/api/") => match session_user(&bearer(req)) {
            None => json_err("未登录或会话已过期"),
            Some(user) => api_authed(req, &user),
        },
        _ => ("text/html".into(), "<h1>404</h1>".into()),
    }
}

fn bearer(req: &Req) -> String {
    req.auth
        .strip_prefix("Bearer ")
        .unwrap_or(&req.auth)
        .trim()
        .to_string()
}

/// Lets the login screen know whether it should offer self-registration.
fn api_bootstrap() -> (String, String) {
    let has_admin = !read_admin_rows().is_empty();
    json_ok(&format!(
        "{{\"ok\":true,\"hasAdmin\":{has_admin},\"servers\":{}}}",
        load_servers().len()
    ))
}

fn api_register(req: &Req) -> (String, String) {
    let user = jstr(&req.body, "username").trim().to_string();
    let pass = jstr(&req.body, "password");
    if user.is_empty() || pass.len() < 4 {
        return json_err("用户名不能为空，密码至少 4 位");
    }
    // Remote callers may only register while the admin list is still empty
    // (first-run bootstrap on a LAN-bound instance). After that, adding an
    // admin requires being logged in — otherwise anyone who can reach the
    // port could mint themselves an account.
    let rows = read_admin_rows();
    // 准入规则统一在 auth::policy，别在这里另写一套。
    if !crate::auth::policy::may_register_admin(rows.len(), req.peer.ip().is_loopback()) {
        return json_err("已有管理员，请用现有管理员在本机登录后再添加");
    }
    if rows.iter().any(|r| r[0] == user) {
        return json_err("该管理员已存在");
    }
    let mut rows = rows;
    let salt = new_salt();
    rows.push(vec![
        user.clone(),
        salt.clone(),
        hash_password(&salt, &pass),
    ]);
    write_admin_rows(&rows);
    log_line(&format!("[admin] registered admin {user} from {}", req.peer));
    json_ok("{\"ok\":true}")
}

fn api_login(req: &Req) -> (String, String) {
    let user = jstr(&req.body, "username").trim().to_string();
    let pass = jstr(&req.body, "password");
    for row in read_admin_rows() {
        if row[0] == user && hash_password(&row[1], &pass) == row[2] {
            let token = new_token(&user);
            sessions()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(
                    token.clone(),
                    Session {
                        user: user.clone(),
                        expires: now() + SESSION_TTL_SECS,
                    },
                );
            log_line(&format!("[admin] login {user} from {}", req.peer));
            return json_ok(&format!(
                "{{\"ok\":true,\"token\":\"{token}\",\"user\":\"{}\"}}",
                jescape(&user)
            ));
        }
    }
    json_err("用户名或密码错误")
}

fn api_authed(req: &Req, user: &str) -> (String, String) {
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/me") => json_ok(&format!("{{\"ok\":true,\"user\":\"{}\"}}", jescape(user))),
        ("GET", "/api/servers") => api_servers_list(),
        ("GET", "/api/servers/diagnose") => api_server_diagnose(req),
        ("POST", "/api/servers/save") => api_servers_save(req),
        (_, "/api/servers/delete") => api_servers_delete(req),
        ("POST", "/api/servers/start") => api_servers_toggle(req, true),
        ("POST", "/api/servers/stop") => api_servers_toggle(req, false),
        ("GET", "/api/players") => api_players(req),
        ("POST", "/api/players/save") => api_players_save(req),
        (_, "/api/players/delete") => api_players_delete(req),
        ("GET", "/api/ai/list") => api_ai_list(req),
        ("GET", "/api/ai/plan") => api_ai_plan(req),
        ("POST", "/api/ai/plan") => api_ai_plan_save(req),
        ("POST", "/api/ai/update") => api_ai_update(req),
        // 托管名单与「立即行动」：此前只有玩家侧（dispatch 的 341）能开关托管，
        // 后台没有入口，`ai::host_list/is_hosting/nudge_now` 一直是死代码。
        ("GET", "/api/ai/hosts") => api_ai_hosts(req),
        ("POST", "/api/ai/host") => api_ai_host(req),
        ("POST", "/api/ai/nudge") => api_ai_nudge(req),
        ("GET", "/api/admins") => api_admins_list(),
        ("POST", "/api/admins/save") => api_admins_save(req),
        _ => json_err("未知接口"),
    }
}

// ---------------------------------------------------------------- servers --
fn count_players(dir: &str) -> usize {
    let text = store::read_chars(&format!("{dir}/characters.txt"));
    text.lines()
        .filter(|l| {
            let l = l.trim();
            !l.is_empty() && !l.starts_with('#') && l.split('\t').count() >= 7
        })
        .count()
}

fn api_servers_list() -> (String, String) {
    reap_dead();
    let items: Vec<String> = load_servers()
        .iter()
        .map(|r| {
            let dir = r.data_dir();
            let h = health_of(r.id);
            let (active, total, last_conn, http_reqs, _) = stats_of(r.id);
            format!(
                "{{\"id\":{},\"name\":\"{}\",\"status\":\"{}\",\"host\":\"{}\",\
\"port\":{},\"http_port\":{},\"update_port\":{},\"note\":\"{}\",\
\"running\":{},\"health\":\"{}\",\"health_msg\":\"{}\",\
\"game_conns\":{},\"game_conns_total\":{},\"last_game_conn\":{},\
\"last_game_conn_ago\":\"{}\",\"http_reqs\":{},\"advertise\":\"{}:{}\",\
\"players\":{},\"data_dir\":\"{}\"}}",
                r.id,
                jescape(&r.name),
                jescape(&r.status),
                jescape(&r.host),
                r.game_port,
                r.http_port,
                r.update_port,
                jescape(&r.note),
                matches!(h, Health::Running),
                health_str(&h),
                jescape(health_msg(&h)),
                active,
                total,
                last_conn,
                jescape(&ago_text(last_conn)),
                http_reqs,
                jescape(&r.host),
                r.game_port,
                count_players(&dir),
                jescape(&dir)
            )
        })
        .collect();
    json_ok(&format!("{{\"ok\":true,\"servers\":[{}]}}", items.join(",")))
}

fn api_servers_save(req: &Req) -> (String, String) {
    let id: u32 = jstr(&req.body, "id").parse().unwrap_or(0);
    let name = jstr(&req.body, "name").trim().to_string();
    let status = jstr(&req.body, "status").trim().to_string();
    let host = jstr(&req.body, "host").trim().to_string();
    let note = jstr(&req.body, "note").trim().to_string();
    let game_port: u16 = jstr(&req.body, "port").parse().unwrap_or(0);
    let http_port: u16 = jstr(&req.body, "http_port").parse().unwrap_or(0);
    let update_port: u16 = jstr(&req.body, "update_port").parse().unwrap_or(0);
    if name.is_empty() || host.is_empty() {
        return json_err("名称和 host 不能为空");
    }
    if !["open", "maintenance", "closed"].contains(&status.as_str()) {
        return json_err("状态必须是 open / maintenance / closed");
    }
    if game_port < 1024 || http_port < 1024 || update_port < 1024 {
        return json_err("端口必须 >= 1024");
    }
    if game_port == http_port || game_port == update_port || http_port == update_port {
        return json_err("三个端口不能相同");
    }
    if http_port == base().admin_port || game_port == base().admin_port || update_port == base().admin_port {
        return json_err("端口与管理后台端口冲突");
    }
    let mut rows = load_servers();
    for r in rows.iter().filter(|r| r.id != id) {
        if [r.game_port, r.http_port, r.update_port].contains(&game_port)
            || [r.game_port, r.http_port, r.update_port].contains(&http_port)
            || [r.game_port, r.http_port, r.update_port].contains(&update_port)
        {
            return json_err(&format!("端口与区服 #{}「{}」冲突", r.id, r.name));
        }
    }
    let mut edited = ServerRow {
        id,
        name,
        status,
        host,
        game_port,
        http_port,
        update_port,
        note,
    };
    let mut created = false;
    let saved_id = if let Some(r) = rows.iter_mut().find(|r| r.id == id) {
        // Ports of a live instance cannot be changed under it; require a stop.
        if is_running(id)
            && (r.game_port != edited.game_port
                || r.http_port != edited.http_port
                || r.update_port != edited.update_port)
        {
            return json_err("请先停止该区服再修改端口");
        }
        r.clone_from(&edited);
        id
    } else {
        let next = rows.iter().map(|r| r.id).max().unwrap_or(0) + 1;
        edited.id = next;
        rows.push(edited.clone());
        created = true;
        next
    };
    save_servers(&rows);
    if created {
        // 开服即带一套可用的 AI 默认配置（20 个、1 州、混合强度、20% 会员）；
        // 运营可在「AI 管理」页改，改完重启区服生效。
        let dir = if saved_id <= 1 {
            "data".to_string()
        } else {
            format!("data/server_{saved_id}")
        };
        if !std::path::Path::new(&format!("{dir}/ai_plan.txt")).exists() {
            crate::game::ai::write_plan(
                &dir,
                "{\"enabled\":1,\"count\":20,\"regions\":\"1\",\"strength\":\"mixed\",\"member_ratio\":20,\"auto_guild\":1}",
            );
            log_line(&format!("[admin] seeded default ai_plan for #{saved_id}"));
        }
    }
    log_line(&format!(
        "[admin] saved server #{saved_id} 「{}」",
        edited.name
    ));
    json_ok(&format!("{{\"ok\":true,\"id\":{saved_id}}}"))
}

// ---------------------------------------------------------------- ai ------
// AI 管理：列表 / 配置读写 / 单条调整。区服可以在 query 或 body 里给
// server=<id>；缺省时用当前运行中的第一个区服。
fn ai_server_of(req: &Req) -> Option<u32> {
    req.query
        .get("server")
        .and_then(|v| v.parse().ok())
        .or_else(|| jstr(&req.body, "server").parse().ok())
        .filter(|id| *id > 0)
        .or_else(|| {
            running()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .keys()
                .min()
                .copied()
        })
}

fn api_ai_list(req: &Req) -> (String, String) {
    let Some(id) = ai_server_of(req) else {
        return json_ok("{\"ok\":true,\"ai\":[],\"plan\":null}");
    };
    let plan = crate::game::ai::plan_json(id).unwrap_or_else(|| "null".to_string());
    let ai = crate::game::ai::list_json(id);
    let hosts = ai_cfg(id)
        .map(|c| crate::game::ai::host_list(&c))
        .unwrap_or_default()
        .iter()
        .map(|a| format!("\"{}\"", jescape(a)))
        .collect::<Vec<_>>()
        .join(",");
    json_ok(&format!(
        "{{\"ok\":true,\"server\":{id},\"plan\":{plan},\"hosts\":[{hosts}],\"ai\":{ai}}}"
    ))
}

/// 后台操作用的最小配置：`set_host`/`host_list`/`is_hosting` 只读
/// `instance_id` 与 `data_dir` 两项，别的一律走默认值，免得为了一个
/// 开关去复制整套区服配置（端口/协议插件那些在这里没有意义）。
fn ai_cfg(id: u32) -> Option<Config> {
    let row = find_server(id)?;
    Some(Config {
        instance_id: id,
        data_dir: row.data_dir(),
        ..Config::default()
    })
}

fn api_ai_hosts(req: &Req) -> (String, String) {
    let Some(id) = ai_server_of(req) else {
        return json_err("没有可用的区服");
    };
    let Some(cfg) = ai_cfg(id) else {
        return json_err("区服不存在");
    };
    let hosts = crate::game::ai::host_list(&cfg)
        .iter()
        .map(|a| format!("\"{}\"", jescape(a)))
        .collect::<Vec<_>>()
        .join(",");
    json_ok(&format!(
        "{{\"ok\":true,\"server\":{id},\"hosts\":[{hosts}],\"running\":{}}}",
        is_running(id)
    ))
}

fn api_ai_host(req: &Req) -> (String, String) {
    let Some(id) = ai_server_of(req) else {
        return json_err("没有可用的区服");
    };
    let Some(cfg) = ai_cfg(id) else {
        return json_err("区服不存在");
    };
    let account = jstr(&req.body, "account");
    if account.trim().is_empty() {
        return json_err("缺少 account");
    }
    // `on` 缺省 = 反转当前状态（后台一个开关按钮只发 account 就够）。
    let on = match jstr(&req.body, "on").as_str() {
        "" => !crate::game::ai::is_hosting(&cfg, account.trim()),
        v => matches!(v, "1" | "true" | "on"),
    };
    if !is_running(id) {
        // 托管是「AI 线程接管这个角色」，没有线程就无从接管；不写入半截状态。
        return json_err("区服未运行，无法切换托管");
    }
    if crate::game::ai::set_host(&cfg, account.trim(), on) {
        log_line(&format!(
            "[admin] ai host {} for {account} on server #{id}",
            if on { "ON" } else { "OFF" }
        ));
        json_ok(&format!("{{\"ok\":true,\"hosting\":{on}}}"))
    } else {
        json_err("AI 线程未就绪")
    }
}

fn api_ai_nudge(req: &Req) -> (String, String) {
    let Some(id) = ai_server_of(req) else {
        return json_err("没有可用的区服");
    };
    let account = jstr(&req.body, "account");
    if account.trim().is_empty() {
        return json_err("缺少 account");
    }
    // 注意：这不是「踢人」。`nudge_now` 只把该 AI 的 next_tick 归零，
    // 让它下一轮立刻行动；存档、托管状态、在途行军一律不动。
    if crate::game::ai::nudge_now(id, account.trim()) {
        log_line(&format!("[admin] ai nudged {} on server #{id}", account.trim()));
        json_ok("{\"ok\":true}")
    } else {
        json_err("AI 不存在或区服未运行")
    }
}

fn api_ai_plan(req: &Req) -> (String, String) {
    if let Some(id) = ai_server_of(req) {
        if let Some(p) = crate::game::ai::plan_json(id) {
            return json_ok(&format!("{{\"ok\":true,\"server\":{id},\"plan\":{p}}}"));
        }
    }
    // 区服未运行：直接读它的数据目录（后台仍可查看/修改，下次启动生效）。
    if let Some(row) = ai_server_of(req).and_then(find_server) {
        let p = crate::game::ai::read_plan_json(&row.data_dir());
        return json_ok(&format!(
            "{{\"ok\":true,\"server\":{},\"plan\":{p}}}",
            row.id
        ));
    }
    json_err("没有可用的区服")
}

fn api_ai_plan_save(req: &Req) -> (String, String) {
    if let Some(id) = ai_server_of(req) {
        if crate::game::ai::save_plan(id, &req.body) {
            log_line(&format!("[admin] ai plan saved for #{id}"));
            return json_ok("{\"ok\":true}");
        }
    }
    if let Some(row) = ai_server_of(req).and_then(find_server) {
        crate::game::ai::write_plan(&row.data_dir(), &req.body);
        log_line(&format!(
            "[admin] ai plan written to {} (server #{})",
            row.data_dir(),
            row.id
        ));
        return json_ok("{\"ok\":true}");
    }
    json_err("没有可用的区服")
}

fn api_ai_update(req: &Req) -> (String, String) {
    let Some(id) = ai_server_of(req) else {
        return json_err("没有运行中的区服");
    };
    if crate::game::ai::update_state_fields(id, &req.body) {
        json_ok("{\"ok\":true}")
    } else {
        json_err("AI 不存在或区服未运行")
    }
}

fn api_servers_delete(req: &Req) -> (String, String) {    let id: u32 = req.query.get("id").and_then(|v| v.parse().ok()).unwrap_or(0);
    if is_running(id) {
        return json_err("请先停止该区服再删除");
    }
    let mut rows = load_servers();
    let before = rows.len();
    rows.retain(|r| r.id != id);
    if rows.len() == before {
        return json_err("区服不存在");
    }
    save_servers(&rows);
    log_line(&format!("[admin] deleted server #{id} (数据目录保留)"));
    json_ok("{\"ok\":true}")
}

fn api_servers_toggle(req: &Req, start: bool) -> (String, String) {
    let id: u32 = jstr(&req.body, "id").parse().unwrap_or(0);
    let Some(row) = find_server(id) else {
        return json_err("区服不存在");
    };
    // 清理已死实例，避免「停止」时报「没有在运行」
    reap_dead();
    let r = if start {
        start_instance(&row)
    } else {
        stop_instance(id)
    };
    match r {
        Ok(()) => json_ok("{\"ok\":true}"),
        Err(e) => json_err(&e),
    }
}

/// 区服诊断：端口探测、线程存活、对外地址可达性提示、最近日志。
/// 「UI 显示运行中但客户端连不上」时用这个页面定位。
fn api_server_diagnose(req: &Req) -> (String, String) {
    let id: u32 = req.query.get("id").and_then(|v| v.parse().ok()).unwrap_or(0);
    let Some(row) = find_server(id) else {
        return json_err("区服不存在");
    };
    reap_dead();
    let h = health_of(id);
    let (active, total, last_conn, http_reqs, peers) = stats_of(id);

    // 端口探测（实例不在运行表时全部为 false，不做无意义的连接尝试）
    let probes: Vec<String> = [("game", row.game_port), ("login", row.http_port), ("update", row.update_port)]
        .iter()
        .map(|(name, port)| format!("\"{}\":{}", name, matches!(h, Health::Running) && probe_port(*port)))
        .collect();

    // 线程存活（顺序 = game / login / update）
    let thread_json = {
        let m = running().lock().unwrap_or_else(|e| e.into_inner());
        match m.get(&id) {
            Some(r) => {
                let names = ["game", "login", "update", "ai"];
                let parts: Vec<String> = r
                    .threads
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        format!(
                            "\"{}\":\"{}\"",
                            names.get(i).copied().unwrap_or("?"),
                            if t.is_finished() { "dead" } else { "alive" }
                        )
                    })
                    .collect();
                format!("{{{}}}", parts.join(","))
            }
            None => "{}".to_string(),
        }
    };

    let (started_at, uptime) = {
        let m = running().lock().unwrap_or_else(|e| e.into_inner());
        match m.get(&id) {
            Some(r) => (r.started_at, uptime_text(now().saturating_sub(r.started_at))),
            None => (0, "—".to_string()),
        }
    };

    let peers_json: Vec<String> = peers.iter().map(|p| format!("\"{}\"", jescape(p))).collect();
    let logs = recent_log(id, 15);
    let logs_json: Vec<String> = logs.iter().map(|l| format!("\"{}\"", jescape(l))).collect();

    json_ok(&format!(
        "{{\"ok\":true,\"id\":{id},\"name\":\"{}\",\"status\":\"{}\",\
\"health\":\"{}\",\"health_msg\":\"{}\",\
\"probes\":{{{}}},\"threads\":{thread_json},\
\"advertise\":\"{}:{}\",\"bind\":\"{}\",\"advertise_hint\":\"{}\",\
\"started_at\":{},\"uptime\":\"{}\",\
\"game_conns\":{},\"game_conns_total\":{},\"last_game_conn\":{},\"last_game_conn_ago\":\"{}\",\
\"http_reqs\":{},\"peers\":[{}],\"recent_log\":[{}]}}",
        jescape(&row.name),
        jescape(&row.status),
        health_str(&h),
        jescape(health_msg(&h)),
        probes.join(","),
        jescape(&row.host),
        row.game_port,
        jescape(base().bind.as_str()),
        jescape(&advertise_hint(&row.host)),
        started_at,
        jescape(&uptime),
        active,
        total,
        last_conn,
        jescape(&ago_text(last_conn)),
        http_reqs,
        peers_json.join(","),
        logs_json.join(",")
    ))
}

// ---------------------------------------------------------------- players --
fn chars_path(server: u32) -> Result<String, String> {
    find_server(server)
        .map(|r| format!("{}/characters.txt", r.data_dir()))
        .ok_or_else(|| "区服不存在".to_string())
}

fn api_players(req: &Req) -> (String, String) {
    let server: u32 = req.query.get("server").and_then(|v| v.parse().ok()).unwrap_or(1);
    let q = req.query.get("q").cloned().unwrap_or_default().to_lowercase();
    let path = match chars_path(server) {
        Ok(p) => p,
        Err(e) => return json_err(&e),
    };
    let text = store::read_chars(&path);
    let mut items = Vec::new();
    for l in text.lines() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 7 {
            continue;
        }
        if !q.is_empty()
            && !f[0].to_lowercase().contains(&q)
            && !f[2].to_lowercase().contains(&q)
            && !f[1].contains(&q)
        {
            continue;
        }
        let banned = f.get(11).map(|s| s.trim() == "1").unwrap_or(false);
        items.push(format!(
            "{{\"account\":\"{}\",\"user_id\":{},\"name\":\"{}\",\"region\":{},\"x\":{},\"y\":{},\
\"guide\":{},\"level\":{},\"lands\":{},\"deploys\":{},\"heroes\":{},\"banned\":{}}}",
            jescape(f[0]),
            f[1].parse::<u32>().unwrap_or(0),
            jescape(f[2]),
            f[3].parse::<i32>().unwrap_or(0),
            f[4].parse::<i32>().unwrap_or(0),
            f[5].parse::<i32>().unwrap_or(0),
            f[6].parse::<i32>().unwrap_or(0),
            f.get(7).and_then(|v| v.parse::<i32>().ok()).unwrap_or(1),
            f.get(8)
                .map(|s| s.split(';').filter(|p| !p.trim().is_empty()).count())
                .unwrap_or(0),
            f.get(9)
                .map(|s| s.split(';').filter(|p| !p.trim().is_empty()).count())
                .unwrap_or(0),
            f.get(10)
                .map(|s| s.split(';').filter(|p| !p.trim().is_empty()).count())
                .unwrap_or(0),
            banned
        ));
    }
    let h = health_of(server);
    json_ok(&format!(
        "{{\"ok\":true,\"server\":{server},\"running\":{},\"health\":\"{}\",\"players\":[{}]}}",
        matches!(h, Health::Running),
        health_str(&h),
        items.join(",")
    ))
}

fn api_players_save(req: &Req) -> (String, String) {
    let server: u32 = jstr(&req.body, "server").parse().unwrap_or(1);
    let account = jstr(&req.body, "account");
    if account.is_empty() {
        return json_err("缺少 account");
    }
    let path = match chars_path(server) {
        Ok(p) => p,
        Err(e) => return json_err(&e),
    };
    if !std::path::Path::new(&path).exists() {
        return json_err("该区服还没有角色文件");
    }
    // Only the fields the UI sends are overridden; everything else (lands,
    // deploys, heroes) is preserved verbatim.
    let pick = |key: &str| -> Option<String> {
        let v = jstr(&req.body, key);
        if v.trim().is_empty() {
            None
        } else {
            Some(v)
        }
    };
    let name = pick("name");
    let region = pick("region");
    let x = pick("x");
    let y = pick("y");
    let guide = pick("guide");
    let level = pick("level");
    let banned = pick("banned");
    let acct = account.clone();

    let mut touched = false;
    let res = store::update_chars(&path, |cur| {
        let mut lines: Vec<String> = Vec::new();
        for l in cur.lines() {
            let l = l.trim_end();
            if l.trim().is_empty() || l.starts_with('#') {
                lines.push(l.to_string());
                continue;
            }
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 7 || f[0] != acct {
                lines.push(l.to_string());
                continue;
            }
            touched = true;
            let get = |i: usize| f.get(i).copied().unwrap_or("").to_string();
            let new_name = match &name {
                Some(n) => n.replace(['\t', '\n', '\r'], " "),
                None => get(2),
            };
            let row = format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                get(0),
                if get(1).is_empty() { "10001".to_string() } else { get(1) },
                new_name,
                region.clone().unwrap_or_else(|| get(3)),
                x.clone().unwrap_or_else(|| get(4)),
                y.clone().unwrap_or_else(|| get(5)),
                guide.clone().unwrap_or_else(|| get(6)),
                level.clone().unwrap_or_else(|| {
                    if get(7).is_empty() { "1".to_string() } else { get(7) }
                }),
                get(8),
                get(9),
                get(10),
                banned.clone().unwrap_or_else(|| {
                    if get(11).is_empty() { "0".to_string() } else { get(11) }
                }),
            );
            lines.push(row);
        }
        lines.join("\n") + "\n"
    });
    if res.is_err() {
        return json_err("写入失败");
    }
    if !touched {
        return json_err("玩家不存在");
    }
    log_line(&format!(
        "[admin] updated player {account} on server {server}"
    ));
    json_ok("{\"ok\":true}")
}

fn api_players_delete(req: &Req) -> (String, String) {
    let server: u32 = req.query.get("server").and_then(|v| v.parse().ok()).unwrap_or(1);
    let Some(account) = req.query.get("account").cloned() else {
        return json_err("缺少 account");
    };
    let path = match chars_path(server) {
        Ok(p) => p,
        Err(e) => return json_err(&e),
    };
    let mut removed = false;
    let res = store::update_chars(&path, |cur| {
        let mut lines: Vec<String> = Vec::new();
        for l in cur.lines() {
            let l = l.trim_end();
            if !l.trim().is_empty()
                && !l.starts_with('#')
                && l.split('\t').next() == Some(account.as_str())
            {
                removed = true;
                continue;
            }
            lines.push(l.to_string());
        }
        lines.join("\n") + "\n"
    });
    if res.is_err() {
        return json_err("写入失败");
    }
    if !removed {
        return json_err("玩家不存在");
    }
    log_line(&format!(
        "[admin] deleted player {account} on server {server}"
    ));
    json_ok("{\"ok\":true}")
}

// ----------------------------------------------------------------- admins --
fn api_admins_list() -> (String, String) {
    let names: Vec<String> = read_admin_rows()
        .iter()
        .map(|r| format!("\"{}\"", jescape(&r[0])))
        .collect();
    json_ok(&format!("{{\"ok\":true,\"admins\":[{}]}}", names.join(",")))
}

fn api_admins_save(req: &Req) -> (String, String) {
    let user = jstr(&req.body, "username").trim().to_string();
    let pass = jstr(&req.body, "password");
    if user.is_empty() || pass.len() < 4 {
        return json_err("用户名不能为空，密码至少 4 位");
    }
    let mut rows = read_admin_rows();
    if rows.iter().any(|r| r[0] == user) {
        return json_err("该管理员已存在");
    }
    let salt = new_salt();
    rows.push(vec![
        user.clone(),
        salt.clone(),
        hash_password(&salt, &pass),
    ]);
    write_admin_rows(&rows);
    log_line(&format!("[admin] added admin {user}"));
    json_ok("{\"ok\":true}")
}
