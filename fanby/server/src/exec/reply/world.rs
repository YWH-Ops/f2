// 世界广播与地图行拼装（城/地/雾/部队）

use std::collections::HashMap;
use crate::log::log_line;

use super::*;

/// 世界发生变化（AI 建城/占地、玩家占领）后，把该州在线玩家重推 2008 与
/// 90005：AI 没有连接线程，只能由事件发起方主动广播。
pub fn broadcast_world(cfg: &Config, shared: &Shared, region: i32) {
    // 同州 3 秒内只广播一次（期间的世界变化会在下一次广播里一起带上）。
    {
        let now = unix_now();
        let mut m = shared
            .last_broadcast
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(t) = m.get(&region) {
            if now < t + 3 {
                return;
            }
        }
        m.insert(region, now);
    }
    for (account, rect) in shared.online_in_region(region) {
        let mut u = UserCtx::new();
        u.load(&account, &cfg.data_dir, cfg);
        if !u.has_char {
            continue;
        }
        // 关键：按「这个玩家此刻正在看的地」下发，而不是固定的主城 ±8。
        // 玩家把镜头停在 AI 片区时，AI 扩张 / 攻城才会实时反映到画面上；
        // 否则广播只带自己主城周围，看别处的人永远觉得「AI 不动」。
        let json = match rect {
            Some(r) => {
                // packet[4] 只画「别人的」行军（自己的走 90005 AttrArmy），
                // 所以 AI 占地必须登记进 field_armies，镜头附近的真人才看得到。
                let armies: Vec<FieldArmy> =
                    shared.field_armies().into_iter().map(|(_, f)| f).collect();
                world_view_rect_json(&u, cfg, r, &armies)
            }
            None => {
                // 没有记录到视野矩形（玩家还没拖过镜头）时用主城 ±8，但同样
                // 要带 fog 串：模板的 fog 是空的，心跳/广播会把「无视野」推给玩家。
                let armies: Vec<FieldArmy> =
                    shared.field_armies().into_iter().map(|(_, f)| f).collect();
                world_view_rect_json(&u, cfg, default_view_rect(&u), &armies)
            }
        };
        if !json.is_empty() {
            // 广播 3s 一次，只在 packet[4] 非空（确实有行军）时记一行，避免刷日志。
            if !json.contains("[],null,null,null,[]") {
                // 按字节回退 260 可能落在多字节汉字中间（如区服名「力挺扫雪」），
                // 直接切片会 panic 并让整个 AI 线程停摆。先回退到最近的字符边界。
                let mut start = json.len().saturating_sub(260);
                while start < json.len() && !json.is_char_boundary(start) {
                    start += 1;
                }
                let tail = &json[start..];
                log_line(&format!(
                    "[broadcast region={}] {} rect={:?} -> cmd=2008 len={} army_tail={}",
                    region, account, rect, json.len(), tail
                ));
            }
            let gp = JsonCmd { cmd_id: 2008, json: json.into_bytes(), pb: Vec::new() };
            shared.queue_for(&account, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)));
        }
        // 90005 城市行只推「新增/变化」的地块：rect 内 82 块地全量 ≈ 55KB，
        // AI 每打一次地就推一遍会把客户端主线程占满（表现为界面卡）。
        // rect 变化 / 超过 120s 未全量时推全量，并删掉移出 rect 的旧行，
        // 保证客户端场景切换清空表格后仍能恢复。
        let mut body = String::new();
        if let Some(r) = rect {
            let entries = world_city_rows_rect_entries(&u, cfg, r);
            let mut m = shared
                .last_city_push
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let e = m
                .entry(account.clone())
                .or_insert_with(|| (r, 0, HashMap::new()));
            let full = e.0 != r || unix_now().saturating_sub(e.1) > 120;
            let mut newmap: HashMap<i32, u64> = HashMap::new();
            for (wid, row) in entries {
                let h = row_hash(&row);
                newmap.insert(wid, h);
                if full || e.2.get(&wid) != Some(&h) {
                    body.push(',');
                    body.push_str(&row);
                }
            }
            // 移出 rect（或被放弃）的地块：推 REMOVE 让客户端删行。
            for (wid, _) in e.2.iter() {
                if !newmap.contains_key(wid) {
                    body.push_str(&format!(
                        ",[3,\"Tb_world_city\",{wid}],[3,\"Tb_sys_world_res\",{wid}]"
                    ));
                }
            }
            *e = (r, unix_now(), newmap);
            drop(m);
        } else {
            body.push_str(&world_city_rows(&u, cfg));
        }
        // 城池行量小，每次带上。
        if let Some(r) = rect {
            body.push_str(&crate::game::world::owned_rows_json_rect(&cfg.data_dir, u.region, r, u.guild_id.max(0)));
            // 要塞设施行也随广播补一次：刚建好/刚完工时客户端 2008 已拿到
            // city_type=4，但 Tb_build 里还没有堡垒 11，进要塞会退回主城设施。
            body.push_str(&fort_city_rows_json(
                &cfg.data_dir,
                u.user_id,
                u.guild_id.max(0),
            ));
        }
        if !body.is_empty() {
            let packet = format!("[{}]", body.trim_start_matches(','));
            let gp = JsonCmd { cmd_id: 90005, json: packet.into_bytes(), pb: Vec::new() };
            shared.queue_for(&account, Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gp)));
        }
    }
}

