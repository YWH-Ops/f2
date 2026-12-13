use std::env;
use std::path::Path;

#[derive(Clone)]
pub struct Config {
    /// Registry id of this instance (1 = default server). Used in log lines.
    pub instance_id: u32,
    pub bind: String,
    pub http_port: u16,
    pub update_port: u16,
    pub game_port: u16,
    pub advertise_host: String,
    pub advertise_port: u16,
    pub login_cmd_id: u32,
    pub admin_port: u16,
    pub admin_bind: String,
    pub default_reply: String,
    pub server_name: String,
    /// Where this instance keeps characters.txt. Shared fixtures (replies.txt,
    /// pushes.txt, ...) still resolve through `data/` when no local override
    /// exists, so every 区服 can share the one tuned fixture set.
    pub data_dir: String,
    /// Start every registry row whose status is "open" on boot.
    pub autostart: bool,
    /// 战斗引擎：`classic`（默认，`game/battle.rs`）或 `xianxia`（`game/xianxia.rs`
    /// 修仙版）。故意做成启动参数而不是编译期特性：切引擎不改代码、可回滚。
    pub battle_engine: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            instance_id: 1,
            bind: "0.0.0.0".into(),
            http_port: 8090,
            update_port: 8800,
            game_port: 9100,
            advertise_host: "10.0.2.2".into(),
            advertise_port: 9100,
            login_cmd_id: 2,
            admin_port: 8091,
            admin_bind: "127.0.0.1".into(),
            default_reply: "{\"result\":0}".into(),
            server_name: "LocalServer".into(),
            data_dir: "data".into(),
            autostart: true,
            battle_engine: "classic".into(),
        }
    }
}

impl Config {
    /// Fixture resolution: `<data_dir>/<name>` when it exists, otherwise the
    /// shared `data/<name>`. Instance 1 has data_dir == "data", so nothing
    /// moves for the existing tuned setup.
    pub fn fix(&self, name: &str) -> String {
        let own = format!("{}/{}", self.data_dir, name);
        if Path::new(&own).exists() {
            own
        } else {
            format!("data/{}", name)
        }
    }

    /// Build the config for one 区服 driven by the admin registry. Child
    /// instances never run their own admin UI.
    pub fn instance(
        &self,
        id: u32,
        name: &str,
        host: &str,
        game_port: u16,
        http_port: u16,
        update_port: u16,
        data_dir: &str,
    ) -> Config {
        Config {
            instance_id: id,
            server_name: name.to_string(),
            advertise_host: host.to_string(),
            advertise_port: game_port,
            game_port,
            http_port,
            update_port,
            data_dir: data_dir.to_string(),
            admin_port: 0,
            autostart: false,
            ..self.clone()
        }
    }

    pub fn from_args() -> Config {
        let mut c = Config::default();
        let args: Vec<String> = env::args().skip(1).collect();
        let mut i = 0;
        while i < args.len() {
            let key = args[i].as_str();
            let val = || args.get(i + 1).cloned().unwrap_or_default();
            match key {
                "--bind" => { c.bind = val(); i += 2; }
                "--http-port" => { c.http_port = val().parse().unwrap_or(c.http_port); i += 2; }
                "--update-port" => { c.update_port = val().parse().unwrap_or(c.update_port); i += 2; }
                "--game-port" => {
                    c.game_port = val().parse().unwrap_or(c.game_port);
                    c.advertise_port = c.game_port;
                    i += 2;
                }
                "--advertise-host" => { c.advertise_host = val(); i += 2; }
                "--advertise-port" => { c.advertise_port = val().parse().unwrap_or(c.advertise_port); i += 2; }
                "--login-cmd" => { c.login_cmd_id = val().parse().unwrap_or(c.login_cmd_id); i += 2; }
                "--admin-port" => { c.admin_port = val().parse().unwrap_or(c.admin_port); i += 2; }
                "--admin-bind" => { c.admin_bind = val(); i += 2; }
                "--data-dir" => { c.data_dir = val(); i += 2; }
                "--default-reply" => { c.default_reply = val(); i += 2; }
                "--server-name" => { c.server_name = val(); i += 2; }
                "--no-autostart" => { c.autostart = false; i += 1; }
                "--battle-engine" => { c.battle_engine = val(); i += 2; }
                "--help" | "-h" => {
                    println!("stardust-mock [options]");
                    println!("  --bind <ip>              game/HTTP listen address, default 0.0.0.0");
                    println!("  --advertise-host <host>  host put in the server list, default 10.0.2.2");
                    println!("  --advertise-port <p>     port put in the server list");
                    println!("  --game-port <p>          seed game TCP port of 区服 #1, default 9100");
                    println!("  --http-port <p>          seed login HTTP port of 区服 #1, default 8090");
                    println!("  --update-port <p>        seed update HTTP port of 区服 #1, default 8800");
                    println!("  --login-cmd <id>         cmd id used to push the Login protobuf, default from data/login_cmds.txt");
                    println!("  --admin-port <p>         admin UI port, default 8091 (0 disables)");
                    println!("  --admin-bind <ip>        admin UI bind address, default 127.0.0.1");
                    println!("  --data-dir <path>        instance #1 data dir, default data");
                    println!("  --default-reply <json>   fallback reply for unknown commands");
                    println!("  --server-name <name>     name of 区服 #1 in the server list");
                    println!("  --no-autostart           do not auto-start registry rows marked open");
                    println!("  --battle-engine <name>   classic (default) | xianxia (修仙版战斗模拟)");
                    println!();
                    println!("Ports only seed 区服 #1 the first time data/servers.txt is created;");
                    println!("after that the registry (edited from the admin UI) is authoritative.");
                    std::process::exit(0);
                }
                _ => i += 1,
            }
        }
        c
    }
}
