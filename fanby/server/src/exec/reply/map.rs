// 2008 世界视图 / 小地图 / 要塞行 / 行指纹

use std::collections::HashSet;

use super::*;

/// 按请求矩形生成 2008 世界视图。
/// 结构必须与夹具一致：`[user][rect][territory 扁平数组][buildings 扁平数组] [army] null×3 []`。
/// territory 每行 11 个字段，building 每格 3 个字段（x,y,facade），
/// 全部平铺在各自数组里；若把每行写成独立数组，客户端会解析失败、地图空白。
/// packet[4] 是在途行军（见 field_army_row）：自己的部队走 90005 AttrArmy，
/// 别人的（含 AI）只有这里能画出来，漏掉这一项会让地图上永远看不到任何人打地。
pub(crate) fn world_view_rect_json(
    u: &UserCtx,
    cfg: &Config,
    r: (i32, i32, i32, i32),
    armies: &[FieldArmy],
) -> String {
    let (x0, x1, y0, y1) = r;
    let mut rows: Vec<String> = Vec::new();
    let forts = fort_wid_set(&cfg.data_dir);
    // 视野中心：自己的主城 + 同州其他角色的主城（半径 5 格），以及本公会
    // 占领的 NPC 据点/要塞（半径 2 格）。packet[1] 的 fog 串围绕这些点展开
    // 无雾区，迷雾边缘线即「视野线条」。
    let mut centers: Vec<(i32, i32, i32)> = vec![(u.city_x, u.city_y, 5)];
    if let Some(s) = city_fields(r, u.user_id, &u.name, u.city_x, u.city_y, u.city_protect_end(now_u32())) {
        rows.push(s);
    }
    for (wid, protect, _) in &u.lands {
        // 防御：主城格不能被领地行(city_type=2)覆盖，否则客户端把主城
        // 识别成普通领地，点中心只有「筑城」没有「进入内城」。
        // 要塞格同理：不能发 city_type=2，否则点进去变成「主城队伍+扩建」。
        if *wid == u.city_wid() || forts.contains(wid) {
            continue;
        }
        if let Some(s) = land_fields(r, u.user_id, &u.name, *wid, *protect) {
            rows.push(s);
        }
    }
    // 本公会已占领的 NPC 据点（要塞）：提供 2 格视野。owner 记录在
    // npc_city_state.txt，按 guild 归属判断「自己人」。
    let gid = u.guild_id.max(0);
    if gid > 0 {
        for (c, _) in crate::game::world::owned_by_guild(&cfg.data_dir, gid) {
            if c.region != u.region {
                continue;
            }
            let (fx, fy) = (c.wid / 10000, c.wid % 10000);
            centers.push((fx, fy, 2));
        }
    }
    let mut bld = format!("{},{},\"{}\"", u.city_x, u.city_y, facade_for(u.level, cfg));
    // packet[0] 是「用户信息表」：每 4 个字段 [userid, union_id, affiliated, is_ranger]。
    // 只发自己时，客户端解析他人地块拿不到对方公会/关系，就不会画归属色；
    // 所以同州在场的每个角色都要登记。
    let mut users: Vec<String> = vec![format!("{},{},0,0", u.user_id, u.guild_id.max(0))];
    for line in store::read_chars(&format!("{}/{}", cfg.data_dir, CHARS_FILE)).lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 9 || f[0].starts_with('#') || f[0] == u.account {
            continue;
        }
        if f[3].parse::<i32>().unwrap_or(0) != u.region {
            continue;
        }
        let uid = f[1].parse::<u32>().unwrap_or(0);
        let name = f[2];
        let (x, y) = (
            f[4].parse::<i32>().unwrap_or(0),
            f[5].parse::<i32>().unwrap_or(0),
        );
        let level = f.get(7).and_then(|v| v.parse::<i32>().ok()).unwrap_or(1);
        let guild = crate::game::guild::guild_id_of(&cfg.data_dir, f[0]).max(0);
        users.push(format!("{},{},0,0", uid, guild));
        // 新手免战：born + 48h，客户端据此在主城上显示护盾/倒计时。
        let born = born_of(&cfg.data_dir, f[0]);
        let protect = if born > 0 {
            (born + 48 * 3600).saturating_sub(now_u32())
        } else {
            0
        };
        centers.push((x, y, 5));
        if let Some(s) = city_fields(r, uid, name, x, y, protect) {
            rows.push(s);
            // 外来主城的贴图登记进 packet[3]，否则有领土行但不画城。
            bld.push_str(&format!(",{x},{y},\"{}\"", facade_for(level, cfg)));
        }
        for part in f.get(8).unwrap_or(&"").split(';') {
            let mut it = part.trim().split(':');
            let Some(w) = it.next().and_then(|s| s.parse::<i32>().ok()) else {
                continue;
            };
            if forts.contains(&w) {
                continue;
            }
            let protect = it.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            if let Some(s) = land_fields(r, uid, name, w, protect) {
                rows.push(s);
            }
        }
    }
    for (x, y, facade) in
        crate::game::world::building_triples_rect(&cfg.data_dir, u.region, r, u.guild_id.max(0))
    {
        bld.push_str(&format!(",{x},{y},\"{facade}\""));
    }
    // 玩家要塞的 bld 三元组：只发领土行（city_type=4）时客户端固定画
    // part_96（施工工地/脚手架），建成后也不换图——这就是「创建中/创建完成
    // 显示同一张工地贴图」的根因。facade 字符 = 部件编号的 ASCII：
    //   建造中  '`'（96 = part_96，木栅栏+地基工地）
    //   已建成  'w'（119 = part_119，完整军事要塞）
    // 走 bld 组装通道后由 addBuilding 覆盖 city_type 的固定模型。
    {
        let fort_now = unix_now();
        for f in crate::flow::fort::load(&cfg.data_dir) {
            let (fx, fy) = (f.wid / 10000, f.wid % 10000);
            if !in_rect(fx, fy, r) {
                continue;
            }
            let fc = if crate::flow::fort::is_done(&f, fort_now) { "w" } else { "`" };
            bld.push_str(&format!(",{fx},{fy},\"{fc}\""));
        }
    }
    let city_rows = crate::game::world::view_rows_rect(&cfg.data_dir, u.region, r, u.guild_id.max(0));
    for (row, uid, gid) in &city_rows {
        rows.push(row.clone());
        // packet[0] 登记城池归属人：客户端用 packet[2] 第 4 字段当 building 的
        // userId，再用 packet[0] 查 union_id。不登记就查不到公会，详情里
        // 已归属的城会显示成「野」。已登记过的（比如本公会 AI）不覆盖。
        if *uid == 0 || *uid == u.user_id {
            continue;
        }
        let prefix = format!("{uid},");
        if users.iter().any(|s| s.starts_with(&prefix)) {
            continue;
        }
        users.push(format!("{uid},{gid},0,0"));
    }
    // 玩家要塞：以 city_type=4（客户端 CommonData.cityState.stronghold，即「要塞」）
    // 领土行下发，TerrainData.receiveData 会 setCityTypeBuildingData 画要塞建筑并按
    // userid 上归属色；建造倒计时分支也只认 city_type ∈ {subcity(3), stronghold(4)}。
    // 要塞格已在领地循环里被跳过，不会再发 city_type=2，避免被领地行覆盖。
    for f in crate::flow::fort::load(&cfg.data_dir) {
        let (fx, fy) = (f.wid / 10000, f.wid % 10000);
        if !in_rect(fx, fy, r) {
            continue;
        }
        // 2008 地形行只能是 city_type=4：TerrainData 只对 4 画要塞模型，
        // 12/13 实测连建筑都不出现（只剩名牌）。工地的木栅+蓝光柱就是 4
        // 的固定贴图，改外观得从 bld 串/facade 下手，不能靠换类型。
        rows.push(format!(
            "{fx},{fy},4,{},\"{}\",0,0,0,0,0,0",
            f.owner_uid,
            escape_json(&f.name)
        ));
    }
    let mut elems: Vec<String> = vec![
        format!("[{}]", users.join(",")),
        format!("[{x0},{y0},{x1},{y1},\"{}\"]", fog_string(r, &centers)),
        format!("[{}]", rows.join(",")),
        format!("[{bld}]"),
        format!(
            "[{}]",
            field_army_rows(cfg, u.user_id as i32, r, armies, unix_now()).join(",")
        ),
    ];
    // packet[5]= valleyData(null)，packet[6]= 地形倒计时数组，packet[7]= null，
    // packet[8]= []。客户端 TerrainData.receiveData 会先读 packet[6].length，
    // 若为 null 直接抛 TypeError，后面的 updateFog 永远不执行，地图视野
    // （FOGCENTER 亮度层）就不会刷新——这正是「视野亮度没有区别」的根因。
    elems.push("null".to_string()); // [5] valleyData
    elems.push("[]".to_string()); // [6] terrain countdown
    elems.push("null".to_string()); // [7]
    elems.push("[]".to_string()); // [8]
    format!("[{}]", elems.join(","))
}