// cmd 5 (GET_WORLD_INFO_CMD) 请求 `[row_up,row_down,col_left,col_right]`：
// row 是 x 范围、col 是 y 范围。客户端拖动镜头会带新矩形，服务端必须按这个
// 矩形下发 2008/90005，否则不管镜头移到哪都只回自己主城周围 ±8 格，
// 玩家在别处（比如 AI 所在的坐标）永远看不到任何人和地。
pub(crate) fn view_rect_from_json(text: &str) -> Option<(i32, i32, i32, i32)> {
    let a = json_int_at(text, 0)? as i32;
    let b = json_int_at(text, 1)? as i32;
    let c = json_int_at(text, 2)? as i32;
    let d = json_int_at(text, 3)? as i32;
    let x0 = a.min(b).clamp(1, 1251);
    let x1 = a.max(b).clamp(1, 1251);
    let y0 = c.min(d).clamp(1, 1251);
    let y1 = c.max(d).clamp(1, 1251);
    // 异常参数（全图/负数）不生成超大包，交回默认主城视野。
    if x1 - x0 > 64 || y1 - y0 > 64 || x0 >= x1 || y0 >= y1 {
        return None;
    }
    Some((x0, x1, y0, y1))
}

pub(crate) fn in_rect(x: i32, y: i32, r: (i32, i32, i32, i32)) -> bool {
    x >= r.0 && x <= r.1 && y >= r.2 && y <= r.3
}

/// 未记录视野矩形时的默认下发范围：主城 ±8（与 90003 夹具的模板矩形一致）。
pub(crate) fn default_view_rect(u: &UserCtx) -> (i32, i32, i32, i32) {
    let c = |v: i32| v.clamp(1, 1251);
    (c(u.city_x - 8), c(u.city_x + 8), c(u.city_y - 8), c(u.city_y + 8))
}

/// 2008 packet[1] 的 fog 串。客户端 TerrainData.receiveData 会遍历请求矩形内的
/// 每个格子，从该字符串逐字符解析 fog 值；TerrainData.setFogData 只在值为 1 时
/// 调 TerrainFogUtil.insertFog 写 mFogData。
///
/// 注意语义：mFogData[wid] 被标记（=1）时，updateFog 会 **隐藏** fog_center
/// 节点（雾层/遮蔽层），即「无雾、可见」；未标记时才显示 fog_center（有雾、
/// 变暗）。所以这里 **可见格发 '1'、有雾格发 '0'**。早先按 '0'=可见 发，结果
/// 视野区反而盖上了雾层变暗，被玩家指出「明暗做反了」。
///
/// 主城视野半径 5 格，要塞视野半径 2 格。centers 每项是 (x, y, radius)，
/// radius 是切比雪夫半径（主城 5、要塞 2）。每格一个字符，x 外层、y 内层，
/// 顺序与 receiveData 的解析循环一致。
pub(crate) fn fog_string(r: (i32, i32, i32, i32), centers: &[(i32, i32, i32)]) -> String {
    let (x0, x1, y0, y1) = r;
    let mut s = String::with_capacity(((x1 - x0 + 1) * (y1 - y0 + 1)) as usize);
    for x in x0..=x1 {
        for y in y0..=y1 {
            let visible = centers
                .iter()
                .any(|&(cx, cy, rad)| (x - cx).abs() <= rad && (y - cy).abs() <= rad);
            s.push(if visible { '1' } else { '0' });
        }
    }
    s
}

