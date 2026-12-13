// reply_pb 与请求体解析

use crate::log::log_line;
use crate::exec::pb;

use super::*;

/// 解析 cmd 10 请求体 `[[battleId,...]]` 里的 battleId 列表（顺序即客户端
/// m_reportProfileDataList 的顺序）。解析不出时返回空表，调用方回退为全量。
pub(crate) fn requested_battle_ids(text: &str) -> Vec<i64> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            cur.push(ch);
        } else if !cur.is_empty() {
            if let Ok(v) = cur.parse::<i64>() {
                out.push(v);
            }
            cur.clear();
        }
    }
    if let Ok(v) = cur.parse::<i64>() {
        out.push(v);
    }
    out
}

// The pb half of a GCJsonCmd reply. Create (cmd 2) needs it: the client's pb
// listener decodes Msg.Create and enters the world from playerAttr.
pub(crate) fn reply_pb(cmd_id: u32, user: &UserCtx, text: &str) -> Vec<u8> {
    match cmd_id {
        2 => {
            let attr = pb::player_attr(&pb_user(user));
            pb::snappy_compress(&pb::msg_create(true, Some(&attr)))
        }
        // One battle report per conquered land: battleId = 1..n matches the
        // land's conquest order (the client keys report rows by battleId).
10 => {
            // 战报列表逐条来自战斗快照：battleId 递增（重复攻打同一地块
            // 也各有一条），attackHp/defendHp = 战前逐卡兵力之和。
            // ReportData.receiveProfileReport 会 decode 这份 pb 填进
            // m_reportProfileDataList；pb 为空时列表项拿不到 m_battleReport，
            // UI 就停在 HeroAvatar 蓝图默认值（黑卡框 / BLADE OF W... / 30000）。
            // 训练（演武）战报也走同一份 profile：客户端开演武战报面板时发的
            // id 列表里就含 battleId >= EX_BATTLE_BASE（如
            // json=[[1000004,1000003,...]]）。
            //
            // 必须按客户端请求的 id 过滤：m_reportProfileData 只装了当前面板
            // 对应表（Tb_battle_report_attack 或 Tb_battle_report_exersice）
            // 的行，全量回 70 条会让第一条普通战报的 battleId 在演武面板里
            // 查不到，receiveProfileReport 的
            // m_reportProfileData[info.battleId][k] = info[k] 直接抛
            // TypeError 并中断整次分发，面板全白。
            let wanted = requested_battle_ids(text);
            let reports: Vec<Vec<u8>> = user
                .battles
                .iter()
                .filter(|rec| wanted.is_empty() || wanted.contains(&(rec.battle_id as i64)))
                .map(|rec| pb::battle_report_info(rec, &user.name))
                .collect();
            pb::snappy_compress(&pb::battle_report_profile_list(&reports))
        }
        // Detail report: the client asks for one battleId at a time
        // (GET_THE_BATTLE_REPORT_CMD json=[battleId]). Echo it back so the panel
        // keys its rows correctly instead of always showing battle 1.
        //
        // Report body format (reversed from ReportData.anlayeReport +
        // ReportAnalyze.analyze/parseReportAtom): the raw body is a ","-joined atom
        // list where every action code is TWO LOWERCASE base-36 chars ("0e" = 14).
        // anlayeReport converts the first pair (and the pair after every '#')
        // through StringUtil.ThirtySixToDecimal, inserts "," separators, and keeps
        // the '#' atom delimiters; atoms made of uppercase letters or indexes > 500
        // produce a negative/garbage index that later gets [0]-indexed off
        // m_warRoundKeyword and throws a TypeError inside receiveOneReport.
        //
        // Atom 14 = initArmy: "14,<pos>,<heroId>,..." populates attacker slots
        // 1..3 and defender slots 4..6 of the BattleAnimationData (DetailReportUI
        // builds both formation panels and their HeroCards from it — the newbie
        // guide's finger targets DetailReportAttackFormationItem/... panelHero1/
        // HeroCard/panelSoldier and DetailReportDefendFormationItem/.../panelHero2
        // require these heroes). "02"(BeforeWarStart) "08"(warBegin) "09,1"
        // (roundIndex) "0d"(WarEnd) are pass-through session markers that
        // parseReportAtom treats as ordinary atoms, so the log stays empty and the
        // panel opens with header/result/formations intact.
        11 => {
            // 战报详情按 battleId 取**战斗快照**生成（不再按 lands 下标现算）：
            // 每场战斗一条快照，战前/战后兵力、伤兵是战斗当刻的真实逐卡数值。
            // 5p=warInit(slot,level,army) 里的 army 是**本卡兵力**（卡片下方
            // 「X n级 兵力：m」标签读它），68=armyAfter(slot,战后兵力,本场伤兵)，
            // 6p=wounded_soldier(slot,总伤兵=max-战后)。找不到快照（旧档/越界）
            // 时退到最近一条，面板至少能打开。
            let battle_id = json_int_at(text, 0).unwrap_or(1) as i32;
            let rec = user
                .battles
                .iter()
                .find(|b| b.battle_id == battle_id)
                .or_else(|| user.battles.last());
            let report = match rec {
                Some(r) => report_body(r),
                None => String::new(),
            };
            log_line(&format!(
                "[battle] report detail id={battle_id} body={report}"
            ));
            pb::snappy_compress(&pb::battle_report_detail(battle_id, &report))
        }
        // 公会读类 cmd：protobuf（GuildOverviewInfo / GuildMemberList / ...）。
        100 | 103 | 104 | 111 | 112 | 121 | 136 | 148 => {
            let uv = crate::game::guild::UserView {
                account: user.account.clone(),
                user_id: user.user_id,
                name: user.name.clone(),
                region: user.region as u32,
                power: user.forces_power() as u32,
            };
            crate::game::guild::pb_reply(&user.data_dir, cmd_id, &text, &uv)
        }
        // 135 UNION_NPC_CITY_LIST -> pb GuildNpcCityList（本公会已占城池）。
        135 => crate::game::world::guild_city_list_pb(&user.data_dir, user.guild_id),
        _ => Vec::new(),
    }
}
