// 排行榜 cmd 700（个人/公会/州）

use std::collections::HashMap;

use super::*;

// 排行榜 cmd 700 -> JSON
// 请求 [offset, count, type]，type: 0=个人 1=公会 2=州
// 回包 [type, self_rank, self_info, insert_idx, order_list]
// order_list 每项 [rank0based, infoObj]（反汇编 RankingOverview.show_cell_content）
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub(crate) struct RankEntry {
    rank_power: u32,
    info: String, // JSON 对象
}

pub(crate) fn rank_info(
    uid: u32,
    union_id: u32,
    name: &str,
    power: u32,
    region: u32,
    level: u32,
    extra: &str,
) -> String {
    let name = esc(name);
    format!(
        "{{\"user_id\":{uid},\"union_id\":{union_id},\"name\":\"{name}\",\"power\":{power},\"country\":\"CN\",\"language\":\"zh\",\"region\":{region},\"level\":{level}{extra}}}"
    )
}

pub fn rank_reply(data_dir: &str, text: &str, u: &UserView, chars: &str) -> String {
    // land_def 按区服数据目录取地块等级，排行线程需先定向。
    crate::game::land::set_cur_data_dir(data_dir);
    let kind = json_int_at(text, 2).unwrap_or(0) as i32;
    let mut entries: Vec<RankEntry> = Vec::new();
    // 全程只锁一次公会库：个人榜要带账号所属公会，公会榜要读公会列表。
    let s = store(data_dir);
    let my_gid = s.my_guild_id(u);

    if kind == 0 {
        // 个人榜：所有存档账号 + 种子 NPC 玩家。
        for line in chars.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 8 || f[0].starts_with('#') {
                continue;
            }
            let uid = f[1].parse::<u32>().unwrap_or(0);
            let name = f[2];
            let region = f[3].parse::<u32>().unwrap_or(1);
            let level = f[7].parse::<u32>().unwrap_or(1);
            let lands = f.get(8).map(|s| s.split(';').count() as u32).unwrap_or(0);
            // 与 UserCtx::forces_power 同口径：只按占领土地等级查表求和，
            // 不再用旧的 level*40 + lands*60（会与公会成员列表/个人中心不一致）。
            let land_power: i32 = f
                .get(8)
                .map(|s| {
                    s.split(';')
                        .filter(|x| !x.trim().is_empty())
                        .map(|x| {
                            let wid = x.split(':').next().unwrap_or("").parse::<i32>().unwrap_or(0);
                            let lv = crate::game::land::land_def(wid).level as usize;
                            crate::logic::MIGHT_LAND
                                .get(lv.wrapping_sub(1))
                                .copied()
                                .unwrap_or(0)
                        })
                        .sum()
                })
                .unwrap_or(0);
            let power = if uid == u.user_id {
                u.power
            } else {
                (crate::logic::MIGHT_BASE + land_power) as u32
            };
            // 该账号若已入会，带上 union_id，客户端才能显示公会标签。
            let gid = s.my_guild.get(f[0]).copied().unwrap_or(0).max(0) as u32;
            let info = rank_info(
                uid,
                gid,
                name,
                power,
                region,
                level,
                &format!(
                    ",\"branch_city_count\":{},\"fort_count\":{},\"land_count\":{}",
                    lands / 3,
                    lands / 5,
                    lands
                ),
            );
            entries.push(RankEntry { rank_power: power, info });
        }
        for (name, uid, power, region) in SEED_PLAYERS {
            let info = rank_info(
                *uid,
                0,
                name,
                *power,
                *region,
                20,
                &format!(
                    ",\"branch_city_count\":{},\"fort_count\":{},\"land_count\":{}",
                    power / 4000,
                    power / 6000,
                    power / 800
                ),
            );
            entries.push(RankEntry { rank_power: *power, info });
        }
    } else if kind == 1 {
        // 公会榜：种子公会 + 玩家创建的公会。
        for g in s.guilds.iter() {
            let info = rank_info(
                g.leader_uid,
                g.id as u32,
                &g.name,
                g.power,
                g.region,
                g.level,
                &format!(
                    ",\"total_member\":{},\"total_npc_city\":{}",
                    g.member_count(),
                    g.npc_city_count
                ),
            );
            entries.push(RankEntry { rank_power: g.power, info });
        }
    } else {
        // 州榜：按 region 聚合各账号 + 种子玩家势力。
        let mut sums: HashMap<u32, u32> = HashMap::new();
        for line in chars.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 8 || f[0].starts_with('#') {
                continue;
            }
            let region = f[3].parse::<u32>().unwrap_or(1);
            let level = f[7].parse::<u32>().unwrap_or(1);
            let uid = f[1].parse::<u32>().unwrap_or(0);
            let p = if uid == u.user_id { u.power } else { 500 + level * 40 };
            *sums.entry(region).or_insert(0) += p;
        }
        for (_, _, power, region) in SEED_PLAYERS {
            *sums.entry(*region).or_insert(0) += power;
        }
        for (region, power) in sums {
            let name = REGION_NAMES
                .get(region.saturating_sub(1) as usize)
                .copied()
                .unwrap_or("未知州");
            let info = rank_info(0, 0, name, power, region, 1, "");
            entries.push(RankEntry { rank_power: power, info });
        }
    }

    // 按势力值降序，稳定排序（同名次按插入顺序）。
    entries.sort_by(|a, b| b.rank_power.cmp(&a.rank_power));
    let order: Vec<String> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| format!("[{},{}]", i, e.info))
        .collect();

    // 自己的名次：个人榜按 user_id，公会榜按 union_id(=自己公会)，州榜按 region。
    let self_rank = if kind == 0 {
        entries.iter().position(|e| e.info.contains(&format!("\"user_id\":{}", u.user_id)))
    } else if kind == 1 {
        if my_gid > 0 {
            entries.iter().position(|e| e.info.contains(&format!("\"union_id\":{}", my_gid)))
        } else {
            None
        }
    } else {
        None
    };
    let self_rank = self_rank.map(|v| v as i32).unwrap_or(-1);
    let self_info = if kind == 0 {
        Some(rank_info(
            u.user_id,
            my_gid.max(0) as u32,
            &u.name,
            u.power,
            u.region,
            1,
            ",\"branch_city_count\":0,\"fort_count\":0,\"land_count\":0",
        ))
    } else if kind == 1 && my_gid > 0 {
        // 公会榜的「我的排名」：回自己公会的条目，客户端直接复用同一个 cell 渲染。
        s.guilds.iter().find(|g| g.id == my_gid).map(|g| {
            rank_info(
                g.leader_uid,
                g.id as u32,
                &g.name,
                g.power,
                g.region,
                g.level,
                &format!(
                    ",\"total_member\":{},\"total_npc_city\":{}",
                    g.member_count(),
                    g.npc_city_count
                ),
            )
        })
    } else {
        None
    };
    let self_info_s = self_info.unwrap_or_else(|| "null".to_string());
    let insert_idx = entries.len() as i32;

    format!(
        "[{kind},{self_rank},{self_info_s},{insert_idx},[{}]]",
        order.join(",")
    )
}

// ---------------------------------------------------------------------------
