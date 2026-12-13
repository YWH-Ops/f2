// 登录初始化 JSON（userGameInfo / 州列表）

use std::fs;

use super::*;

// userGameInfo carried by cmd 1 / cmd 2 json: [userDataTables, notices,
// dailyFirst, guildMarks, guildRelations]. user_stuff.joined_custom_channel is
// read as the chat channel cache list and must be an array, otherwise
// ChatDataChannel.m_cacheChannelVoList ends up undefined.
// Tb_user_exercise 行在此随登录包下发（客户端 ExerciseData.getExerciseInfo
// 直接读它）；训练地格表行量大（16 条），由 CG_CONNECT 后的 90005 补推。
pub(crate) fn game_info_json(u: &UserCtx) -> String {
    let st = &u.exercise;
    format!(
        "[[[\"Tb_user_stuff\",[{{\"userid\":{uid},\"notify\":\"\",\"joined_custom_channel\":[],\"goods_bought\":\"\",\"contacts\":[{contacts}]}}]],\
[\"Tb_user_exercise\",[{{\"user_id\":{uid},\"cur_exercise_id\":{cur},\"cur_coordinate\":{coord},\"exercise_count\":{cnt},\"last_refrsh_time\":{lr},\"exercise_reward_state\":{rs},\"exercise_reward\":\"{rw}\",\"exercise_statistic\":\"\",\"exercise_total\":{tot},\"win_count\":{win}}}]],\
[\"Tb_user_revenue\",[{tax_row}]],\
[\"Tb_user_union_attr\",[{attr_row}]]],[],0,{marks},[]]",
        uid = u.user_id,
        // 好友列表：客户端 RelationManager.onTbUserStuffChange 只认
        // Tb_user_stuff 行的 contacts 数组（逐个 parseInt 建 m_friendList），
        // 缺这个字段时「好友」页永远是空的。FriendsList 的 cell 文本直接取
        // m_friendList 的**原值**（不查玩家名），所以元素写成「uid 名字」：
        // JS parseInt("200004 南战战") 拿得到 uid，整串又能当显示名。
        contacts = crate::game::guild::member_named(&u.data_dir, u.guild_id)
            .into_iter()
            .filter(|(id, _)| *id != u.user_id && *id > 0)
            .map(|(id, name)| format!("\"{id} {}\"", name.replace('"', "")))
            .collect::<Vec<_>>()
            .join(","),
        cur = st.cur_id,
        coord = st.cur_coordinate,
        cnt = st.count,
        lr = st.last_refresh,
        rs = st.reward_state,
        rw = crate::game::exercise::ex_drops(st.cur_id),
        tot = st.total,
        win = st.win_count,
        tax_row = u.tax.row_json(u.user_id),
        // Tb_user_union_attr：客户端 GuildUtil.getGuildMarkTimeLeft /
        // getGuildMarkNewState 只读这张表的第一行，缺行则直接 return；
        // official_id 同时是 isUnionLeader/isUnionManager 的唯一来源。
        attr_row = crate::game::guild_mark::attr_object(
            &u.data_dir,
            u.user_id,
            unix_now(),
            crate::game::guild::member_of(&u.data_dir, u.guild_id, u.user_id)
                .map(|m| m.position)
                .unwrap_or(0),
        ),
        // userGameInfo[3] = guildMarks：客户端 LoginLogic.setGameInfo 直接把它
        // 交给 GuildUtil.resetGuildMarkData 逐行建旗，登录后地图上就有标记。
        marks = crate::game::guild_mark::rows_json(&u.data_dir, u.guild_id),
    )
}

pub(crate) fn region_list_json(cfg: &Config) -> String {
    fs::read_to_string(cfg.fix("regions.json"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            "[{\"region_id\":1,\"state\":0,\"percent\":0,\"default\":1}]".to_string()
        })
}
