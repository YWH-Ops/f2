// 武将/技能系统命令处理（被 logic.rs 的 match 兜底分支调用）。
//
// 返回 Some((reply_json, need_refresh)) 表示已处理；None 表示交给 replies_for。
// 所有指令先更新 UserCtx 状态并 save，再通过 refresh_attr 让 90005 推送
// AttrHero / AttrUserSkill / AttrUserRes（增删行走 remove_heroes/remove_skills
// -> AttrRemove）。
use crate::load::config::Config;
use crate::load::tables::GameData;
use crate::logic::{Hero, UserCtx, UserSkill, json_int_at};

// 解析 hero.skill 里的 [skillId, level] 条目（wire 格式 "200001,1;200002,2;"）。
pub(crate) fn hero_skill_pairs(h: &Hero) -> Vec<(i32, i32)> {
    h.skill
        .split(';')
        .filter(|s| !s.trim().is_empty())
        .filter_map(|p| {
            let mut it = p.split(',');
            let id = it.next()?.trim().parse().ok()?;
            let lv = it.next().and_then(|x| x.trim().parse().ok()).unwrap_or(1);
            Some((id, lv))
        })
        .collect()
}

pub(crate) fn join_skill_pairs(pairs: &[(i32, i32)]) -> String {
    if pairs.is_empty() {
        String::new()
    } else {
        pairs.iter().map(|(id, lv)| format!("{id},{lv};")).collect()
    }
}

// [a, b, c] 形态参数（回调里的英雄 uid 数组）。
fn parse_int_array(s: &str, idx: usize) -> Vec<i32> {
    let Some(elem) = crate::logic::json_elem_at(s, idx) else {
        return Vec::new();
    };
    let body = elem.trim().trim_start_matches('[').trim_end_matches(']');
    body.split(',').filter_map(|p| p.trim().parse().ok()).collect()
}

fn result(ok: bool) -> String {
    format!("{{\"result\":{}}}", if ok { 1 } else { 0 })
}

// cmd 82 的第二个参数是 JSON 布尔 true/false，不是数字。json_int_at 在
// 字面量解析失败时会兜底取文本里第一个整数（正好是 heroUid），再被
// clamp(0,1) 变成 1 —— 于是无论客户端发 true 还是 false，lockState 都被
// 写成 1，保护状态永远切不动（实机表现为勾选按钮点击无反应）。
// 这里只认字面量，不走兜底。
fn json_flag_at(s: &str, idx: usize) -> i32 {
    match crate::logic::json_elem_at(s, idx) {
        Some(e) => match e.trim() {
            "true" | "1" => 1,
            "false" | "0" | "null" => 0,
            other => other.parse::<i32>().unwrap_or(0).clamp(0, 1),
        },
        None => 0,
    }
}

// cmd 83 / 73 进阶、觉醒共用的材料消耗逻辑：材料 uid 从武将列表移除并
// 记入 remove_heroes（下一次 90005 会带 AttrHero AttrRemove）。
fn consume_materials(user: &mut UserCtx, mats: &[i32]) {
    for m in mats {
        if let Some(pos) = user.heroes.iter().position(|x| x.uid == *m) {
            let h = user.heroes.remove(pos);
            user.remove_heroes.push(h.uid);
        }
    }
    user.deploys.retain(|(_, hu)| !user.remove_heroes.contains(hu));
}

// 客户端 SkillOpHeroList.checkIsAbleUsedAsMaterial 把「已上阵 (armyId!=0)」
// 和「已保护 (lockState!=0)」的卡排除在材料列表之外：这两个标记的语义是
// 「别把这张卡吃掉」，不是「这张卡不能自己养成」。服务端也做同样的兜底，
// 顺带去掉重复材料和主卡自己，防止异常请求把部队/被保护的卡静默删除。
fn usable_materials(user: &UserCtx, hero_uid: i32, mats: &[i32]) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::new();
    for m in mats {
        if *m == hero_uid || out.contains(m) {
            continue;
        }
        let exists = user
            .heroes
            .iter()
            .any(|h| h.uid == *m && h.lock_state == 0);
        let deployed = user.deploys.iter().any(|(_, hu)| hu == m);
        if exists && !deployed {
            out.push(*m);
        }
    }
    out
}

