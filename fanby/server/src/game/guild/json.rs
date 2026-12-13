// JSON 回包（写类 cmd）：加入/退出/审批/捐献/公告/编组等

use crate::log::log_line;

use super::*;

// 对外：JSON 回包（写类 cmd）
// ---------------------------------------------------------------------------

pub fn json_reply(data_dir: &str, cmd: u32, text: &str, u: &UserView) -> String {
    let mut s = store(data_dir);
    let reply = match cmd {
        102 => {
            // UNION_CREATE [guildName, languageCode] -> [guildId]
            let raw = json_string_at(text, 0).unwrap_or_default();
            let name = raw.trim().to_string();
            if s.my_guild_id(u) > 0 {
                "[-1]".to_string() // 已在公会里，需先退出
            } else if name.chars().count() < 3 {
                "[-1]".to_string() // 公会名至少 3 字（langcn: 公会名称不能少于3个字）
            } else {
                let gid = s.guilds.iter().map(|g| g.id).max().unwrap_or(0) + 1;
                let member = GuildMember {
                    uid: u.user_id,
                    name: u.name.clone(),
                    position: 1,
                    donate: 0,
                    donate_weekly: 0,
                    power: u.power,
                    region: u.region,
                    country: "CN".into(),
                };
                s.guilds.push(Guild {
                    id: gid,
                    name: name.clone(),
                    leader_uid: u.user_id,
                    leader_name: u.name.clone(),
                    level: 1,
                    exp: 0,
                    notice: "点击输入公告内容".into(),
                    region: u.region,
                    power: u.power,
                    apply_state: true,
                    language: "zh".into(),
                    npc_city_count: 0,
                    members: vec![member],
                });
                s.my_guild.insert(u.account.clone(), gid);
                s.save();
                format!("[{gid}]")
            }
        }
        106 => {
            // UNION_APPLY [guildId]：只登记申请，等会长/副会长审批（104/105）。
            // 旧实现直接入会，导致「申请加入」按钮点完就变成员、列表里也没有申请状态。
            let gid = json_int_at(text, 0).unwrap_or(0) as i32;
            let my_gid = s.my_guild_id(u);
            if my_gid > 0 {
                log_line(&format!(
                    "[guild] {} apply #{gid} rejected: already in guild #{my_gid}",
                    u.account
                ));
                "[-1]".to_string()
            } else if let Some(g) = s.guilds.iter().find(|g| g.id == gid) {
                if !g.apply_state {
                    "[-1]".to_string()
                } else if g.members.len() as u32 >= union_people_max(g.level) {
                    "[-1]".to_string()
                } else if !s.applied(&u.account, gid) {
                    s.applies.push(Apply {
                        guild_id: gid,
                        account: u.account.clone(),
                        uid: u.user_id,
                        name: u.name.clone(),
                        power: u.power,
                        region: u.region,
                        time: now_secs(),
                    });
                    s.save();
                    log_line(&format!("[guild] {} applied to #{gid}", u.account));
                    format!("[{gid}]")
                } else {
                    format!("[{gid}]")
                }
            } else {
                "[-1]".to_string()
            }
        }
        107 => {
            // UNION_CANCEL_APPLY [guildId] -> [1]
            let gid = json_int_at(text, 0).unwrap_or(0) as i32;
            let before = s.applies.len();
            s.applies
                .retain(|a| !(a.account == u.account && a.guild_id == gid));
            if s.applies.len() != before {
                s.save();
            }
            "[1]".to_string()
        }
        105 => {
            // UNION_DEAL_APPLICATION [[uid...],[accept...]]：会长/副会长审批。
            // approve → 加入公会 + 移除申请；reject → 只移除申请。
            let gid = s.my_guild_id(u);
            let allowed = s
                .guilds
                .iter()
                .find(|g| g.id == gid)
                .and_then(|g| g.members.iter().find(|m| m.uid == u.user_id))
                .map(|m| crate::perm::roles::may_approve_join(m.position))
                .unwrap_or(false);
            if allowed {
                let uids = crate::logic::json_elem_at(text, 0)
                    .map(|t| parse_int_list(&t))
                    .unwrap_or_default();
                let decisions = crate::logic::json_elem_at(text, 1)
                    .map(|t| parse_int_list(&t))
                    .unwrap_or_default();
                for (i, uid) in uids.iter().enumerate() {
                    let accept = decisions.get(i).copied().unwrap_or(0) != 0;
                    let Some(pos) = s
                        .applies
                        .iter()
                        .position(|a| a.guild_id == gid && a.uid == *uid as u32)
                    else {
                        continue;
                    };
                    let apply = s.applies.remove(pos);
                    if accept {
                        if let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) {
                            if g.members.len() < 50
                                && !g.members.iter().any(|m| m.uid == apply.uid)
                            {
                                g.members.push(GuildMember {
                                    uid: apply.uid,
                                    name: apply.name.clone(),
                                    position: 0,
                                    donate: 0,
                                    donate_weekly: 0,
                                    power: apply.power,
                                    region: apply.region,
                                    country: "CN".into(),
                                });
                                s.my_guild.insert(apply.account.clone(), gid);
                            }
                        }
                        log_line(&format!(
                            "[guild] #{gid} accepted {} ({})",
                            apply.name, apply.account
                        ));
                    } else {
                        log_line(&format!(
                            "[guild] #{gid} rejected {} ({})",
                            apply.name, apply.account
                        ));
                    }
                }
                s.save();
                // 新成员入会：组内势力值排名可能变化，编号跟着重排。
                crate::game::guild::refresh_numbers(&s.data_dir, gid);
                "[1]".to_string()
            } else {
                "[-1]".to_string()
            }
        }
        120 => {
            // UNION_APPLY_DIRECTLY [guildId]：不走审批的直接加入（邀请/开放公会）。
            let gid = json_int_at(text, 0).unwrap_or(0) as i32;
            if let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) {
                if !g.members.iter().any(|m| m.uid == u.user_id)
                    && (g.members.len() as u32) < union_people_max(g.level)
                {
                    g.members.push(GuildMember {
                        uid: u.user_id,
                        name: u.name.clone(),
                        position: 0,
                        donate: 0,
                        donate_weekly: 0,
                        power: u.power,
                        region: u.region,
                        country: "CN".into(),
                    });
                }
                s.my_guild.insert(u.account.clone(), gid);
                s.applies.retain(|a| a.account != u.account);
                s.save();
                crate::game::guild::refresh_numbers(&s.data_dir, gid);
                format!("[{gid}]")
            } else {
                "[-1]".to_string()
            }
        }
        108 | 109 => {
            // UNION_DISSOLVE / UNION_QUIT -> [1]
            // 解散（108）只有会长能按，且真的删会；退会（109）人人可点、只退自己。
            if cmd == 108 {
                let pos = s.my_position(u);
                if !crate::perm::roles::may_dissolve_guild(pos) {
                    log_line(&format!(
                        "[guild] {} dissolve denied: position={pos}",
                        u.account
                    ));
                    return "[-1]".to_string();
                }
                let gid = s.my_guild_id(u);
                return match s.dissolve(gid) {
                    Some(uids) => {
                        log_line(&format!(
                            "[guild] {} dissolved guild #{gid}, members={}",
                            u.account,
                            uids.len()
                        ));
                        "[1]".to_string()
                    }
                    None => "[-1]".to_string(),
                };
            }
            let gid = s.my_guild_id(u);
            s.my_guild.remove(&u.account);
            s.applies.retain(|a| a.account != u.account);
            s.save();
            // 退会的人编号作废，剩下的人按新排名前移。
            crate::game::guild_number::clear(&s.data_dir, &[u.user_id]);
            if gid > 0 {
                crate::game::guild::refresh_numbers(&s.data_dir, gid);
            }
            "[1]".to_string()
        }
        101 => {
            // UNION_DONATE [isRebel, wood, stone, iron, food] -> [1]
            // 原版：捐的四种资源按 1:1 折成公会经验，经验满了自动升级
            // （阈值与人数上限取客户端 DB_union_level，经验条 % 的基数在同一张表）。
            // 旧实现写死 exp += 100、从不升级、也不推刷新，界面自然一动不动。
            let gid = s.my_guild_id(u);
            let wood = json_int_at(text, 1).unwrap_or(0).max(0);
            let stone = json_int_at(text, 2).unwrap_or(0).max(0);
            let iron = json_int_at(text, 3).unwrap_or(0).max(0);
            let food = json_int_at(text, 4).unwrap_or(0).max(0);
            let gain: u32 = (wood + stone + iron + food) as u32;
            if gid <= 0 || gain == 0 {
                "[-1]".to_string()
            } else {
                if let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) {
                    let (level, exp) = union_add_exp(g.level, g.exp, gain);
                    g.level = level;
                    g.exp = exp;
                    if let Some(m) = g.members.iter_mut().find(|m| m.uid == u.user_id) {
                        m.donate += gain;
                        m.donate_weekly += gain;
                    }
                    s.save();
                    log_line(&format!(
                        "[guild] #{gid} donate {} +{} exp -> lv={} exp={}",
                        u.name, gain, level, exp
                    ));
                }
                "[1]".to_string()
            }
        }
        128 => {
            // UNION_EDIT_NOTICE [notice] -> [1]
            // 改公告是管理动作：普通成员能改等于任何人都能替公会发话。
            if !crate::perm::roles::may_manage_guild(s.my_position(u)) {
                log_line(&format!(
                    "[guild] {} edit notice denied: position={}",
                    u.account,
                    s.my_position(u)
                ));
                return "[-1]".to_string();
            }
            let notice = json_string_at(text, 0).unwrap_or_default();
            let gid = s.my_guild_id(u);
            if let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) {
                g.notice = notice;
                s.save();
            }
            "[1]".to_string()
        }
        180 => {
            // UNION_LOG_GET [start, count] -> JSON 日志数组
            "[]".to_string()
        }
        114 => {
            // UNION_SWITCH_APPLY_STATE：会长/副会长开/关「允许申请」。
            let gid = s.my_guild_id(u);
            let allowed = s
                .guilds
                .iter()
                .find(|g| g.id == gid)
                .and_then(|g| g.members.iter().find(|m| m.uid == u.user_id))
                .map(|m| crate::perm::roles::may_approve_join(m.position))
                .unwrap_or(false);
            if allowed {
                if let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) {
                    g.apply_state = !g.apply_state;
                }
                s.save();
                "[1]".to_string()
            } else {
                "[-1]".to_string()
            }
        }
        110 => {
            // UNION_OFFICIAL_LIST -> 5 个官职槽（客户端直接渲染 uid/名字）
            let gid = s.my_guild_id(u);
            let mut rows = Vec::new();
            for pos in 1..=5u32 {
                let m = s
                    .guilds
                    .iter()
                    .find(|g| g.id == gid)
                    .and_then(|g| g.members.iter().find(|m| m.position == pos));
                let (uid, name) = m.map(|m| (m.uid, m.name.clone())).unwrap_or((0, String::new()));
                rows.push(format!("[{pos},0,{uid},\"{}\",0,0]", esc(&name)));
            }
            format!("[{}]", rows.join(","))
        }
        632 => {
            // UNION_RELATIONSHIP_UNION_INFO -> 关系涉及的公会对象数组
            let gid = s.my_guild_id(u);
            let rel = s.relations.get(&gid).cloned().unwrap_or_default();
            let mut out = Vec::new();
            for r in rel {
                if let Some(g) = s.guilds.iter().find(|g| g.id == r.target) {
                    out.push(format!(
                        "{{\"union_id\":{},\"name\":\"{}\",\"level\":{},\"region\":{},\"total_member\":{},\"power\":{}}}",
                        g.id,
                        esc(&g.name),
                        g.level,
                        g.region,
                        g.members.len(),
                        g.power
                    ));
                }
            }
            format!("[{}]", out.join(","))
        }
        122 => {
            // UNION_APPOINT_OFFICIAL [uid, official_id, arg2]
            let uid = json_int_at(text, 0).unwrap_or(0) as u32;
            let pos = json_int_at(text, 1).unwrap_or(0).clamp(0, 5) as u32;
            let gid = s.my_guild_id(u);
            let allowed = s
                .guilds
                .iter()
                .find(|g| g.id == gid)
                .and_then(|g| g.members.iter().find(|m| m.uid == u.user_id))
                .map(|m| crate::perm::roles::may_approve_join(m.position))
                .unwrap_or(false);
            if allowed && pos > 0 {
                if let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) {
                    if pos == 1 {
                        for m in g.members.iter_mut() {
                            if m.position == 1 && m.uid != uid {
                                m.position = 0;
                            }
                        }
                    }
                    if let Some(m) = g.members.iter_mut().find(|m| m.uid == uid) {
                        m.position = pos;
                        if pos == 1 {
                            g.leader_uid = m.uid;
                            g.leader_name = m.name.clone();
                        }
                    }
                    s.save();
                }
                "[1]".to_string()
            } else {
                "[-1]".to_string()
            }
        }
        123 | 124 => {
            // 撤职 / 放弃官职
            // 撤别人（123）要会长/副会长；放弃自己的官职（124）随时可以。
            if cmd == 123 && !crate::perm::roles::may_manage_guild(s.my_position(u)) {
                log_line(&format!(
                    "[guild] {} dismiss denied: position={}",
                    u.account,
                    s.my_position(u)
                ));
                return "[-1]".to_string();
            }
            let uid = if cmd == 124 {
                u.user_id
            } else {
                json_int_at(text, 0).unwrap_or(0) as u32
            };
            let gid = s.my_guild_id(u);
            if let Some(g) = s.guilds.iter_mut().find(|g| g.id == gid) {
                if let Some(m) = g.members.iter_mut().find(|m| m.uid == uid) {
                    if m.position != 1 {
                        m.position = 0;
                    }
                }
                s.save();
            }
            "[1]".to_string()
        }
        631 => {
            // UNION_RELATIONSHIP_CHANGE [target_union_id, kind(0/1/2)]
            let target = json_int_at(text, 0).unwrap_or(0) as i32;
            let kind = json_int_at(text, 1).unwrap_or(0).clamp(0, 2) as u8;
            let gid = s.my_guild_id(u);
            let allowed = s
                .guilds
                .iter()
                .find(|g| g.id == gid)
                .and_then(|g| g.members.iter().find(|m| m.uid == u.user_id))
                .map(|m| crate::perm::roles::may_approve_join(m.position))
                .unwrap_or(false);
            if !allowed || target <= 0 || target == gid {
                "[-1]".to_string()
            } else {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let list = s.relations.entry(gid).or_default();
                let cooling = list
                    .iter()
                    .find(|r| r.target == target)
                    .map(|r| now < r.set_at + 600)
                    .unwrap_or(false);
                let capped = kind > 0
                    && list.iter().filter(|r| r.kind == kind).count() >= 5
                    && !list.iter().any(|r| r.target == target && r.kind == kind);
                if cooling || capped {
                    "[-1]".to_string()
                } else if kind == 0 {
                    list.retain(|r| r.target != target);
                    s.save();
                    "[1]".to_string()
                } else if let Some(old) = list.iter_mut().find(|r| r.target == target) {
                    old.kind = kind;
                    old.set_at = now;
                    s.save();
                    "[1]".to_string()
                } else {
                    list.push(Relation { target, kind, set_at: now });
                    s.save();
                    "[1]".to_string()
                }
            }
        }
        // 公会编组（139..148）。协议按客户端 GuildUtil 反汇编：
        //   139 [组名, 成员数组]  140 [组id]  141 [uid, 组id, 0]  142 []（列表）
        //   143 []（成员归属）  144 [组id, uid]（换组长）  145 [组id, 新名]
        //   146 [组id, uid]（拖入）  147 [uid]（查所在组名）
        // 148 是 pb 命令（UNION_BRIEF_MEMBER_LIST），在 pb_reply 里处理。
        139 => {
            let gid = s.my_guild_id(u);
            // 编组是管理动作（原来任何成员都能建/删/调人/改名）。
            if !crate::perm::roles::may_manage_guild(s.my_position(u)) {
                log_line(&format!(
                    "[guild] {} group cmd={cmd} denied: position={}",
                    u.account,
                    s.my_position(u)
                ));
                return "[-1]".to_string();
            }
            let name = json_string_at(text, 0).unwrap_or_default();
            let members: Vec<u32> = json_array_ints(&text, 1);
            if gid <= 0 {
                "[-1]".to_string()
            } else {
                match crate::game::guild_group::create(
                    &s.data_dir,
                    gid,
                    &name,
                    u.user_id,
                    &members,
                    now_secs(),
                ) {
                    Some(_) => {
                        crate::game::guild::refresh_numbers(&s.data_dir, gid);
                        "[1]".to_string()
                    }
                    None => "[-1]".to_string(),
                }
            }
        }
        140 => {
            let gid = s.my_guild_id(u);
            // 编组是管理动作（原来任何成员都能建/删/调人/改名）。
            if !crate::perm::roles::may_manage_guild(s.my_position(u)) {
                log_line(&format!(
                    "[guild] {} group cmd={cmd} denied: position={}",
                    u.account,
                    s.my_position(u)
                ));
                return "[-1]".to_string();
            }
            let id = json_int_at(text, 0).unwrap_or(0) as i32;
            let ok = if gid > 0 {
                crate::game::guild_group::destroy(&s.data_dir, gid, id)
            } else {
                false
            };
            if ok {
                crate::game::guild::refresh_numbers(&s.data_dir, gid);
                "[1]".to_string()
            } else {
                "[-1]".to_string()
            }
        }
        141 => {
            let gid = s.my_guild_id(u);
            // 编组是管理动作（原来任何成员都能建/删/调人/改名）。
            if !crate::perm::roles::may_manage_guild(s.my_position(u)) {
                log_line(&format!(
                    "[guild] {} group cmd={cmd} denied: position={}",
                    u.account,
                    s.my_position(u)
                ));
                return "[-1]".to_string();
            }
            let uid = json_int_at(text, 0).unwrap_or(0) as u32;
            let group = json_int_at(text, 1).unwrap_or(0) as i32;
            if uid == 0 || gid <= 0 {
                "[-1]".to_string()
            } else if group > 0 {
                crate::game::guild_group::remove_member(&s.data_dir, gid, uid);
                let ok = crate::game::guild_group::add_member(&s.data_dir, gid, group, uid);
                crate::game::guild::refresh_numbers(&s.data_dir, gid);
                if ok {
                    "[1]".to_string()
                } else {
                    "[-1]".to_string()
                }
            } else {
                crate::game::guild_group::remove_member(&s.data_dir, gid, uid);
                crate::game::guild::refresh_numbers(&s.data_dir, gid);
                "[1]".to_string()
            }
        }
        142 => crate::game::guild::group_list_json(&s.data_dir, s.my_guild_id(u)),
        143 => crate::game::guild::group_brief_json(&s.data_dir, s.my_guild_id(u)),
        144 => {
            // UNION_CHANGE_GROUP_LEADER [组id, uid]：换组长。客户端这个按钮同时是
            // 「把人拉进分组」的唯一入口（分组设置里只有任命/解任/解散），所以不在
            // 组里的成员要先移出原组再拉进来，否则原版只给已在组内的人换组长，
            // 从界面看就是「无法分配成员」。
            let gid = s.my_guild_id(u);
            let id = json_int_at(text, 0).unwrap_or(0) as i32;
            let uid = json_int_at(text, 1).unwrap_or(0) as u32;
            let ok = if gid > 0 && uid > 0 {
                crate::game::guild_group::remove_member(&s.data_dir, gid, uid);
                crate::game::guild_group::add_member(&s.data_dir, gid, id, uid);
                crate::game::guild_group::set_leader(&s.data_dir, gid, id, uid)
            } else {
                false
            };
            if ok {
                crate::game::guild::refresh_numbers(&s.data_dir, gid);
                "[1]".to_string()
            } else {
                "[-1]".to_string()
            }
        }
        145 => {
            let gid = s.my_guild_id(u);
            // 编组是管理动作（原来任何成员都能建/删/调人/改名）。
            if !crate::perm::roles::may_manage_guild(s.my_position(u)) {
                log_line(&format!(
                    "[guild] {} group cmd={cmd} denied: position={}",
                    u.account,
                    s.my_position(u)
                ));
                return "[-1]".to_string();
            }
            let id = json_int_at(text, 0).unwrap_or(0) as i32;
            let name = json_string_at(text, 1).unwrap_or_default();
            if crate::game::guild_group::rename(&s.data_dir, gid, id, &name) {
                // 组名变了，前缀也变，编号必须重排。
                crate::game::guild::refresh_numbers(&s.data_dir, gid);
                "[1]".to_string()
            } else {
                "[-1]".to_string()
            }
        }
        146 => {
            let gid = s.my_guild_id(u);
            let id = json_int_at(text, 0).unwrap_or(0) as i32;
            let uid = json_int_at(text, 1).unwrap_or(0) as u32;
            crate::game::guild_group::remove_member(&s.data_dir, gid, uid);
            let ok = crate::game::guild_group::add_member(&s.data_dir, gid, id, uid);
            crate::game::guild::refresh_numbers(&s.data_dir, gid);
            if ok {
                "[1]".to_string()
            } else {
                "[-1]".to_string()
            }
        }
        147 => {
            let uid = json_int_at(text, 0).unwrap_or(u.user_id as i64) as u32;
            let gid = s.my_guild_id(u);
            let name = crate::game::guild_group::group_of(&s.data_dir, gid, uid)
                .map(|g| g.name)
                .unwrap_or_default();
            format!("[{}]", esc(&name))
        }
        // 其余公会操作：假服没有真实审核/编组/城池，统一回成功让确认框关掉，
        // 不再落进默认 {"result":0} 让客户端弹「操作失败」。
        113 | 116 | 117 | 129 => {
            "[1]".to_string() // 105/107（撤销邀请/踢人）已在上面单独实现
        }
        126 => "[0]".to_string(), // UNION_GET_REBEL_VALUE
        125 | 135 => "[]".to_string(), // 邀请列表 / 公会城池
        _ => String::new(),
    };
    drop(s);
    reply
}

// ---------------------------------------------------------------------------
