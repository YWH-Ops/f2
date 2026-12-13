// 战报行 / 战报体（cmd 10 列表与详情）


use super::*;

pub(crate) fn battle_report_rows_json(user: &UserCtx) -> String {
let name = &user.name;
    let uid = user.user_id;
    let mut rows = Vec::new();
    // 战报行逐条来自战斗快照（battleId 递增、永不重排）：重复攻打同一
    // 地块也会新增一条，不再和 lands 下标绑死。
    // 训练（演武）战报 battleId >= EX_BATTLE_BASE，走 Tb_battle_report_exersice
    // 行（exercise::report_rows_json），绝不混进普通占领战报列表。
    //
    // 只推最近 REPORT_PUSH_MAX 条：AI 托管下 battles 会无限累积（10001 曾
    // 到 130+ 条训练战报 + 56 条占领战报，两个包分别 199KB / 87KB，单条
    // JSON 就有 199KB）。客户端是 cocos2d-x + Lua，一次解析几百 KB 会卡
    // 到心跳超时并断开，然后 56s 退避重连、再收同样大的包，形成「总是
    // 卡顿无反应」的循环。限制条数后单包降到几十 KB。
    let recs: Vec<&BattleRecord> = user
        .battles
        .iter()
        .filter(|b| b.battle_id < crate::game::exercise::EX_BATTLE_BASE)
        .collect();
    let skip = recs.len().saturating_sub(crate::logic::REPORT_PUSH_MAX);
    for rec in recs.into_iter().skip(skip) {
        let battle_id = rec.battle_id;
        let time = rec.time;
        let wid = rec.wid;
        // 服务端记录的已读战报：read = battle_id <= reports_read（高水位），
        // 心跳重推时带上 read:1，客户端未读提示断循环。
        let read = if (battle_id as usize) <= user.reports_read { 1 } else { 0 };
        // 守军展示字段按地块派生，与 cmd 21/22 地块详情、cmd 10 的
        // BattleReportProfileList 三处同源；兵力取战斗快照逐卡之和。
        // 多军地块（Lv6-9）每波各有一条战报：首卡按快照定位到该波军队，
        // 第 2 波战报显示第 2 支军队的首卡，而不是永远第一支。
        let def = crate::game::land::land_def(rec.wid);
        let (dh, dl) = match rec.def.first() {
            Some(c) if c.hero_id > 0 => (c.hero_id, c.level),
            _ => (def.garrison_hero, def.garrison_level),
        };
        // 原版守军名是本地化文本「守军」，不带星级；统一取 land_def 的
        // garrison_name，避免这里再拼一份和地块详情/详情 pb 不一致的名字。
        let dn = escape_json(&def.garrison_name);
        let wn = escape_json(&def.name);
        let dp = rec.def_hp();
        let ap = rec.atk_hp();
        // DetailReportUI.initContent 的守军卡读的是 BattleReportInfo
        // .defendAdvance / .defendHeroType（即这些表行），不是 cmd 11 的
        // report 原子串。星级/觉醒/兵种取战斗快照，与详情 5p 原子同源，
        // 详情里守军卡星级/兵种才不会与列表、地块详情对不上。
        let enc = |cards: &[BattleCard]| -> (String, String) {
            let mut adv = vec!["0,0".to_string()];
            let mut typ = vec!["0".to_string()];
            for c in cards.iter().take(3) {
                adv.push(format!("{},{}", c.advance, c.awake));
                typ.push(c.hero_type.to_string());
            }
            while adv.len() < 4 {
                adv.push("0,0".to_string());
                typ.push("1".to_string());
            }
            (adv.join(";"), typ.join(","))
        };
        let (dadv, dtyp) = enc(&rec.def);
        // 攻方三个阵位用出征武将真实的进阶/觉醒与兵种（战斗快照），
        // 别写死 "0,0;..." / "0,1,1,1"：玩家带骑兵/弓兵时列表里的卡会
        // 显示成步兵，和上阵界面看到的不一致。
        let (aadv, atyp) = enc(&rec.atk);
        let hero_id = rec.atk.first().map(|c| c.hero_id).unwrap_or(100003);
        // 打 NPC 守军地块是占领战：result=2(SUC_OCCP) 显示「成功占领」、
        // 失败=0(FALSE)；bandit=0 才不会被客户端覆盖成「掠夺成功」。
        let result = if rec.won { 2 } else { 0 };
        rows.push(format!(
            "[1,\"Tb_battle_report_attack\",{{\"battleId\":{battle_id},\"battle_id\":{battle_id},\"attack\":1,\"isRepair\":0,\"result\":{result},\"read\":{read},\"ambush\":0,\"attackAdvance\":\"{aadv}\",\"attack_advance\":\"{aadv}\",\"attackArmyGroup\":\"\",\"attack_army_group\":\"\",\"attackBaseHeroId\":{hero_id},\"attack_base_hero_id\":{hero_id},\"attackBaseLevel\":1,\"attack_base_level\":1,\"attackHeroType\":\"{atyp}\",\"attack_hero_type\":\"{atyp}\",\"attackHp\":{ap},\"attack_hp\":{ap},\"attackName\":\"{name}\",\"attack_name\":\"{name}\",\"attackGuildName\":\"\",\"attack_guild_name\":\"\",\"attackGuildId\":0,\"attack_guild_id\":0,\"attackerBandit\":0,\"attacker_bandit\":0,\"attackUserId\":{uid},\"attack_user_id\":{uid},\"defendAdvance\":\"{dadv}\",\"defend_advance\":\"{dadv}\",\"defendArmyGroup\":\"\",\"defend_army_group\":\"\",\"defendBaseHeroId\":{dh},\"defend_base_hero_id\":{dh},\"defendBaseLevel\":{dl},\"defend_base_level\":{dl},\"defendHeroType\":\"{dtyp}\",\"defend_hero_type\":\"{dtyp}\",\"defendHp\":{dp},\"defend_hp\":{dp},\"defendName\":\"{dn}\",\"defend_name\":\"{dn}\",\"defendGuildName\":\"\",\"defend_guild_name\":\"\",\"defendGuildId\":0,\"defend_guild_id\":0,\"defenderBandit\":1,\"defender_bandit\":1,\"defendUserId\":0,\"defend_user_id\":0,\"npc\":1,\"pressAttack\":0,\"press_attack\":0,\"time\":{time},\"wid\":{wid},\"widName\":\"{wn}\",\"wid_name\":\"{wn}\",\"bandit\":0,\"armyid\":0,\"army_id\":0,\"join_id\":0,\"joinId\":0,\"relax\":0}}]"
        ));
    }
    format!("[{}]", rows.join(","))
}