/// 261 MINI_MAP_WORLD_INFO 的响应：`{wid: 归属公会id}`。
/// 客户端 MiniMapData.receiveDataInMap 用它配合 TerrainData.getUnionRelationShip
/// 给大地图上的 NPC 城按敌我关系着色；真实的城图标来自客户端静态表，
/// 这里只补充已经被公会占领的城，空对象也不会影响未占领城的显示。
pub(crate) fn mini_map_world_json(cfg: &Config) -> String {
    let mut items: Vec<String> = Vec::new();
    for line in std::fs::read_to_string(format!("{}/npc_city_state.txt", cfg.data_dir))
        .unwrap_or_default()
        .lines()
    {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 2 || f[0].starts_with('#') {
            continue;
        }
        let wid = f[0].trim().parse::<i32>().unwrap_or(0);
        let owner = f[1].trim().parse::<i32>().unwrap_or(0);
        if wid > 0 && owner > 0 {
            items.push(format!("\"{wid}\":{owner}"));
        }
    }
    format!("{{{}}}", items.join(","))
}

/// 262 MINI_MAP_REGION_INFO 的响应，格式严格按
/// MiniMapData.receiveDataInState：
///   [0] {wid: [unionId, unionName]}  NPC 城归属
///   [1] {wid: relation}              自己的城（1=own_self，绿色）
///   [2] {wid: relation}              公会成员城（2=free_ally，蓝色小点）
///   [3] []                            队长/部队标记（客户端当前不绘制）
/// 蓝点不显示的根因是这里一直回 {"result":0}，客户端拿不到 unionMemberList。
pub(crate) fn mini_map_region_json(u: &UserCtx, cfg: &Config, region: i32) -> String {
    let mut npc: Vec<String> = Vec::new();
    for line in std::fs::read_to_string(format!("{}/npc_city_state.txt", cfg.data_dir))
        .unwrap_or_default()
        .lines()
    {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 2 || f[0].starts_with('#') {
            continue;
        }
        let wid = f[0].trim().parse::<i32>().unwrap_or(0);
        let owner = f[1].trim().parse::<i32>().unwrap_or(0);
        if wid <= 0 || owner <= 0 {
            continue;
        }
        if crate::game::world::city(wid).map(|c| c.region != region).unwrap_or(true) {
            continue;
        }
        let name = crate::game::guild::guild_name_of(&cfg.data_dir, owner).unwrap_or_default();
        npc.push(format!("\"{wid}\":[{owner},\"{}\"]", escape_json(&name)));
    }
    // 自己的主城：relation 1 = own_self，客户端画绿色定位标。
    let own = if u.city_wid() > 0 {
        format!("\"{}\":1", u.city_wid())
    } else {
        String::new()
    };
    // 公会成员的主城：relation 2 = free_ally，客户端画蓝色小点。
    let mut members: Vec<String> = Vec::new();
    let gid = u.guild_id.max(0);
    if gid > 0 {
        for line in store::read_chars(&format!("{}/{}", cfg.data_dir, CHARS_FILE)).lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 6 || f[0].starts_with('#') || f[0] == u.account {
                continue;
            }
            if f[3].parse::<i32>().unwrap_or(0) != region {
                continue;
            }
            if crate::game::guild::guild_id_of(&cfg.data_dir, f[0]) != gid {
                continue;
            }
            let x = f[4].parse::<i32>().unwrap_or(0);
            let y = f[5].parse::<i32>().unwrap_or(0);
            if x > 0 && y > 0 {
                members.push(format!("\"{}\":2", x * 10000 + y));
            }
        }
    }
    format!(
        "[{{{}}},{{{}}},{{{}}},[]]",
        npc.join(","),
        own,
        members.join(",")
    )
}

