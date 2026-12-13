// 推送表 / 出生点 / 建筑行 / 模板替换

use std::fs;

use super::*;

/// FNV-1a：给城市行内容做指纹，广播 diff 时判断地块行有没有变。
pub(crate) fn row_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

pub(crate) fn pushes_for(cmd_id: u32, cfg: &Config) -> Vec<(u32, String)> {    let mut out = Vec::new();
    let Ok(text) = fs::read_to_string(cfg.fix("pushes.txt")) else {
        return out;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        if k.trim().parse::<u32>().ok() != Some(cmd_id) {
            continue;
        }
        let Some((pc, json)) = v.split_once(':') else { continue };
        if let Ok(pc) = pc.trim().parse::<u32>() {
            out.push((pc, json.trim().to_string()));
        }
    }
    out
}

// data/world_spawn.txt: region_id \t x \t y (client DB_world_anchor.anchor_wid).
pub(crate) fn spawn_for_region(region: i32, cfg: &Config) -> Option<(i32, i32)> {
    let text = fs::read_to_string(cfg.fix("world_spawn.txt")).ok()?;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 3 || f[0].parse::<i32>().ok() != Some(region) {
            continue;
        }
        return Some((f[1].parse().ok()?, f[2].parse().ok()?));
    }
    None
}

// data/city_facades.txt: "<city_level>\t<facade>". The facade is the 9x9
// assembly sheet: char 0 = center building, char 1 = wall style
// ('2' player wall, '4' high wall, '3' npc wall, '~' none), chars 2+ place
// buildings clockwise from the cell NW of the center ('~' empty; the sprite
// id is the char's ASCII code, see _peek/parts/gallery.html). The row with
// the greatest level <= the user's level wins, so the same city re-renders
// bigger as {facade} on every world-view push once its level grows.
pub(crate) fn facade_for(level: i32, cfg: &Config) -> String {
    let mut best: Option<(i32, String)> = None;
    if let Ok(text) = fs::read_to_string(cfg.fix("city_facades.txt")) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((lv, fc)) = line.split_once('\t') else { continue };
            let Ok(lv) = lv.trim().parse::<i32>() else { continue };
            if lv <= level && best.as_ref().map(|(b, _)| lv > *b).unwrap_or(true) {
                best = Some((lv, fc.trim().to_string()));
            }
        }
    }
    best.map(|(_, f)| f).unwrap_or_else(|| "2".to_string())
}

// Per-character token substitution applied to every outgoing json fixture.
// 设施/城池表行，供 90005 的 DbDataChange.changeData 消费。
// {build_rows}   带前导逗号的若干行，嵌进 pushes.txt 已有的数组；
// {build_packet} 完整顶层数组，供建筑命令单独推一次。
pub(crate) fn build_rows(u: &UserCtx) -> String {
    let mut s = facility_rows(u);
    let forts = fort_wid_set(&u.data_dir);
    for (w, protect, del) in &u.lands {
        if *w == u.city_wid() || forts.contains(w) {
            continue;
        }
        push_land_row(&mut s, u, *w, *protect, *del);
    }
    s
}