pub(crate) fn hero_skill_cmd(
    user: &mut UserCtx,
    cmd_id: u32,
    text: &str,
    cfg: &Config,
) -> Option<(String, bool)> {
    let mut handled = true;
    let reply = match cmd_id {
        // HERO_CONFIG_POINTS json=[heroUid, atkPts, defPts, intelPts, spdPts]
        // 客户端把四项加点应用进 attackAdd/defenceAdd/intelAdd/speedAdd 并扣
        // pointLeft；服务端校验总加点 <= pointLeft。
        80 => {
            let hero_uid = json_int_at(text, 0).unwrap_or(0) as i32;
            let pts: [i32; 4] = [1, 2, 3, 4]
                .map(|i| json_int_at(text, i).unwrap_or(0).max(0) as i32);
            let total: i32 = pts.iter().sum();
            let mut ok = false;
            if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == hero_uid) {
                if total <= h.point_left {
                    h.attack_add += pts[0];
                    h.defence_add += pts[1];
                    h.intel_add += pts[2];
                    h.speed_add += pts[3];
                    h.point_left -= total;
                    ok = true;
                }
            }
            if ok {
                user.save(&cfg.data_dir);
            }
            result(ok)
        }
        // HERO_CLEAN_POINTS json=[heroUid] —— 洗点，返还四项加点。
        81 => {
            let hero_uid = json_int_at(text, 0).unwrap_or(0) as i32;
            let mut ok = false;
            if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == hero_uid) {
                let back = h.attack_add + h.defence_add + h.intel_add + h.speed_add;
                h.attack_add = 0;
                h.defence_add = 0;
                h.intel_add = 0;
                h.speed_add = 0;
                h.point_left += back;
                ok = true;
            }
            if ok {
                user.save(&cfg.data_dir);
            }
            result(ok)
        }
        // HERO_SWITCH_LOCK_STATE json=[heroUid, bool]
        // 客户端 HeroDetailInfoPanel 在 ENDED 里发 !chkSelect.isSelected()，
        // 即请求的目标状态；true=上锁(1)，false=解锁(0)。
        82 => {
            let hero_uid = json_int_at(text, 0).unwrap_or(0) as i32;
            let lock_state = json_flag_at(text, 1);
            let mut ok = false;
            if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == hero_uid) {
                h.lock_state = lock_state;
                ok = true;
            }
            if ok {
                user.save(&cfg.data_dir);
            }
            result(ok)
        }
        // HERO_ADVANCE json=[heroUid, [materialHeroUid, ...]]
        // 客户端进阶面板一次可拖入多张材料卡（多选只弹 2084 提示，
        // 确认后仍会把整张 matHeroUidList 发过来）。旧实现无论几张都
        // 只 +1 星，却把全部材料删掉，多出的卡直接蒸发，实机上就是
        // 「只亮一个红星、其余卡白费」。现在每张被消耗的材料换 1 颗星
        // + 10 点属性点；满 10 星时多出的材料不消耗，下一次 90005 会把
        // 这些 AttrHero 行推回列表。
        //
        // 主卡不做 lockState / 上阵校验：客户端里这两个标记只用于
        // checkIsAbleUsedAsMaterial（能不能被当材料），从没用于禁止卡片
        // 自己进阶。旧实现用 `h.lock_state == 0` 查主卡，导致被保护的
        // 主力卡（往往是上阵的）进阶一律 result:0，实机表现就是
        // 「上阵的卡要先撤下来才能进阶」。
        83 => {
            let hero_uid = json_int_at(text, 0).unwrap_or(0) as i32;
            let mats = parse_int_array(text, 1);
            let usable = usable_materials(user, hero_uid, &mats);
            let mut ok = false;
            if !usable.is_empty() {
                let room = user
                    .heroes
                    .iter()
                    .find(|h| h.uid == hero_uid)
                    .map(|h| (10 - h.advance).max(0) as usize)
                    .unwrap_or(0);
                let used = usable.len().min(room);
                if used > 0 {
                    if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == hero_uid) {
                        h.advance += used as i32;
                        h.point_left += 10 * used as i32;
                        ok = true;
                    }
                    if ok {
                        consume_materials(user, &usable[..used]);
                    }
                }
            }
            if ok {
                user.save(&cfg.data_dir);
            }
            result(ok)
        }
        // HERO_TYPE_UNLOCK / HERO_TYPE_CHANGE json=[heroUid, heroType]
        611 | 612 => {
            let hero_uid = json_int_at(text, 0).unwrap_or(0) as i32;
            let hero_type = json_int_at(text, 1).unwrap_or(0) as i32;
            let mut ok = false;
            if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == hero_uid) {
                h.hero_type = hero_type;
                ok = true;
            }
            if ok {
                user.save(&cfg.data_dir);
            }
            result(ok)
        }
        // SKILL_REINFORCE json=[heroUid, skillId] —— 强化（升级）已学技能。
        // 花费 = DB_skill_level[quality*100+nextLevel].exp（与客户端
        // requestStrengthHeroSkill 的本地校验一致）。
        70 => {
            let hero_uid = json_int_at(text, 0).unwrap_or(0) as i32;
            let skill_id = json_int_at(text, 1).unwrap_or(0) as i32;
            let gd = GameData::get();
            let mut ok = false;
            if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == hero_uid) {
                let pairs = hero_skill_pairs(h);
                if let Some((_, lv)) = pairs.iter().find(|(id, _)| *id == skill_id) {
                    let lv = *lv;
                    if lv < gd.max_level(skill_id) {
                        let cost = gd.strengthen_cost(skill_id, lv + 1);
                        if cost <= user.skill_value {
                            user.skill_value -= cost;
                            let np: Vec<(i32, i32)> = pairs
                                .iter()
                                .map(|(id, l)| if *id == skill_id { (*id, l + 1) } else { (*id, *l) })
                                .collect();
                            h.skill = join_skill_pairs(&np);
                            ok = true;
                        }
                    }
                }
            }
            if ok {
                user.save(&cfg.data_dir);
            }
            result(ok)
        }
        // SKILL_LEARN json=[heroUid, skillId, slotIndex(1-based)]
        // 学习：需要已研究（progress>=100）且 researchNum-learedNum>0；
        // 写入 hero.skill 对应槽位（中间空槽填 0,0）。
        71 => {
            let hero_uid = json_int_at(text, 0).unwrap_or(0) as i32;
            let skill_id = json_int_at(text, 1).unwrap_or(0) as i32;
            let index = json_int_at(text, 2).unwrap_or(0) as i32;
            let mut ok = false;
            if let Some(s) = user.skills.iter_mut().find(|s| s.skill_id == skill_id) {
                if s.progress >= 100 && s.leared_num < s.research_num && (1..=10).contains(&index) {
                    let mut learned = true;
                    if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == hero_uid) {
                        let mut pairs = hero_skill_pairs(h);
                        if pairs.iter().any(|(id, _)| *id == skill_id) {
                            learned = false;
                        } else {
                            let idx = (index - 1) as usize;
                            while pairs.len() < idx {
                                pairs.push((0, 0));
                            }
                            if idx == pairs.len() {
                                pairs.push((skill_id, 1));
                            } else {
                                pairs[idx] = (skill_id, 1);
                            }
                            h.skill = join_skill_pairs(&pairs);
                        }
                    }
                    if learned {
                        s.leared_num += 1;
                        ok = true;
                    }
                }
            }
            if ok {
                user.save(&cfg.data_dir);
            }
            result(ok)
        }
        // SKILL_FORGET json=[heroUid, skillId] —— 遗忘技能。
        // 返还 = total_exp(quality*100+level) * SKILL_VALUE_RETURN_RATIO(5) / 100。
        72 => {
            let hero_uid = json_int_at(text, 0).unwrap_or(0) as i32;
            let skill_id = json_int_at(text, 1).unwrap_or(0) as i32;
            let gd = GameData::get();
            let mut ok = false;
            if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == hero_uid) {
                let pairs = hero_skill_pairs(h);
                if let Some((_, lv)) = pairs.iter().find(|(id, _)| *id == skill_id) {
                    let refund = gd.total_exp(skill_id, *lv) * 5 / 100;
                    let rest: Vec<(i32, i32)> =
                        pairs.into_iter().filter(|(id, _)| *id != skill_id).collect();
                    h.skill = join_skill_pairs(&rest);
                    if let Some(s) = user.skills.iter_mut().find(|s| s.skill_id == skill_id) {
                        s.leared_num = (s.leared_num - 1).max(0);
                    }
                    user.skill_value += refund;
                    ok = true;
                }
            }
            if ok {
                user.save(&cfg.data_dir);
            }
            result(ok)
        }
        // SKILL_AWAKE json=[heroUid, [materialHeroUid, ...]]
        // 觉醒：awakeState=1，消耗材料武将。材料同样套用
        // usable_materials 兜底，避免把上阵/被保护的卡当材料吃掉。
        73 => {
            let hero_uid = json_int_at(text, 0).unwrap_or(0) as i32;
            let mats = parse_int_array(text, 1);
            let usable = usable_materials(user, hero_uid, &mats);
            let mut ok = false;
            if !usable.is_empty() {
                if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == hero_uid) {
                    if h.awake_state == 0 {
                        h.awake_state = 1;
                        ok = true;
                    }
                }
                if ok {
                    consume_materials(user, &usable);
                }
            }
            if ok {
                user.save(&cfg.data_dir);
            }
            result(ok)
        }
        // SKILL_TRANSFORM json=[heroUidList, arg1] —— 技能经验转换：
        // 列表中武将的全部技能转换为技能经验
        // （total_exp * SKILL_VALUE_TRANSFORM_RATIO(2) / 100），清空其技能。
        74 => {
            let uids = parse_int_array(text, 0);
            let gd = GameData::get();
            let mut gain = 0;
            let mut touched: Vec<i32> = Vec::new();
            for uid in &uids {
                if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == *uid) {
                    let pairs = hero_skill_pairs(h);
                    for (id, lv) in &pairs {
                        gain += gd.total_exp(*id, *lv) * 2 / 100;
                        touched.push(*id);
                    }
                    h.skill = String::new();
                }
            }
            for id in touched {
                if let Some(s) = user.skills.iter_mut().find(|s| s.skill_id == id) {
                    s.leared_num = (s.leared_num - 1).max(0);
                }
            }
            user.skill_value += gain;
            user.save(&cfg.data_dir);
            result(true)
        }
        // SKILL_RESEARCH json=[arg0, skillId] —— 研究新技能：
        // 确保技能行存在、researchNum 至少达到 DB_skill_research.research_num。
        75 => {
            let skill_id = json_int_at(text, 1).unwrap_or(0) as i32;
            let gd = GameData::get();
            let mut ok = false;
            if let Some(s) = user.skills.iter_mut().find(|s| s.skill_id == skill_id) {
                s.progress = 100;
                let base = gd.research_num(skill_id).max(1);
                if s.research_num < base {
                    s.research_num = base;
                }
                ok = true;
            } else if skill_id > 0 {
                let skill_type = gd.skill(skill_id).map(|b| b.skill_type).unwrap_or(3);
                let uid = user.skills.iter().map(|s| s.uid).max().unwrap_or(0) + 1;
                user.skills.push(UserSkill {
                    uid,
                    skill_id,
                    research_num: gd.research_num(skill_id).max(1),
                    leared_num: 0,
                    progress: 100,
                    skill_type,
                });
                ok = true;
            }
            if ok {
                user.save(&cfg.data_dir);
            }
            result(ok)
        }
        // SKILL_IMPROVE json=[skillId, heroUidList] —— 研习：
        // 有效材料即完成一轮研习，researchNum+1（客户端 badge 需要
        // researchNum - learedNum 才有余量给后续学习）。
        76 => {
            let skill_id = json_int_at(text, 0).unwrap_or(0) as i32;
            let uids = parse_int_array(text, 1);
            let gd = GameData::get();
            let mut ok = false;
            let has_material = uids.iter().any(|uid| user.heroes.iter().any(|h| h.uid == *uid));
            if has_material {
                if let Some(s) = user.skills.iter_mut().find(|s| s.skill_id == skill_id) {
                    s.research_num += 1;
                    s.progress = 100;
                    ok = true;
                } else if skill_id > 0 {
                    let skill_type = gd.skill(skill_id).map(|b| b.skill_type).unwrap_or(3);
                    let uid = user.skills.iter().map(|s| s.uid).max().unwrap_or(0) + 1;
                    user.skills.push(UserSkill {
                        uid,
                        skill_id,
                        research_num: gd.research_num(skill_id).max(1) + 1,
                        leared_num: 0,
                        progress: 100,
                        skill_type,
                    });
                    ok = true;
                }
            }
            if ok {
                user.save(&cfg.data_dir);
            }
            result(ok)
        }
        // SKILL_REMOVE json=[skillId] —— 删除已研究技能（有武将使用时拒绝）。
        77 => {
            let skill_id = json_int_at(text, 0).unwrap_or(0) as i32;
            let mut ok = false;
            let used = user
                .heroes
                .iter()
                .any(|h| hero_skill_pairs(h).iter().any(|(id, _)| *id == skill_id));
            if !used {
                if let Some(pos) = user.skills.iter().position(|s| s.skill_id == skill_id) {
                    let s = user.skills.remove(pos);
                    user.remove_skills.push(s.uid);
                    ok = true;
                }
            }
            if ok {
                user.save(&cfg.data_dir);
            }
            result(ok)
        }
        _ => {
            handled = false;
            String::new()
        }
    };
    if handled {
        Some((reply, true))
    } else {
        None
    }
}
