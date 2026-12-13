// pb_user 与登录 JSON 包

use crate::log::log_line;
use crate::exec::pb;

use super::*;

pub(crate) fn pb_user(user: &UserCtx) -> pb::User {
let eff = user.city_effect();
// 兵营等级决定兵力上限加成（客户端 HeroUtil.getHeroMaxHpInCommonArmy）。
let bing_lv = user.build_level(30);
pb::User {
user_id: user.user_id as i32,
name: user.name.clone(),
level: user.level,
city_wid: user.city_wid(),
// 钻石余额：充值发货（HTTP transaction）会改它，顶栏 AttrUser.diamondCur 随之刷新。
diamond: user.diamond,
country: "CN".into(),
language: "zh".into(),
guide: user.guide,
lands: user.lands.len() as u32,
field_add: crate::game::land::field_add(&user.lands),
res: user.res,
deploys: user.deploys.clone(),
fort_deploys: user.fort_deploys.clone(),
army_max: eff.army_max,
army_pos_front: eff.army_pos_front,
power: user.forces_power(),
guild_id: user.guild_id,
guild_name: user_guild_name(user),
reg_time: user.born,
// 个人介绍：公会编组编号写在这里（AttrUser.introduction）。
introduction: crate::game::guild_number::intro_of(&user.data_dir, user.user_id),
heroes: user.heroes.iter().map(|h| {
let deployed = user.deploys.iter().any(|(_, hu)| *hu == h.uid)
    || user.fort_deploys.iter().any(|(_, _, hu)| *hu == h.uid);
let max_hp = hero_max_hp(h, bing_lv);
// 兵力来源：
//   未上阵            -> 0（详情显示 0/上限，未上阵的卡不该带兵）
//   hp_cur 已记录      -> 用它（征兵结算后就是满编）
//   上阵但还没征兵      -> 上限的 40%，这样「征兵」按钮才是可用的：
//                         HeroUtil.getArmyNeedConscript 只在 hp < 上限时
//                         才让部队面板出现征兵；写死成满兵就等于永远不能征兵。
let hp = if !deployed {
// 没上阵 = 没带兵（详情显示 0/上限，客户端据此让它可当素材）。
0
} else if user.conscripted {
// 老存档迁移用：整队视为满编。
max_hp
} else {
// 上阵武将：基础兵力起步（1 级 100），且**永不低于基础兵力**。
// 旧实现写 `上限*2/5`，1 级上限 100 时算出 40 —— 玩家看到的就是
// 「1 级武将只有 40 兵」，还会被客户端当成「不满编」反复提示征兵。
hero_eff_hp(h, max_hp)
};
pb::Hero {
uid: h.uid,
hero_id: h.hero_id,
level: h.level,
advance: h.advance,
hero_type: h.hero_type,
skill: h.skill.clone(),
attack_add: h.attack_add,
defence_add: h.defence_add,
destroy_add: h.destroy_add,
intel_add: h.intel_add,
speed_add: h.speed_add,
point_left: h.point_left,
awake_state: h.awake_state,
lock_state: h.lock_state,
hp,
state: h.state,
// 伤兵数直接由「上限 - 当前」派生，别读存档里的旧值：
// 老档里 1 级武将存着 wounded=60（当时上限 100、hp 40），
// 现在 hp 被抬到 100 后若不重算，详情页会同时显示「100 兵 / 60 伤兵」。
wounded: if hp > 0 { (max_hp - hp).max(0) } else { 0 },
// 征兵中：把「本次补多少」和到点时间一起下发，部队面板兵力条才会显示
// `40+252` 并画出征兵进度；否则恒为 0，看起来像点击没生效。
hp_adding: if h.state == 1 { h.recruit_add.max(0) } else { 0 },
hp_end: if h.state == 1 { h.recruit_end } else { 0 },
hurt_end: h.hurt_end,
energy: h.energy,
energy_time: h.energy_time,
exp: h.exp,
}
}).collect(),
skill_value: user.skill_value,
skills: user.skills.iter().map(|s| pb::UserSkill {
uid: s.uid,
skill_id: s.skill_id,
research_num: s.research_num,
leared_num: s.leared_num,
progress: s.progress,
skill_type: s.skill_type,
}).collect(),
}
}

// The client expects Msg.Login through the pb callback channel. regionState
// false aborts world entry (login flow continues with create-character), true
// makes LoginGUI.onLoginComplete enter the world.
pub(crate) fn login_json_cmd(cmd_id: u32, cfg: &Config, user: &UserCtx) -> Packet {
    let attr = pb::player_attr(&pb_user(user));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as u32).unwrap_or(0);
    let login = pb::msg_login(user.user_id, now, user.has_char, Some(&attr));
    let pb = pb::snappy_compress(&login);
    let payload = if user.has_char {
        game_info_json(user)
    } else {
        region_list_json(cfg)
    };
    let kind = if user.has_char { user.region } else { 0 };
    let json = format!(
        "[1,[{uid},\"localsid-{uid}\",0,{now}],{kind},{payload}]",
        uid = user.user_id
    );
    log_line(&format!(
        "[user {}] -> GCJsonCmd cmd={} pb={} bytes (Msg.Login {} raw, snappy, regionState={})",
        user.user_id,
        cmd_id,
        pb.len(),
        login.len(),
        user.has_char
    ));
    if std::env::var_os("MOCK_DEBUG_LOGIN").is_some() {
        log_line(&format!("[user {}] login payload {}", user.user_id, payload));
    }
    let gc = JsonCmd { cmd_id, json: json.into_bytes(), pb };
    Packet::new(wire::GC_JSON_CMD, wire::encode_gc_json(&gc))
}