/// 只含城池设施行（Tb_user_city / Tb_build / Tb_build_effect_city），
/// 不含领地的 Tb_world_city + Tb_sys_world_res。
/// 心跳 90003 用它：99 块领地行 ≈ 57KB，而领地行已由 cmd 5 视野请求 /
/// 263 登录后 / 打地广播维护，心跳再带一遍只是让客户端重复解析。
pub(crate) fn facility_rows(u: &UserCtx) -> String {
    let e = u.city_effect();
    let wid = u.city_wid();
    let lv = u.build_level(10).max(1);
    let name = escape_json(&u.name);
    // 兵站 3 级 +1 征兵队列、5 级 +2（DB_build_cost 的 effect_max "402,1/2;"）。
    let queue_max = 1 + e.army_queue_add;
    // army_queue_cur 是「空闲队列数」而不是「已用数」：
    //   UserCityUtil.getLeaveConscriptQueueInCity 直接把它当剩余槽位返回，
    //   为 0 时 ArmyConscriptManager.dealWithSliderClickChange 会把征兵滑条
    //   强制归零并弹「征兵队列已满，只能使用预备兵进行征兵」(errorTable 219)。
    let queue_free = u.conscript_queue_free();
    // 有在建任务时整城进入 cityState.building=1，并带上起止时间，
    // 客户端 UserCityUtil.effectCitySortFunc 会按 build_time/end_time 排队列。
    let job = u.build_job.as_ref();
    let (city_state, building, city_start, city_end) = job
        .map(|j| (1, j.build_id, j.start, j.end))
        .unwrap_or((0, 0, 0, 0));
    let mut s = format!(
        ",[2,\"Tb_user_city\",{{\"city_wid\":{wid},\"city_type\":1,\"state\":{city_state},\"cityState\":0,\"building\":{building},\"build_time\":{city_start},\"end_time\":{city_end},\"level\":{lv},\"name\":\"{name}\",\"wid\":{wid},\"userid\":{uid},\"redif_cur\":{redif},\"redif_time\":{now},\"redif_add\":10,\"redif_max\":{redif},\"army_queue_cur\":{queue_free},\"army_queue_max\":{queue_max},\"garrison\":\"\",\"extend_wids\":\"\",\"wood_cost\":100,\"iron_cost\":100,\"food_cost\":100}}]",
        uid = u.user_id,
        redif = e.redif_max,
        now = now_u32(),
        queue_max = queue_max,
        queue_free = queue_free
    );
    for (bid, blv) in &u.builds {
        if *blv <= 0 {
            continue;
        }
        // Tb_build.state: 0=normal 1=upgrade 2=demolition。
        // end_time 是 unix 秒；客户端用它减 getServerTime() 画倒计时/算立即完成花费。
        let (st, st_start, st_end, queue) = match job {
            Some(j) if j.build_id == *bid => (j.state, j.start, j.end, 1),
            _ => (0, 0, 0, 0),
        };
        s.push_str(&format!(
            ",[2,\"Tb_build\",{{\"build_id_u\":{wid}{bid},\"build_city_id\":{wid},\"build_id\":{bid},\"level\":{blv},\"state\":{st},\"queue\":{queue},\"end_time\":{st_end},\"build_time\":{st_start}}}]"
        ));
    }
    s.push_str(&format!(
        ",[2,\"Tb_build_effect_city\",{{\"city_wid\":{wid},\"army_max\":{am},\"army_pos_front\":{apf},\"army_queue_add\":{aq},\"garrison_hero_cost\":{ghc},\"army_cost_max\":{acm},\"reside_max\":{am},\
\"recruit_time\":{rt},\"country_recruit_time_han\":0,\"country_recruit_time_wei\":0,\
\"country_recruit_time_shu\":0,\"country_recruit_time_wu\":0,\"country_recruit_time_qun\":0}}]",
        am = e.army_max,
        apf = e.army_pos_front,
        aq = e.army_queue_add,
        ghc = e.garrison_hero_cost,
        acm = e.army_cost_max,
        rt = RECRUIT_TIME_PCT
    ));
    // 每块已占领地块一条 Tb_world_city 行（主键 wid）。客户端 DbDataChange
    // 以 wid 存表，之前只推主城 + 占领当帧那一条，重登后其它领地没有行。
    // 名称带等级与资源类型，和地块详情 / 战报守军同源。
    //
    // belong_city 必须是 0：TerrainMessageUI.getOpContent 只有在
    //   !isOwnExpandProper() && !LandUtil.isOwnland(worldCity.belong_city)
    // 时才把 OP_TYPE_GIVEUP(53) 放进操作列表（MapSelect_Down 的「放弃」按钮）。
    // isOwnExpandProper 读的正是这张表的 belong_city：只要它指向主城且
    // Tb_user_city[主城] 存在，就判定为「主城扩张地」并隐藏放弃按钮。
    // 2008 领地行的第 5 字段本来就是 0，两边保持一致。
    s
}

