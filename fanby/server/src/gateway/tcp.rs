//! 游戏 TCP 网关：绑定端口 + accept 循环 + 每连接一线程。

use crate::load::config::Config;
use crate::log::log_line;
use crate::logic::{self, Shared};
use std::io::ErrorKind;
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// 绑定一个区服的游戏端口并置为非阻塞（accept 循环靠 40ms 轮询响应 stop）。
pub fn bind(cfg: &Config) -> std::io::Result<TcpListener> {
    let addr = format!("{}:{}", cfg.bind, cfg.game_port);
    let l = TcpListener::bind(&addr)?;
    l.set_nonblocking(true)?;
    log_line(&format!(
        "[srv#{}] game TCP listening on {addr}, advertising {}:{}",
        cfg.instance_id, cfg.advertise_host, cfg.advertise_port
    ));
    Ok(l)
}

/// Accept loop for one bound game listener. Returns when `stop` is set, which
/// is how the admin UI shuts a single 区服 down without touching the others.
pub fn serve(l: TcpListener, cfg: Arc<Config>, shared: Arc<Shared>, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::Relaxed) {
        match l.accept() {
            Ok((s, _)) => {
                let cfg = cfg.clone();
                let shared = shared.clone();
                let stop = stop.clone();
                std::thread::spawn(move || {
                    let peer = s
                        .peer_addr()
                        .unwrap_or_else(|_| "0.0.0.0:0".parse().unwrap());
                    // Ok(true) = 该连接真正收发过数据；Ok(false) = 连接建立后立刻断开
                    // （多数是后台的健康探测），不写日志、不累计连接数、不记 peer。
                    match logic::handle_conn(s, peer, cfg, shared, stop) {
                        Ok(true) => log_line(&format!("[{peer}] client closed connection")),
                        Ok(false) => {}
                        Err(e) => log_line(&format!("[{peer}] connection error: {e}")),
                    }
                });
            }
            Err(ref e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            Err(e) => {
                log_line(&format!("[srv#{}] game accept failed: {e}", cfg.instance_id));
                break;
            }
        }
    }
    log_line(&format!(
        "[srv#{}] game TCP {}:{} stopped",
        cfg.instance_id, cfg.bind, cfg.game_port
    ));
}