/// 263 MINI_MAP_ALLY_INFO 的响应：主界面右上角 SmallMiniMap 用的
/// 公会成员城 wid 数组。客户端 receiveAllyData 只接收纯 wid 列表，
/// refreshAllyCity 会为每个非自己主城画一个蓝色小方块（0,0,255）。
/// 原先这里也落到通用分支回 {"result":0}，所以主地图上看不到成员蓝点。
pub(crate) fn mini_map_ally_json(u: &UserCtx, cfg: &Config) -> String {
    let gid = u.guild_id.max(0);
    if gid <= 0 {
        return "[]".to_string();
    }
    let mut items: Vec<String> = Vec::new();
    for line in store::read_chars(&format!("{}/{}", cfg.data_dir, CHARS_FILE)).lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 6 || f[0].starts_with('#') || f[0] == u.account {
            continue;
        }
        if crate::game::guild::guild_id_of(&cfg.data_dir, f[0]) != gid {
            continue;
        }
        let x = f[4].parse::<i32>().unwrap_or(0);
        let y = f[5].parse::<i32>().unwrap_or(0);
        if x > 0 && y > 0 {
            items.push((x * 10000 + y).to_string());
        }
    }
    format!("[{}]", items.join(","))
}

/// 全部要塞的 Tb_world_city 行。
/// 建造中下发 city_type=4（stronghold）+ state=1/building=1/end_time=完工时刻：
/// 客户端 TerrainData 只在 state=building 且 city_type∈{subcity,stronghold} 时
/// addCountDownObject(end_time, needTime, wid, 3)，格子标签文字就是
/// end_time-serverTime（11-29 00:04 实机 01:05:47 对得上）。
/// 建成下发 state=0/building=0，客户端不挂施工倒计时、改画石砌要塞；但
/// end_time 仍带真实建成时刻——「完成时间」字段靠它展示，别清成 0。
pub(crate) fn fort_rows_json(dir: &str, region: i32) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut out = String::new();
    for f in crate::flow::fort::load(dir) {
        let done = crate::flow::fort::is_done(&f, now);
        let (city_type, state, building, end_time) = if done {
            (4, 0, 0, f.end)
        } else {
            (4, 1, 1, f.end)
        };
        out.push_str(&format!(
            ",[2,\"Tb_world_city\",{{\"wid\":{wid},\"city_type\":{city_type},\"state\":{state},\"building\":{building},\"end_time\":{end_time},\"build_time\":0,\"userid\":{uid},\"union_id\":{union},\"name\":\"{name}\",\"belong_city\":0,\"param\":53,\"level\":{level},\"durability_cur\":100,\"durability_max\":100,\"protect_end_time\":0,\"guard_end_time\":0,\"region\":{region},\"facade\":\"\",\"durability_time\":0}}]",
            wid = f.wid,
            city_type = city_type,
            uid = f.owner_uid,
            union = f.guild_id,
            name = escape_json(&f.name),
            level = f.level,
        ));
    }
    out
}