/// 单块领地的 90005 行（Tb_world_city + Tb_sys_world_res）。
/// 从 build_rows 提出来共用：放弃开始/取消只改一块地的 state/end_time，
/// 全量 build_packet（100 块地 ≈ 200 行）会让客户端每行都过一遍 DbDataChange，
/// 点一下「放弃」就卡一下 —— 改成只推受影响的那一块地。
pub(crate) fn push_land_row(s: &mut String, u: &UserCtx, w: i32, protect: u32, del: u32) {
    let def = crate::game::land::land_def(w);
    // 名字里带上每小时产量，玩家在领地列表/战报里就能直接核对
    // 「这块地到底加的是哪种资源」，不用猜资源面板的数字怎么来的。
    let lname = escape_json(&format!("Lv.{} {}", def.level, def.res_text));
    // 放弃倒计时（clientState.removing=2 + end_time）：
    //   TerrainCountDown 只对 state==removing && end_time!=0 的地块画倒计时；
    //   TerrainMessageUI.setGiveUpType 同样靠 state==removing 判定
    //   give_up_type=1，把底部按钮换成「取消放弃」。
    let dstate = if del > 0 { 2 } else { 0 };
    let dend = if del > 0 { del } else { 0 };
    s.push_str(&format!(
        ",[2,\"Tb_world_city\",{{\"wid\":{w},\"city_type\":2,\"state\":{dstate},\"building\":0,\"end_time\":{dend},\"build_time\":0,\"userid\":{uid},\"union_id\":0,\"name\":\"{lname}\",\"belong_city\":0,\"param\":0,\"durability_cur\":100,\"durability_max\":100,\"protect_end_time\":{protect},\"guard_end_time\":0,\"region\":{region},\"facade\":\"\",\"durability_time\":0}}]",
        w = w,
        uid = u.user_id,
        lname = lname,
        protect = protect,
        region = u.region,
    ));
    // 逐地块的守军 + 资源加成明细。Tb_sys_world_res 在 DbTableDesList
    // 里以 wid 为主键，正好用来承载「这块地对应什么守军、加多少产量」。
    let mut per = [0i32; 4];
    for (t, v) in crate::game::land::res_output(def.code) {
        if (1..=4).contains(t) {
            per[(t - 1) as usize] += v;
        }
    }
    s.push_str(&format!(
        ",[2,\"Tb_sys_world_res\",{{\"wid\":{w},\"land_level\":{lv},\"res_type\":{rt},\"res_output\":\"{rtxt}\",\"wood_add\":{wa},\"stone_add\":{sa},\"iron_add\":{ia},\"food_add\":{fa},\"garrison_hp\":{ghp},\"garrison_hero\":{ghero},\"garrison_level\":{glv}}}]",
        w = w,
        lv = def.level,
        rt = def.res_type,
        rtxt = escape_json(&def.res_text),
        wa = per[0], sa = per[1], ia = per[2], fa = per[3],
        ghp = def.garrison_hp,
        ghero = def.garrison_hero,
        glv = def.garrison_level,
    ));
}

/// 只取一块地的 90005 行（放弃开始/取消时用），地块不存在时返回 None。
pub(crate) fn land_rows_json(u: &UserCtx, wid: i32) -> Option<String> {
    if wid == u.city_wid() {
        return None;
    }
    let mut s = String::new();
    let (_, protect, del) = u.lands.iter().find(|(w, _, _)| *w == wid)?;
    push_land_row(&mut s, u, wid, *protect, *del);
    Some(format!("[{}]", s.trim_start_matches(',')))
}

pub(crate) fn build_packet(u: &UserCtx) -> String {
    format!("[{}]", build_rows(u).trim_start_matches(','))
}