// 战报详情原子体（ReportData.anlayeReport + ReportAnalyze.parseReportAtom）：
//   0e=initArmy(slot,heroId) 每阵位一原子（解析循环带 return，单原子只吃第一槽）
//   5p=warInit(slot,level,army) 卡片下方「X n级 兵力：m」标签——army 必须是
//      **本卡兵力**（旧实现 3 张攻方卡全发总兵 3000、3 张守方卡全发
//      garrison_hp，就是「卡片显示总兵」「3 卡 200 兵」的来源）
//   68=armyAfter(slot,战后兵力,本场伤兵) 逐卡
//   6p=wounded_soldier(slot,总伤兵) 逐卡总伤兵 = max_hp-战后兵力；
//      旧实现不发 6p，客户端 setHeroArmyInfo 把总伤兵初始化成 army，
//      于是「3000 兵打 200 兵显示总伤兵 3000」
//   6t=animationBattle(slot,普攻伤害累计,技能伤害,技能次数,治疗) 统计面板
//   3b=普通攻击(攻槽,守槽) 3d=损失兵力(槽,损失,剩余) 3j=胜利
//   02/08/09/0a/0b/0c/0d 会话/回合标记；动作码必须两位小写 36 进制
//   （36*3+11="3b"、36*3+13="3d"、36*3+19="3j"），参数只能是数字。
pub(crate) fn report_body(rec: &BattleRecord) -> String {
    // 新快照在战斗当刻已固化完整原子串（含技能、真实回合与胜负）。
    // 只有老快照（battles.txt 尚无第 8 列）才走下面的简化回放。
    if let Some(body) = &rec.report_body {
        return body.clone();
    }
    let mut s = String::new();
    // initArmy：每阵位一个独立原子，1-3 攻方、4-6 守方。
    for (i, c) in rec.atk.iter().enumerate().take(3) {
        if i > 0 {
            s.push('#');
        }
        s.push_str(&format!("0e{},{hero}", i + 1, hero = c.hero_id));
    }
    for (j, c) in rec.def.iter().enumerate().take(3) {
        s.push_str(&format!("#0e{},{hero}", 4 + j, hero = c.hero_id));
    }
    // warInit：每卡战前兵力（单卡，不是总兵）。
    for (i, c) in rec.atk.iter().enumerate().take(3) {
        s.push_str(&format!("#5p,{},{lv},{hp}", i + 1, lv = c.level, hp = c.hp_before));
    }
    for (j, c) in rec.def.iter().enumerate().take(3) {
        s.push_str(&format!("#5p,{},{lv},{hp}", 4 + j, lv = c.level, hp = c.hp_before));
    }
    s.push_str("#02#08");
    // 回合过程：每张守军卡一回合（损失=该卡战前兵力，剩余 0）。
    // 119(3b)/121(3d) 的 <H> 占位是**阵位号**（m_arrHeroName[slot]），
    // 不是 heroId——传 heroId 会取到 undefined，日志名字全空。
    // 6t 的伤害是赋值（setprop normal_kill）而不是累加，每回合送累计值。
    // 回合数 = 守军卡数，不能写死 3：1~2 张守军卡时第 5/6 阵位没有
    // initArmy 原子，m_arrHeroName[5]/[6] 是 undefined，客户端 getHeroName
    // 返回 undefined 名字，详情面板的回合行会显示成 undefined/空白。
    let n_atk = rec.atk.len().clamp(1, 3);
    let rounds = rec.def.len().clamp(1, 3);
    let mut acc = [0i32; 3];
    for r in 1..=rounds {
        let a_slot = ((r - 1) % n_atk) + 1;
        let d_slot = 3 + r;
        let lose = rec.def.get(r - 1).map(|c| c.hp_before).unwrap_or(0);
        acc[a_slot - 1] += lose;
        s.push_str(&format!(
            "#09,{r}#0a,{a}#3b,{a},{d}#6t,{a},{acc},0,0,0#3d,{d},{lose},0#0b,{a}#0c,{r}",
            a = a_slot,
            d = d_slot,
            acc = acc[a_slot - 1],
            lose = lose
        ));
    }
    // 战后逐卡：战后兵力 + 本场伤兵；再逐卡发总伤兵（统计面板逐卡读）。
    for (i, c) in rec.atk.iter().enumerate().take(3) {
        s.push_str(&format!("#68,{},{},{}", i + 1, c.hp_after, c.wounded));
    }
    for (j, c) in rec.def.iter().enumerate().take(3) {
        s.push_str(&format!("#68,{},{},{}", 4 + j, c.hp_after, c.wounded));
    }
    for (i, c) in rec.atk.iter().enumerate().take(3) {
        s.push_str(&format!("#6p,{},{}", i + 1, c.wounded_total));
    }
    for (j, c) in rec.def.iter().enumerate().take(3) {
        s.push_str(&format!("#6p,{},{}", 4 + j, c.wounded_total));
    }
    s.push_str("#0d#3j,0");
    s
}
