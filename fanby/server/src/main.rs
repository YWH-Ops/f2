mod auth;
mod data;
mod exec;
mod flow;
mod game;
mod gateway;
mod load;
mod log;
mod logic;
mod perm;
mod session;
#[cfg(test)]
mod testutil;

use std::sync::Arc;

fn main() {
    // 诊断模式：不启服，跑一场双引擎对比并把战报落盘，供人工核对。
    if std::env::args().any(|a| a == "--compare-battle") {
        let level = std::env::args()
            .collect::<Vec<_>>()
            .windows(2)
            .find(|w| w[0] == "--level")
            .and_then(|w| w[1].parse().ok())
            .unwrap_or(30);
        let text = game::combat::compare_demo(level, 20_261_212);
        std::fs::write("battle_compare.txt", &text).ok();
        println!("{text}");
        println!("(已写入 battle_compare.txt)");
        return;
    }
    let cfg = Arc::new(load::config::Config::from_args());
    // 地块等级码覆盖表按 --data-dir 定位：隔离自测实例用自己的夹具，
    // 正式服用 data/land_overrides.txt。
    crate::game::land::set_data_dir(&cfg.data_dir);
    // 战斗引擎按启动参数定一次（默认 classic，行为与改层前一致）。
    crate::game::combat::init(&cfg.battle_engine);
    println!("stardust-mock - local server for Stardust: Burning Lands 0.2.30");
    println!(
        "  http login : {}:{}   http update: {}   game tcp: {}",
        cfg.bind, cfg.http_port, cfg.update_port, cfg.game_port
    );
    println!(
        "  advertise  : {}:{}   login pb cmd id: {}",
        cfg.advertise_host, cfg.advertise_port, cfg.login_cmd_id
    );
    println!("  data dir   : {}   fixtures: data/ (per-server override wins)", cfg.data_dir);
    if cfg.admin_port > 0 {
        println!("  admin ui   : http://{}:{}/", cfg.admin_bind, cfg.admin_port);
    }
    println!();

    gateway::admin_http::bootstrap(&cfg);
    if cfg.autostart {
        gateway::admin_http::autostart(&cfg);
    }
    gateway::admin_http::serve(cfg);
}