pub(crate) fn substitute(s: &str, u: &UserCtx, cfg: &Config) -> String {
    s.replace("{name}", &escape_json(&u.name))
        // 主城新手保护区到期时间：新手期内 = born+48h，过期后 0。
        // Tb_world_city.protect_end_time 与 2008 主城行第 6 字段同源，
        // MapSelect_Top 的 truceItem 用它显示「保护区剩余时间」倒计时。
        .replace("{city_protect}", &u.city_protect_end(now_u32()).to_string())
        .replace("{user_id}", &u.user_id.to_string())
        .replace("{city_wid}", &u.city_wid().to_string())
        .replace("{region}", &u.region.to_string())
        .replace("{facade}", &facade_for(u.level, cfg))
        .replace("{x_min}", &(u.city_x - 8).to_string())
        .replace("{x_max}", &(u.city_x + 8).to_string())
        .replace("{y_min}", &(u.city_y - 8).to_string())
        .replace("{y_max}", &(u.city_y + 8).to_string())
        .replace("{x}", &u.city_x.to_string())
        .replace("{y}", &u.city_y.to_string())
        .replace("{lands_rows}", &lands_rows(u))
        // 同区服其他角色（人类 + AI）的主城/领地块行，2008 用它让对方在地图上可见。
        .replace("{world_rows}", &world_rows(u, cfg))
        // 2008 packet[0] 登记城池归属人，客户端才能查到 union_id 显示公会名。
        .replace("{city_users}", &crate::game::world::city_users_json(&cfg.data_dir, u.region, u.user_id))
        // 其他角色的 Tb_world_city 行（90005），让地块面板/名字/贴图与地图一致。
        .replace("{world_city_rows}", &world_city_rows(u, cfg))
        // 登录 cmd 2 的 userGameInfo[4]：公会关系数组（友好/敌对缓存）。
        .replace(
            "{guild_relations}",
            &crate::game::guild::relations_json(&cfg.data_dir, u.guild_id),
        )
        .replace("{build_packet}", &build_packet(u))
        // Tb_task 行同时搭 {build_rows}（登录后主推送）与 {facility_rows}
        //（心跳 90003）的车：登录即可见任务列表，is_completed 随心跳刷新。
        .replace(
            "{build_rows}",
            &format!("{}{}", build_rows(u), crate::game::task::task_rows(u)),
        )
        .replace(
            "{facility_rows}",
            &format!("{}{}", facility_rows(u), crate::game::task::task_rows(u)),
        )
        // 放弃领地后立刻按剩余地块重建战报列表（battleId 会重排），
        // 否则客户端战报列表还留着被放弃地块那一条。
        .replace("{report_rows}", &battle_report_rows_json(u))
}

// Territory rows for occupied lands, appended to the 2008 packet[2] array.
// 11 fields per row (stride verified in TerrainData.receiveData); cityType 2
// = landTypeDefine.owned_land, userId = conqueror so the tile renders as ours.
// Field index 6 is protectEndTime -> TerrainData.setProtectEndTimeData draws
// the 免战 shield + countdown while it is in the future.
pub(crate) fn lands_rows(u: &UserCtx) -> String {
    let forts = fort_wid_set(&u.data_dir);
    u.lands
        .iter()
        .filter(|(w, _, _)| !forts.contains(w))
        .map(|(w, protect, _)| {
            format!(
                ",{},{},2,{},\"{}\",0,{},0,0,0,0",
                w / 10000,
                w % 10000,
                u.user_id,
                escape_json(&u.name),
                protect
            )
        })
        .collect()
}