/// 要塞内部的 Tb_user_city / Tb_build / Tb_build_effect_city 行。
///
/// 客户端进入要塞后，InnerMainTools 用 PoliticsUtil.getBuildInfo(curCityid, 11)
/// 从 Tb_build 查“堡垒”设施（DB_build build_id=11，city_type=4）。服务端此前
/// 只发 Tb_world_city，Tb_build 里没有要塞这一行，查不到就退回主城设施/扩建，
/// 表现为“点进要塞看到的是主城设施界面”。
///
/// 只给要塞归属者本人和同公会成员发，避免其他玩家把别人的要塞当成自己的城。
/// 建造中 state=1/building=11，完工后 state=0/building=0；end_time 始终保留
/// 真实完工时刻，供设施面板显示“完成时间”。
pub(crate) fn fort_city_rows_json(dir: &str, viewer_uid: u32, viewer_gid: i32) -> String {
    let now = unix_now();
    let mut out = String::new();
    for f in crate::flow::fort::load(dir) {
        if viewer_uid != f.owner_uid && (viewer_gid <= 0 || viewer_gid != f.guild_id) {
            continue;
        }
        let done = crate::flow::fort::is_done(&f, now);
        let (state, building, build_state, queue) = if done {
            (0, 0, 0, 0)
        } else {
            (1, 11, 1, 1)
        };
        let wid = f.wid;
        let level = f.level;
        let name = escape_json(&f.name);
        let start = f.start;
        let end = f.end;
        // 主城 Tb_build 的主键规则：city_wid * 100 + build_id。
        let build_key = wid * 100 + 11;
        out.push_str(&format!(
            ",[2,\"Tb_user_city\",{{\"city_wid\":{wid},\"city_type\":4,\"state\":{state},\"cityState\":0,\"building\":{building},\"build_time\":{start},\"end_time\":{end},\"level\":{level},\"name\":\"{name}\",\"wid\":{wid},\"userid\":{uid},\"redif_cur\":0,\"redif_time\":0,\"redif_add\":0,\"redif_max\":0,\"army_queue_cur\":0,\"army_queue_max\":1,\"garrison\":\"\",\"extend_wids\":\"\",\"wood_cost\":0,\"iron_cost\":0,\"food_cost\":0}}]",
            uid = f.owner_uid,
        ));
        out.push_str(&format!(
            ",[2,\"Tb_build\",{{\"build_id_u\":{build_key},\"build_city_id\":{wid},\"build_id\":11,\"level\":{level},\"state\":{build_state},\"queue\":{queue},\"end_time\":{end},\"build_time\":{start}}}]"
        ));
        // 要塞驻军槽数取 reside_max，不是 army_max（见 ArmyListCityUtil.
        // getCityArmyBaseInfo：守城类型走 reside_max 分支）。DB_build_cost 1101
        // 的 effect "112,n" 就是 n 个驻军位，Lv1=1、Lv2=2 …，因此这里必须发
        // 要塞等级；发 10000 会让 Lv1 要塞直接亮 5 个队伍位。
        out.push_str(&format!(
            ",[2,\"Tb_build_effect_city\",{{\"city_wid\":{wid},\"army_max\":10000,\"army_pos_front\":3,\"army_queue_add\":0,\"garrison_hero_cost\":0,\"army_cost_max\":10000,\"reside_max\":{level},\"recruit_time\":100,\
\"country_recruit_time_han\":0,\"country_recruit_time_wei\":0,\
\"country_recruit_time_shu\":0,\"country_recruit_time_wu\":0,\"country_recruit_time_qun\":0}}]"
        ));
    }
    out
}