/// 按请求矩形生成 2008 世界视图（自己的城/地 + 同州其他角色 + 已占 NPC 城）。
pub(crate) fn city_fields(r: (i32, i32, i32, i32), uid: u32, name: &str, x: i32, y: i32, protect: u32) -> Option<String> {
    if !in_rect(x, y, r) {
        return None;
    }
    Some(format!(
        "{x},{y},1,{uid},\"{}\",{},{protect},0,0,0,0",
        escape_json(name),
        x * 10000 + y
    ))
}

pub(crate) fn land_fields(r: (i32, i32, i32, i32), uid: u32, name: &str, wid: i32, protect: u32) -> Option<String> {
    let (x, y) = (wid / 10000, wid % 10000);
    if !in_rect(x, y, r) {
        return None;
    }
    Some(format!(
        "{x},{y},2,{uid},\"{}\",0,{protect},0,0,0,0",
        escape_json(name)
    ))
}

/// 2008 packet[4]（在途行军）的一行，12 字段，字段名/顺序取自客户端
/// TerrainData.receiveData 的构造：
///   [armyid, state, userid, user_name, union_name, wid_from, wid_to,
///    begin_time, end_time, army_group_id, center_wid, alert_decease_rate]
/// 客户端按 armyid 把它存进 fieldArmyData，再由 ArmySign 画行军路线 + 到达倒计时。
/// state 取 CommonData.armyState：去程 1=chuzhenging、返程 4=returning。
pub(crate) fn field_army_row(f: &FieldArmy, name: &str, union: &str) -> String {
    format!(
        "[{},{},{},\"{}\",\"{}\",{},{},{},{},{},{},{}]",
        f.army_id,
        f.state,
        f.user_id,
        escape_json(name),
        escape_json(union),
        f.wid_from,
        f.wid_to,
        f.begin,
        f.end,
        0,
        f.wid_to,
        0
    )
}

/// 筛选「路线两端至少一端在视野矩形内」的在途行军，转成 2008 packet[4] 行。
/// self_uid 用于排除自己的部队：自己的在途行军由 90005 AttrArmy（ArmyOcc）
/// 单独下发，若这里也带上，客户端会把同一支队伍画两遍（看起来像两队打一块地，
/// 其中一条还是不动的）。
pub(crate) fn field_army_rows(
    cfg: &Config,
    self_uid: i32,
    r: (i32, i32, i32, i32),
    armies: &[FieldArmy],
    now: u64,
) -> Vec<String> {
    if armies.is_empty() {
        return Vec::new();
    }
    let mut names: HashMap<i32, (String, String)> = HashMap::new();
    for line in store::read_chars(&format!("{}/{}", cfg.data_dir, CHARS_FILE)).lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 3 || f[0].starts_with('#') {
            continue;
        }
        let uid = f[1].parse::<i32>().unwrap_or(0);
        let gid = crate::game::guild::guild_id_of(&cfg.data_dir, f[0]);
        names.insert(
            uid,
            (
                f[2].to_string(),
                crate::game::guild::guild_name_of(&cfg.data_dir, gid).unwrap_or_default(),
            ),
        );
    }
    armies
        .iter()
        .filter(|f| {
            // 过期的不再画：关闭托管后 AI 不再续期，队伍应随到期自然消失。
            (f.end as u64) > now
                && f.user_id != self_uid
                && (in_rect(f.wid_from / 10000, f.wid_from % 10000, r)
                    || in_rect(f.wid_to / 10000, f.wid_to % 10000, r))
        })
        .map(|f| {
            let (name, union) = names
                .get(&f.user_id)
                .cloned()
                .unwrap_or_else(|| (String::new(), String::new()));
            field_army_row(f, &name, &union)
        })
        .collect()
}