// 同区服其他角色（含 AI）的 Tb_world_city 行，随 90005 下发，供地图/地块
// 面板显示别人的城与领地。只推本州且坐标相近（±40）的对象，避免心跳包过大。
pub(crate) fn world_city_rows(u: &UserCtx, cfg: &Config) -> String {
    let text = store::read_chars(&format!("{}/{}", cfg.data_dir, CHARS_FILE));
    let (cx, cy) = (u.city_x, u.city_y);
    let near = |x: i32, y: i32| (x - cx).abs() <= 20 && (y - cy).abs() <= 20;
    let mut out = String::new();
    let forts = fort_wid_set(&cfg.data_dir);
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 9 || f[0] == u.account {
            continue;
        }
        if f[3].parse::<i32>().unwrap_or(0) != u.region {
            continue;
        }
        let uid = f[1].parse::<i32>().unwrap_or(0);
        let name = escape_json(f[2]);
        let x = f[4].parse::<i32>().unwrap_or(0);
        let y = f[5].parse::<i32>().unwrap_or(0);
        let level = f.get(7).and_then(|v| v.parse::<i32>().ok()).unwrap_or(1);
        if near(x, y) {
            let wid = x * 10000 + y;
            out.push_str(&format!(
                ",[2,\"Tb_world_city\",{{\"wid\":{wid},\"city_type\":1,\"state\":0,\"building\":0,\"end_time\":0,\"build_time\":0,\"userid\":{uid},\"union_id\":0,\"name\":\"{name}\",\"belong_city\":0,\"param\":0,\"durability_cur\":100,\"durability_max\":100,\"protect_end_time\":0,\"guard_end_time\":0,\"region\":{},\"facade\":\"{}\",\"durability_time\":0}}]",
                u.region,
                facade_for(level, cfg)
            ));
        }
        for part in f.get(8).unwrap_or(&"").split(';') {
            let mut it = part.trim().split(':');
            let Some(w) = it.next().and_then(|s| s.parse::<i32>().ok()) else {
                continue;
            };
            // 领地行的第二段是 protect_end（AI 打地会带 1 小时免战）。以前固定
            // 填 0，客户端地块面板就看不到 AI 地的免战盾牌/倒计时。
            let protect = it.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            let (lx, ly) = (w / 10000, w % 10000);
            if !near(lx, ly) || forts.contains(&w) {
                continue;
            }
            let land = crate::game::land::land_def(w);
            out.push_str(&format!(
                ",[2,\"Tb_world_city\",{{\"wid\":{w},\"city_type\":2,\"state\":0,\"building\":0,\"end_time\":0,\"build_time\":0,\"userid\":{uid},\"union_id\":0,\"name\":\"{}\",\"belong_city\":0,\"param\":0,\"durability_cur\":100,\"durability_max\":100,\"protect_end_time\":{protect},\"guard_end_time\":0,\"region\":{},\"facade\":\"\",\"durability_time\":0}}]",
                escape_json(&format!("Lv.{} {}", land.level, land.res_text)),
                u.region
            ));
        }
    }
    // 已归属公会的 NPC 城池（Tb_world_city 行，union_id=占领公会）。
    out.push_str(&crate::game::world::owned_rows_json(&cfg.data_dir, u.region, u.guild_id.max(0)));
    // 要塞设施行：登录/心跳补全，进要塞后 Tb_build 里要有 build_id=11 才能
    // 显示要塞自己的“堡垒”设施，而不是主城设施。
    out.push_str(&fort_city_rows_json(&cfg.data_dir, u.user_id, u.guild_id.max(0)));
    out
}

// 同区服其他角色（含 AI）在世界视图里的行：主城 type1 + 已占领地 type2。
// 客户端 2008 只画视图矩形内的行（模板矩形 = 自己主城 ±8），这里按同一
// 范围过滤，避免把整州都塞进包。名称/uid 与 characters.txt 一致，客户端
// 就能把别人的城与地按自己的颜色画出来。
pub(crate) fn world_rows(u: &UserCtx, cfg: &Config) -> String {
    let text = store::read_chars(&format!("{}/{}", cfg.data_dir, CHARS_FILE));
    let (cx, cy) = (u.city_x, u.city_y);
    let mut out = String::new();
    let forts = fort_wid_set(&cfg.data_dir);
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 9 || f[0] == u.account {
            continue;
        }
        if f[3].parse::<i32>().unwrap_or(0) != u.region {
            continue;
        }
        let uid = f[1].parse::<i32>().unwrap_or(0);
        let name = escape_json(f[2]);
        let x = f[4].parse::<i32>().unwrap_or(0);
        let y = f[5].parse::<i32>().unwrap_or(0);
        let wid = x * 10000 + y;
        if (x - cx).abs() <= 8 && (y - cy).abs() <= 8 {
            out.push_str(&format!(",{x},{y},1,{uid},\"{name}\",{wid},0,0,0,0,0"));
        }
        for part in f.get(8).unwrap_or(&"").split(';') {
            let mut it = part.trim().split(':');
            let Some(w) = it.next().and_then(|s| s.parse::<i32>().ok()) else {
                continue;
            };
            let protect = it.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            let (lx, ly) = (w / 10000, w % 10000);
            if (lx - cx).abs() <= 8 && (ly - cy).abs() <= 8 && !forts.contains(&w) {
                out.push_str(&format!(
                    ",{lx},{ly},2,{uid},\"{name}\",0,{protect},0,0,0,0"
                ));
            }
        }
    }
    // 已被公会占领的 NPC 城池（视野内的画成城/据点）。
    out.push_str(&crate::game::world::view_rows(&cfg.data_dir, u.region));
    out
}

