// 主动推送（世界视图、公会推送、视口落盘）

use std::sync::{Mutex, OnceLock};

use crate::log::log_line;
use crate::exec::pb;

use super::*;

// data/pushes.txt: "<trigger>=<push_cmd>:<json>", one per line. After the
// trigger cmd is answered, the extra packet is pushed on the same connection.
// 只重推 2008 世界视图（复用 90003 心跳的夹具）。放弃开始/取消/到期这些
// 「地块状态变了但不是心跳」的时机，需要立刻让大地图刷新一遍。
pub(crate) fn push_world_view(
    s: &mut TcpStream,
    peer: &SocketAddr,
    user: &UserCtx,
    cfg: &Config,
    shared: &Shared,
) -> std::io::Result<()> {
    for (push_cmd, _push_json) in pushes_for(90003, cfg) {
        if push_cmd != 2008 {
            continue;
        }
        // 与登录/广播同口径：2008 一律带 fog 串，否则玩家看到的是「无视野」。
        let rect = shared.view_of(&user.account).unwrap_or_else(|| default_view_rect(user));
        let armies: Vec<FieldArmy> = shared.field_armies().into_iter().map(|(_, f)| f).collect();
        let json = world_view_rect_json(user, cfg, rect, &armies);
        let gp = JsonCmd { cmd_id: 2008, json: json.clone().into_bytes(), pb: Vec::new() };
        log_line(&format!("[{peer}] -> push GCJsonCmd cmd=2008 json={json}"));
        send(s, peer, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)))?;
    }
    Ok(())
}

/// 给同公会在线成员排一条 GCJsonCmd（含发起人自己，客户端靠这条通知画旗）。
/// 服务端没有广播总线：逐账号塞进待推队列，由各自的连接线程取走。
pub(crate) fn push_to_guild(cfg: &Config, shared: &Shared, gid: i32, cmd: u32, json: &str) {
    if gid <= 0 {
        return;
    }
    for acc in crate::game::guild::member_accounts(&cfg.data_dir, gid) {
        let gp = JsonCmd { cmd_id: cmd, json: json.as_bytes().to_vec(), pb: Vec::new() };
        shared.queue_for(&acc, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)));
    }
}

/// 编组编号兜底重算的节流闸门（登录路径每分钟最多一次）。
pub(crate) static LAST_NUM_REFRESH: OnceLock<Mutex<u64>> = OnceLock::new();

pub(crate) fn maybe_refresh_numbers(dir: &str, gid: i32, now: u64) {
    if gid <= 0 {
        return;
    }
    let gate = LAST_NUM_REFRESH.get_or_init(|| Mutex::new(0));
    {
        let mut last = gate.lock().unwrap_or_else(|e| e.into_inner());
        if now < *last + 60 {
            return;
        }
        *last = now;
    }
    crate::game::guild::refresh_numbers(dir, gid);
    // 编号变了要塞名牌也得跟着变：服务器重启后老要塞名不会自己更新，登录时兜底一次。
    crate::flow::fort::resync_names(dir, gid);
}

/// 编组编号变化后把新的个人介绍推给在线成员（90005 / AttrUpdateList）。
/// 客户端 AttrChangeUtil.updateData 按 attrName 合并字段，所以只带
/// userId + introduction 也能生效，不用整行重灌。
pub(crate) fn push_introductions(cfg: &Config, shared: &Shared, gid: i32) {
    if gid <= 0 {
        return;
    }
    let rows = crate::game::guild_number::load(&cfg.data_dir);
    for uid in crate::game::guild::member_uids(&cfg.data_dir, gid) {
        let intro = rows
            .get(&uid)
            .map(|r| crate::game::guild_number::intro_text(r))
            .unwrap_or_default();
        let Some(acc) = crate::game::guild::account_of_uid(&cfg.data_dir, uid) else {
            continue;
        };
        let pb = pb::snappy_compress(&pb::attr_intro_update(uid, &intro));
        let gp = JsonCmd { cmd_id: 90005, json: b"{}".to_vec(), pb };
        shared.queue_for(&acc, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)));
    }
}

