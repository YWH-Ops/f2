//! `21` 地块面板信息（`LandDetailInfo` / `MapSelect_*`）。
//!
//! 回包必须是**长度 13 的位置数组**：`LandDetailInfo.reloadData1` /
//! `MapSelect_Title.setUI` / `MapSelect_Top.setUI` 按 `[1]..[12]` 取归属名、
//! 耐久、守军恢复时间、守军当前/上限。旧实现走 `default {"result":0}`，
//! 全是 `undefined`，面板只能 fallback 成本地缺省值。
//!
//! S31 从 `exec/dispatch.rs` 整段搬出，行为零变化。

use std::net::SocketAddr;

use crate::exec::json::{escape_json, json_int_at};
use crate::log::log_line;
use crate::load::config::Config;
use crate::logic::UserCtx;

pub(crate) fn field_info(
    user: &UserCtx,
    cfg: &Config,
    peer: &SocketAddr,
    text: &str,
) -> String {
    let x = json_int_at(text, 0).unwrap_or(0) as i32;
    let y = json_int_at(text, 1).unwrap_or(0) as i32;
    let wid = x * 10000 + y;
    // 城池（npc_city 表里有的 wid）必须走城池口径：耐久取 durability_max，
    // [10]/[11] 取**主力守军队数**的当前/满编（DB_army_count[param].count：
    // Lv9 城 45、Lv10 首府 60）。走资源地公式会把 Lv10 首府算成 Lv4 铁矿地，
    // 面板显示 5000/5000。
    if let Some((g_cur, g_max, hp, dmax)) = crate::flow::land_info::city_panel(&cfg.data_dir, wid) {
        log_line(&format!(
            "[{peer}] field info ({x},{y}) wid={wid} city guard={g_cur}/{g_max} dur={hp}/{dmax}"
        ));
        return format!("[0,\"\",\"\",\"\",{hp},{dmax},0,{hp},0,0,{g_cur},{g_max},0]");
    }
    let def = crate::flow::land_info::land_def(wid);
    let owned = user.lands.iter().any(|(w, _, _)| *w == wid);
    // [1]归属玩家名 / [2]公会名：自己的地取自己，别人的地按 wid 反查
    // characters.txt 的 lands 列（AI 玩家也在表里）。旧实现对他人地块一律
    // 下发空串，MapSelect_Top 的人像行（ownerName）和菱形行（allianceName）
    // 就永远是空白。
    let (owner_raw, owner_gid) = if owned {
        (user.name.clone(), user.guild_id)
    } else {
        crate::flow::land_info::land_owner_of(&cfg.data_dir, wid)
            .map(|(_, n, g)| (n, g))
            .unwrap_or((String::new(), 0))
    };
    let owner = escape_json(&owner_raw);
    let alliance = if owner_gid > 0 {
        escape_json(
            &crate::flow::land_info::guild_name_of(&cfg.data_dir, owner_gid).unwrap_or_default(),
        )
    } else {
        String::new()
    };
    // 已占领 = 守军被击溃；未占领 = 满编守军。
    let cur = if owned { 0 } else { def.garrison_count };
    // [10]/[11] = 当前/上限，只有 MapSelect_Top 的 isNpcCity 分支会读
    // （local8/local9）。上限取「满编守军」与 ConfigData.NPC_RECRUIT_REDIF_MAX(=100)
    // 的较大者——守军每卡兵力最高 10000（Lv9 两军 6 卡 60000），用 100 当上限
    // 会显示「60000/100」。别把 NPC_FORT_TYPE_RECRUIT 的 2000 当成兵力上限。
    // 资源地的守军强度展示走客户端本地 DB_army_count（「Lv.X xN」），不读这两个字段。
    let max = def.garrison_count.max(crate::flow::land_info::garrison_max());
    // 原版地块耐久（LandUtil.getDurabilityInfo）：普通资源地不在静态
    // DB_world_city 里，未占领时走 fallback [1,1]；玩家占领后按 city_type=2 的
    // 耐久上限显示 100/100。旧实现写死 1000/1000，与任何原版地块都对不上。
    let (dur_cur, dur_max) = if owned { (100, 100) } else { (1, 1) };
    log_line(&format!(
        "[{peer}] field info ({x},{y}) wid={wid} code={} lv={} res={} garrison={cur}/{max} owned={owned} dur={dur_cur}/{dur_max}",
        def.code, def.level, def.res_text
    ));
    // [1]owner [2]alliance [3]superAlliance [4/5]耐久
    // [6]守军恢复时间 [7]耐久缓存 [10/11]当前/上限 [12]数量恢复时间
    format!("[0,\"{owner}\",\"{alliance}\",\"{alliance}\",{dur_cur},{dur_max},0,{dur_cur},0,0,{cur},{max},0]")
}

/// `22` GET_NPC_RECRUIT_INFO_CMD json=[landId] —— 守军/民兵当前数。
/// `MapSelect_Top.refreshMilitia` 取 arg[0][0]，上限由本地
/// `ConfigData.NPC_RECRUIT_REDIF_MAX(=100)` 决定，显示 "当前/100"。
/// 与 `field_info` 同一套口径（主城 / 自己的地 = 已占领 = 0 守军）。
pub(crate) fn militia(user: &UserCtx, peer: &SocketAddr, text: &str) -> String {
    let wid = json_int_at(text, 0).unwrap_or(0) as i32;
    let is_city = wid > 0 && wid == user.city_wid();
    let owned = user.lands.iter().any(|(w, _, _)| *w == wid);
    let def = crate::flow::land_info::land_def(wid);
    let cur = if is_city || owned { 0 } else { def.garrison_count };
    log_line(&format!(
        "[{peer}] npc recruit info wid={wid} lv={} -> [{cur}]",
        def.level
    ));
    format!("[{cur}]")
}