// cmd 6 占领推送夹具（pushes.txt）的替换键：目标地块、免战结束时间、
// 战报 battleId / 时间 / 英雄。阶段 2 延迟推送时重新取当前时间。
pub(crate) fn conquer_extra(user: &UserCtx, wid: i32, army_id: i32) -> Vec<(&'static str, String)> {
    // 战报里的守军必须与点地块时 cmd 21/22 看到的守军同源。
    let def = crate::game::land::land_def(wid);
    let v = vec![
        ("{army_id}", army_id.to_string()),
        ("{land_level}", def.level.to_string()),
        ("{land_code}", def.code.to_string()),
        ("{land_res_type}", def.res_type.to_string()),
        // 与 build_rows() 里逐块 Tb_world_city.name 保持同一套写法，避免
        // 占领当帧推一行、随后 build_packet 又推一行，名字来回跳。
        ("{land_name}", escape_json(&format!("Lv.{} {}", def.level, def.res_text))),
        ("{garrison_hp}", def.garrison_hp.to_string()),
        ("{garrison_count}", def.garrison_count.to_string()),
        ("{defend_hero_id}", def.garrison_hero.to_string()),
        ("{defend_level}", def.garrison_level.to_string()),
        ("{defend_hp}", def.garrison_hp.to_string()),
        ("{defend_name}", escape_json(&def.garrison_name)),
        ("{wid_name}", escape_json(&def.name)),
        ("{target_wid}", wid.to_string()),
        ("{target_x}", (wid / 10000).to_string()),
        ("{target_y}", (wid % 10000).to_string()),
        // 占领不带免战（见 cmd 6）：push 里的 protect_end_time 必须是 0，
        // 否则客户端 setProtectEndTimeData 会画盾牌并拦扫荡（errorTable_218）。
        ("{protect_end}", "0".to_string()),
        // Battle report row (Tb_battle_report_attack) rides on {report_rows}
        // (the full battle-snapshot list). battleId = the battle just settled
        // (monotonically increasing, never re-indexed).
        (
            "{battle_id}",
            user.battles.last().map(|b| b.battle_id).unwrap_or(0).to_string(),
        ),
        ("{report_time}", now_u32().to_string()),
        (
            "{hero_id}",
            user.heroes.first().map(|h| h.hero_id).unwrap_or(100003).to_string(),
        ),
    ];
    v
}

// substitute() plus per-request keys (conquer target / army id).
pub(crate) fn substitute_with(s: &str, u: &UserCtx, cfg: &Config, extra: &[(&str, String)]) -> String {
    let mut out = substitute(s, u, cfg);
    for (k, v) in extra {
        out = out.replace(k, v);
    }
    out
}

// data/login_cmds.txt: whitespace/comma separated cmd ids probed after CGConnect.
pub(crate) fn login_cmd_ids(cfg: &Config) -> Vec<u32> {
    if let Ok(text) = fs::read_to_string(cfg.fix("login_cmds.txt")) {
        let ids: Vec<u32> = text
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter_map(|s| s.trim().parse().ok())
            .collect();
        if !ids.is_empty() {
            return ids;
        }
    }
    vec![cfg.login_cmd_id]
}

/// Send Msg.AttrUpdateList on cmd 90005 — the channel the client routes to
/// AttrChangeUtil.updateData. The cmd=1 login pb callback is unregistered after
/// the first login, so attr refreshes MUST ride on 90005.
/// 把 user.marches 转成 2008 packet[4] 的行。去程 from=主城/to=目标，
/// 返程 from=目标/to=主城（客户端 createLineSign 直接用 from/to，不翻转）。
/// begin/end 都用 due - MARCH_SECONDS / due，与 AttrArmy 的口径一致。
pub fn field_armies_of(user: &UserCtx) -> Vec<FieldArmy> {
    let home = user.city_wid();
    user.marches
        .iter()
        .map(|m| FieldArmy {
            army_id: m.army_id,
            state: if m.phase == 0 { 1 } else { 4 },
            user_id: user.user_id as i32,
            wid_from: if m.phase == 0 { home } else { m.wid },
            wid_to: if m.phase == 0 { m.wid } else { home },
            begin: m.due.saturating_sub(march_dur(user, m)) as u32,
            end: m.due as u32,
        })
        .collect()
}