/// 已建要塞的 wid 集合。要塞建在自有领地上，而 u.lands / characters.txt 的
/// 领地列表仍会保留该格；若再把它按领地行(city_type=2)下发，后到的领地行会
/// 覆盖要塞行(city_type=4)，客户端就会把要塞当普通领地渲染：点「进入」变成
/// 主城队伍 + 扩建、建成后仍是农田贴图而不是石砌要塞。凡是要发 city_type=2
/// 领地行的地方，都必须跳过这些 wid。
pub(crate) fn fort_wid_set(data_dir: &str) -> HashSet<i32> {
    crate::flow::fort::load(data_dir).into_iter().map(|f| f.wid).collect()
}

/// 按矩形生成 90005 的 Tb_world_city 行（自己 + 同州其他角色 + 城池）。
pub(crate) fn world_city_rows_rect(u: &UserCtx, cfg: &Config, r: (i32, i32, i32, i32)) -> String {
    let mut out = String::new();
    for (_, row) in world_city_rows_rect_entries(u, cfg, r) {
        out.push(',');
        out.push_str(&row);
    }
    out.push_str(&crate::game::world::owned_rows_json_rect(&cfg.data_dir, u.region, r, u.guild_id.max(0)));
    // 要塞自己的设施表行：客户端进要塞后靠 Tb_build 找“堡垒”设施，
    // 缺行会退回主城设施界面。
    out.push_str(&fort_city_rows_json(&cfg.data_dir, u.user_id, u.guild_id.max(0)));
    out
}