/// 公会经验/等级变化后主动重推公会主页（cmd 100 的 pb），经验条才会动。
pub(crate) fn push_guild_overview(cfg: &Config, shared: &Shared, gid: i32) {
    if gid <= 0 {
        return;
    }
    let body = crate::game::guild::overview_pb(&cfg.data_dir, gid);
    for acc in crate::game::guild::member_accounts(&cfg.data_dir, gid) {
        let gp = JsonCmd { cmd_id: 100, json: b"{}".to_vec(), pb: body.clone() };
        shared.queue_for(&acc, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)));
    }
}

/// 任务发布后的可见广播：公会公告 + 联盟公告频道(2100) + 每个成员的系统邮件。
/// 原版客户端不改也能在公会信息页/聊天页/邮件页看到完整任务口径。
pub(crate) fn publish_operation(
    cfg: &Config,
    shared: &Shared,
    user: &UserCtx,
    dir: &str,
    o: &crate::flow::guild_operation::Op,
    now: u64,
) {
    if o.guild_id <= 0 {
        return;
    }
    let brief = o.brief(dir);
    crate::game::guild::set_notice(dir, o.guild_id, &brief);
    let chat_id = crate::game::chat::append(dir, o.guild_id, 0, "作战系统", &brief, now as u32, 1);
    let vo = format!(
        "[{chat_id},0,0,\"作战系统\",\"{msg}\",{now},{region},\"\",0,\"{{}}\",0,1,1,0,\"\"]",
        msg = escape_json(&brief),
        region = user.region,
    );
    let push_json = format!("[8,{vo}]");
    push_to_guild(cfg, shared, o.guild_id, 2100, &push_json);
    let members = crate::game::guild::member_accounts(dir, o.guild_id);
    let _ = crate::game::mail::send_many(
        dir,
        &members,
        &format!(
            "[作战#{} {}] {}",
            o.id,
            crate::flow::guild_operation::state_zh(o.state),
            o.target_name()
        ),
        &brief,
    );
    log_line(&format!(
        "[{}] operation id={} broadcast to guild #{} ({} members)",
        user.name,
        o.id,
        o.guild_id,
        members.len()
    ));
}

/// 给某个角色单独推 Tb_user_union_attr（90005 单行）。
/// 客户端 `GuildUtil.getGuildMarkTimeLeft/getGuildMarkNewState` 只取表里第一行，
/// 所以一张表只能装本人的行；按账号排队，别混进别人的数据。
pub(crate) fn push_union_attr(cfg: &Config, shared: &Shared, dir: &str, uid: u32, gid: i32) {
    let Some(acc) = crate::game::guild::account_of_uid(&cfg.data_dir, uid) else {
        return;
    };
    let official = crate::game::guild::member_of(dir, gid, uid)
        .map(|m| m.position)
        .unwrap_or(0);
    let gp = JsonCmd {
        cmd_id: 90005,
        json: format!(
            "[{}]",
            crate::game::guild_mark::attr_push_row(dir, uid, unix_now(), official)
        )
        .into_bytes(),
        pb: Vec::new(),
    };
    shared.queue_for(&acc, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)));
}

/// 视野矩形落盘：`data/view_rect.txt`，每行 `account\tx0\tx1\ty0\ty1`。
/// 只在 cmd 5 时写，量级是「玩家拖一次图一行」，不需要节流。
pub(crate) fn view_rect_file(data_dir: &str) -> String {
    format!("{}/view_rect.txt", data_dir)
}

pub(crate) fn load_view_rect(data_dir: &str, account: &str) -> Option<(i32, i32, i32, i32)> {
    let txt = std::fs::read_to_string(view_rect_file(data_dir)).ok()?;
    for line in txt.lines() {
        let mut it = line.split('\t');
        if it.next() != Some(account) {
            continue;
        }
        let v: Vec<i32> = it.filter_map(|x| x.parse().ok()).collect();
        if v.len() == 4 {
            return Some((v[0], v[1], v[2], v[3]));
        }
    }
    None
}

pub(crate) fn save_view_rect(data_dir: &str, account: &str, r: (i32, i32, i32, i32)) {
    let path = view_rect_file(data_dir);
    let mut lines: Vec<String> = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .filter(|l| l.split('\t').next() != Some(account))
        .map(|s| s.to_string())
        .collect();
    lines.push(format!("{}\t{}\t{}\t{}\t{}", account, r.0, r.1, r.2, r.3));
    let _ = std::fs::write(&path, lines.join("\n") + "\n");
}