/// rect 内「自己 + 同州其他角色」的主城/领地行，按 wid 拆开返回。
/// 打地广播用它做 diff：只推新增/变化的地块，不再每次全量 82 块地。
pub(crate) fn world_city_rows_rect_entries(
    u: &UserCtx,
    cfg: &Config,
    r: (i32, i32, i32, i32),
) -> Vec<(i32, String)> {
    let mut out: Vec<(i32, String)> = Vec::new();
    let forts = fort_wid_set(&cfg.data_dir);
    let city_row = |uid: i32, name: &str, x: i32, y: i32, level: i32, region: i32| {
        if !in_rect(x, y, r) {
            return None;
        }
        let wid = x * 10000 + y;
        Some((wid, format!(
            "[2,\"Tb_world_city\",{{\"wid\":{wid},\"city_type\":1,\"state\":0,\"building\":0,\"end_time\":0,\"build_time\":0,\"userid\":{uid},\"union_id\":0,\"name\":\"{}\",\"belong_city\":0,\"param\":0,\"durability_cur\":100,\"durability_max\":100,\"protect_end_time\":0,\"guard_end_time\":0,\"region\":{region},\"facade\":\"{}\",\"durability_time\":0}}]",
            escape_json(name),
            facade_for(level, cfg)
        )))
    };
    let land_row = |uid: i32, wid: i32, region: i32| {
        let (x, y) = (wid / 10000, wid % 10000);
        if !in_rect(x, y, r) {
            return None;
        }
        let land = crate::game::land::land_def(wid);
        Some((wid, format!(
            "[2,\"Tb_world_city\",{{\"wid\":{wid},\"city_type\":2,\"state\":0,\"building\":0,\"end_time\":0,\"build_time\":0,\"userid\":{uid},\"union_id\":0,\"name\":\"{}\",\"belong_city\":0,\"param\":0,\"durability_cur\":100,\"durability_max\":100,\"protect_end_time\":0,\"guard_end_time\":0,\"region\":{region},\"facade\":\"\",\"durability_time\":0}}]",
            escape_json(&format!("Lv.{} {}", land.level, land.res_text))
        )))
    };
    if let Some(row) = city_row(u.user_id as i32, &u.name, u.city_x, u.city_y, u.level, u.region) {
        out.push(row);
    }
    // 要塞行：city_type=4 + building=1（建造中，end_time=完工时刻），让客户端
    // DbDataChange 里 getWorldCityInfo(fort wid) 命中——面板点击、要塞数据、
    // removeDataOverArea 的存活判断都靠它。拆塞/弃地后 wid 从 entries 消失，
    // broadcast_world 的 diff 会自动补 REMOVE 行。
    for f in crate::flow::fort::load(&cfg.data_dir) {
        let (fx, fy) = (f.wid / 10000, f.wid % 10000);
        if !in_rect(fx, fy, r) {
            continue;
        }
        // 客户端 CommonData.cityState：0=normal 1=building 2=removing。
        // 「建造中」必须下发 state=1（不只是 building=1）：TerrainData 的
        // 倒计时分支判断 row.state == cityState.building，才会
        // addCountDownObject(end_time, needTime, wid, 3) 在格子上挂进度倒计时。
        // 到点（end 已过）一律按建成（state=0）下发，别让工地永久挂着；
        // 但 end_time 保留真实建成时刻，供「完成时间」展示。
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let done = crate::flow::fort::is_done(&f, now);
        let building = if done { 0 } else { 1 };
        let state = if done { 0 } else { 1 };
        let end_time = f.end;
        out.push((
            f.wid,
            format!(
                "[2,\"Tb_world_city\",{{\"wid\":{wid},\"city_type\":{city_type},\"state\":{state},\"building\":{building},\"end_time\":{end_time},\"build_time\":0,\"userid\":{uid},\"union_id\":{union},\"name\":\"{name}\",\"belong_city\":0,\"param\":53,\"level\":{level},\"durability_cur\":100,\"durability_max\":100,\"protect_end_time\":0,\"guard_end_time\":0,\"region\":{region},\"facade\":\"\",\"durability_time\":0}}]",
                wid = f.wid,
                city_type = 4,
                state = state,
                building = building,
                end_time = end_time,
                uid = f.owner_uid,
                union = f.guild_id,
                name = escape_json(&f.name),
                level = f.level,
                region = u.region,
            ),
        ));
    }
    for (wid, _, _) in &u.lands {
        if *wid == u.city_wid() || forts.contains(wid) {
            continue;
        }
        if let Some(row) = land_row(u.user_id as i32, *wid, u.region) {
            out.push(row);
        }
    }
    for line in store::read_chars(&format!("{}/{}", cfg.data_dir, CHARS_FILE)).lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 9 || f[0].starts_with('#') || f[0] == u.account {
            continue;
        }
        if f[3].parse::<i32>().unwrap_or(0) != u.region {
            continue;
        }
        let uid = f[1].parse::<i32>().unwrap_or(0);
        let level = f.get(7).and_then(|v| v.parse::<i32>().ok()).unwrap_or(1);
        let (x, y) = (
            f[4].parse::<i32>().unwrap_or(0),
            f[5].parse::<i32>().unwrap_or(0),
        );
        if let Some(row) = city_row(uid, f[2], x, y, level, u.region) {
            out.push(row);
        }
        for part in f.get(8).unwrap_or(&"").split(';') {
            if let Some(w) = part
                .split(':')
                .next()
                .and_then(|s| s.parse::<i32>().ok())
            {
                if forts.contains(&w) {
                    continue;
                }
                if let Some(row) = land_row(uid, w, u.region) {
                    out.push(row);
                }
            }
        }
    }
    out
}
