// Minimal proto2 encoder for the handful of Msg.* messages we answer with.

pub fn varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
}

fn tag(out: &mut Vec<u8>, field: u32, wire: u8) {
    varint(out, ((field as u64) << 3) | wire as u64);
}

pub fn uint32(out: &mut Vec<u8>, field: u32, v: u32) {
    tag(out, field, 0);
    varint(out, v as u64);
}

pub fn bool(out: &mut Vec<u8>, field: u32, v: bool) {
    tag(out, field, 0);
    varint(out, if v { 1 } else { 0 });
}

pub fn string(out: &mut Vec<u8>, field: u32, s: &str) {
    bytes(out, field, s.as_bytes());
}

pub fn bytes(out: &mut Vec<u8>, field: u32, b: &[u8]) {
    tag(out, field, 2);
    varint(out, b.len() as u64);
    out.extend_from_slice(b);
}

pub fn message(out: &mut Vec<u8>, field: u32, f: impl FnOnce(&mut Vec<u8>)) {
    let mut nested = Vec::new();
    f(&mut nested);
    bytes(out, field, &nested);
}

pub fn msg_login(user_guid: u32, server_time: u32, region_state: bool, player_attr: Option<&[u8]>) -> Vec<u8> {
    let mut out = Vec::new();
    uint32(&mut out, 1, user_guid);
    uint32(&mut out, 2, server_time);
    if let Some(attr) = player_attr {
        bytes(&mut out, 3, attr);
    }
    bool(&mut out, 4, region_state);
    out
}

pub fn msg_create(result: bool, player_attr: Option<&[u8]>) -> Vec<u8> {
    let mut out = Vec::new();
    bool(&mut out, 1, result);
    if let Some(attr) = player_attr {
        bytes(&mut out, 2, attr);
    }
    out
}

// PlayerAttr { AttrUserList attrUserList = 3, AttrUserResList attrUserResList = 4 }
// AttrUserList { repeated AttrUser attrUsers = 1 }
// AttrUser carries the identity/city fields the client reads first.

// owned heroes; grows via cmd 301 (recruit), so the roster only contains what
// was actually drawn.
#[derive(Clone)]
pub struct Hero {
    pub uid: i32,
    pub hero_id: i32,
    pub level: i32,
    pub advance: i32,
    pub hero_type: i32,
    // "200001,1;200002,2;" — HeroUtil.getHeroSkillListFromHeroInfo parses it
    // with StringUtil.AnalyzeMsg into [skillId, level] pairs.
    pub skill: String,
    // 配置加点（cmd 80）：累计加到各项属性上的点数
    pub attack_add: i32,
    pub defence_add: i32,
    pub destroy_add: i32,
    pub intel_add: i32,
    pub speed_add: i32,
    pub point_left: i32,
    pub awake_state: i32,
    pub lock_state: i32,
    // AttrHero.heroHp（当前兵力）。未上阵必须为 0；上阵后才有兵，
    // 征兵补满。绝不能随等级自动放大成「满兵」。
    pub hp: i32,
    // AttrHero.state：CommonData.cardState = { normal:0, recruit:1, lock:3 }。
    // 1 = 征兵中 —— HeroUtil.getArmyConscriptState 只认这个值来决定部队面板
    // 显示「征兵」还是「征兵中」，所以征兵期间必须真的把它置 1。
    pub state: i32,
    // AttrHero.woundedSoldier（伤兵数）：征兵后归零。
    pub wounded: i32,
    // AttrHero.hpAdding / hpEndTime：征兵中「本次要补多少兵」和到点时间。
    // 部队面板的兵力条显示 `hp +N`（40+252）就是读的 hpAdding，
    // 写 0 会变成「40+0」，看起来像没征到兵。
    pub hp_adding: i32,
    pub hp_end: u32,
    // AttrHero.hurtEndTime（field 20）：重伤到期时间。
    // 客户端 HeroUtil.getHeroStateInArmy 只判 `!= 0` 就返回
    // heroStateDefine.hurted(10)，卡片状态位画成红色「重伤」——
    // 所以打仗受伤后必须下发非 0 值，到点由服务端清零。
    pub hurt_end: u32,
    // AttrHero.energy（field 10）：卡牌体力，单位「万分之一体力」，
    // 客户端显示 floor(energy)/10000，上限 1_500_000 = 150。
    pub energy: i32,
    // AttrHero.energyTime（field 12）：energy 对应的时刻。客户端按
    // energy + (serverTime - energyTime) * energyAdd 连续显示恢复。
    pub energy_time: u32,
    // AttrHero.exp（field 13）：当前等级内已累积经验（见 heroexp.rs）。
    pub exp: i32,
}

// AttrUserSkill rows (SkillDataUtil.buildSkillListAll for the 技能页).
#[derive(Clone)]
pub struct UserSkill {
    // skillIdU — client row key (AttrKeyDefine["AttrUserSkill"] = "skillIdU")
    pub uid: i32,
    pub skill_id: i32,
    // 研习次数上限 / 已学习次数（badge = researchNum - learedNum）
    pub research_num: i32,
    pub leared_num: i32,
    // 研究进度 0..100
    pub progress: i32,
    pub skill_type: i32,
}

pub struct User {
    pub user_id: i32,
    pub name: String,
    pub level: i32,
    pub city_wid: i32,
    pub diamond: i32,
    pub country: String,
    pub language: String,
    pub guide: i32,
    // number of occupied land tiles (AttrUser.landCount, MainInterfaceTop HUD)
    pub lands: u32,
    // 已占领地块按 DB_res_output 汇总的每小时产量 [wood, stone, iron, food]，
    // 写入 AttrUserRes.<R>FieldAdd，资源明细面板「领地产量」直接读它。
    pub field_add: [i32; 4],
    // 当前资源存量 [wood, stone, iron, food]，由征兵/采集等行为增减，
    // 写入 AttrUserRes.<R>Cur（原先是写死的 5000）。
    pub res: [i32; 4],
    // (army slot, heroUid) pairs the player deployed into armies（主城）
    pub deploys: Vec<(i32, i32)>,
    // 要塞驻军：(fort_wid, slot, heroUid)。AttrHero.armyId 用 fort_wid*10+team。
    pub fort_deploys: Vec<(i32, i32, i32)>,
    // 由兵站 40 / 统帅厅 42 等级汇总而来（Tb_build_effect_city 的同源值）。
    // 客户端只按 army_max 决定可进入的队伍，AttrArmy 行必须与之同步，
    // 否则兵站降级后仍会残留幽灵队伍与「已上阵」的卡。
    pub army_max: i32,
    pub army_pos_front: i32,
    // AttrUser.power (field 13)：客户端个人榜在 UserData.getUserForcesPower()<500
    // 时直接清空榜单（RankingOverview），公会「势力值」也取它。必须显式下发。
    pub power: i32,
    // AttrUser.guildId(18)/guildName(19)：公会信息；0/空 = 未加入。
    pub guild_id: i32,
    pub guild_name: String,
    pub heroes: Vec<Hero>,
    // AttrUserRes.skillValueCur（技能经验）：强化/学习花费，遗忘/转换返还
    pub skill_value: i32,
    pub skills: Vec<UserSkill>,
    // AttrUser.regTime（field 27）：角色注册时间。客户端
    // UserData.getNewBieProtectionTimeLeft =
    //   ConfigData.PROTECT_TIME_BORN(43200) + regTime - serverTime
    // 用它判新手区（出征半价、撤回提示）。不下发的话 regTime 是 undefined，
    // 整个式子变 NaN，isInNewBieProtection() 恒为 false —— 新手区永远不生效。
    pub reg_time: u32,
    // AttrUser.introduction（field 31）：个人介绍。公会编组编号（如「黑风08」）
    // 就写在这里，资料页 UserData.getUserIntroduction 直接读它。
    pub introduction: String,
}

// AttrUserRes (Msg.proto field numbers). The client's AttrChangeUtil.setUserData
// builds mAllAttrData[<AttrName>][<key>] from PlayerAttr lists; AttrNameDefine
// keys AttrUserRes by userId, and PoliticsUtil.getSelfRes() then returns this row
// (getResNumsByType dereferences it while the main UI builds).
fn now_u32() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0)
}

// ConfigData.RES_ADD_INIT = 150：HumanForcesRes 明细面板把
//   label_2(城市产量) = <R>BuildAdd + 150
//   label_1(领地产量) = <R>FieldAdd
//   label_6(净产量)   = <R>Add - <R>Cost
// 一起显示，因此 <R>Add 必须等于 150 + BuildAdd + FieldAdd + NpcAdd + GuildAdd，
// 否则「分项相加 ≠ 净产量」。旧实现写死 Add=100 / FieldAdd=0，占多少地都不变。
const RES_ADD_INIT: i32 = 150;

pub fn attr_user_res(
    user_id: i32,
    skill_value: i32,
    field_add: &[i32; 4],
    res: &[i32; 4],
) -> Vec<u8> {
    let now = now_u32();
    let (wood, stone, iron, food) =
        (field_add[0], field_add[1], field_add[2], field_add[3]);
    let (wood_add, stone_add, iron_add, food_add) = (
        RES_ADD_INIT + wood,
        RES_ADD_INIT + stone,
        RES_ADD_INIT + iron,
        RES_ADD_INIT + food,
    );
    let mut out = Vec::new();
    uint32(&mut out, 24, user_id as u32); // userId
    uint32(&mut out, 25, 100_000); // moneyCur
    uint32(&mut out, 26, skill_value as u32); // skillValueCur
    // PoliticsUtil.getResNumsByType computes food rate as foodAdd - foodCost
    // without guarding foodCost; if field 4 is absent the HUD shows NaN.
    uint32(&mut out, 2, food_add as u32); // foodAdd
    uint32(&mut out, 3, 0); // foodBuildAdd
    uint32(&mut out, 4, 0); // foodCost
    uint32(&mut out, 5, res[3].max(0) as u32); // foodCur
    uint32(&mut out, 6, food as u32); // foodFieldAdd ★ 领地产量
    uint32(&mut out, 7, 100000); // foodMax
    uint32(&mut out, 8, 0); // foodNpcAdd
    uint32(&mut out, 9, now); // foodTime
    uint32(&mut out, 10, 0); // foodGuildAdd
    uint32(&mut out, 11, iron_add as u32); // ironAdd
    uint32(&mut out, 12, 0); // ironBuildAdd
    uint32(&mut out, 13, 0); // ironCost
    uint32(&mut out, 14, res[2].max(0) as u32); // ironCur
    uint32(&mut out, 15, iron as u32); // ironFieldAdd ★
    uint32(&mut out, 16, 100000); // ironMax
    uint32(&mut out, 17, 0); // ironNpcAdd
    uint32(&mut out, 18, now); // ironTime
    uint32(&mut out, 19, 0); // ironGuildAdd
    uint32(&mut out, 27, stone_add as u32); // stoneAdd
    uint32(&mut out, 28, 0); // stoneBuildAdd
    uint32(&mut out, 29, 0); // stoneCost
    uint32(&mut out, 30, res[1].max(0) as u32); // stoneCur
    uint32(&mut out, 31, stone as u32); // stoneFieldAdd ★
    uint32(&mut out, 32, 100000); // stoneMax
    uint32(&mut out, 33, 0); // stoneNpcAdd
    uint32(&mut out, 34, now); // stoneTime
    uint32(&mut out, 35, 0); // stoneGuildAdd
    uint32(&mut out, 36, wood_add as u32); // woodAdd
    uint32(&mut out, 37, 0); // woodBuildAdd
    uint32(&mut out, 38, 0); // woodCost
    uint32(&mut out, 39, res[0].max(0) as u32); // woodCur
    uint32(&mut out, 40, wood as u32); // woodFieldAdd ★
    uint32(&mut out, 41, 100000); // woodMax
    uint32(&mut out, 42, 0); // woodNpcAdd
    uint32(&mut out, 43, now); // woodTime
    uint32(&mut out, 44, 0); // woodGuildAdd
    out
}

pub fn player_attr(u: &User) -> Vec<u8> {
    player_attr_with(u, &[])
}

// AttrArmy 行军/驻扎覆盖（可同时给多支队伍，各按 slot 匹配）。字段号取自 Msg.proto：
//   8 beginTime / 9 centerWid / 10 endTime / 11 finalWid / 16 resideWid /
//   17 armySpeed / 18 armyState / 20 targetWid。
// 客户端 ArmySign.insertChangeArmy：armyState ∈ {chuzhenging(1), zhuzhaing(2),
// yuanjuning(3), returning(4), 13..16} 且 endTime - serverTime > 0 时，按
// 状态决定方向：默认（chuzhenging/zhuzhaing/yuanjuning）取 from=resideWid、
// to=targetWid；returning 则自行交换为 from=targetWid、to=resideWid。ArmyListContent
// 同步：returning 时 updatePosInfo(panel, targetWid, resideWid) → lblFrom=targetWid、
// lblTo=resideWid。
// 因此 serve 端在行军与返程两个阶段都必须推相同的方向语义：
// resideWid = 军队所属主城（ArmyUtil.getArmyListInCity 用它筛本城军队）、
// targetWid = 军队正在操作的地块（ArmyUtil.getArmyStateType 用它取目标坐标）。
// 行营结束（endTime 过期）或状态不在该集合时移除军队标。CommonData.armyState
// 枚举（commondata.dis 里 0-based 定义，曾被误读成 1-based）：
// 0 normal、1 chuzhenging、2 zhuzhaing、3 yuanjuning、4 returning、
// 5 zhuzhaed、6 yuanjuned、7 fighting、8 waiting。
#[derive(Clone, Copy)]
pub struct ArmyOcc {
    pub slot: i32,
    pub state: u32,
    pub from_wid: i32,
    pub target_wid: i32,
    pub begin: u32,
    pub end: u32,
}

// occs = 当前所有在途队伍的行军/返程覆盖，按 ArmyOcc.slot 匹配到各自行：
// 行军中（state=1 chuzhenging + begin/end）让客户端画路线与到达倒计时；
// 返程（state=4 returning，resideWid/targetWid 与行军阶段相同）让客户端自行
// 交换后画回程路线 + 返回倒计时；队伍归位后不再出现在 occs 里，该行推
// state=0、军队标消失。原版每支队伍独立一行 AttrArmy，必须支持多个。
pub fn player_attr_with(u: &User, occs: &[ArmyOcc]) -> Vec<u8> {
    let mut out = Vec::new();
    let armies = attr_army_list_with(u.user_id, u.city_wid, u.army_max, occs, &u.deploys);
    message(&mut out, 1, |m| m.extend_from_slice(&armies));
    let user = attr_user(u);
    message(&mut out, 3, |m| message(m, 1, |m2| m2.extend_from_slice(&user)));
    let res = attr_user_res(u.user_id, u.skill_value, &u.field_add, &u.res);
    message(&mut out, 4, |m| message(m, 1, |m2| m2.extend_from_slice(&res)));
    let heroes = attr_hero_list(u.user_id, u.city_wid, &u.deploys, &u.fort_deploys, &u.heroes);
    message(&mut out, 2, |m| m.extend_from_slice(&heroes));
    let skills = attr_user_skill_list(u.user_id, &u.skills);
    message(&mut out, 5, |m| m.extend_from_slice(&skills));
    out
}

// AttrHero / AttrHeroList (Msg.proto). The hero roster UI counts rows in
// AttrHeroList; without any row it renders 0/100. advance stays 0 until the
// player actually 进阶s: the client paints advance stars (red) straight from
// advanceNum, so a preset value reads as an already-advanced hero.

fn attr_hero(user_id: i32, h: &Hero, army_id: i32) -> Vec<u8> {
    let mut out = Vec::new();
    let now = now_u32();
    uint32(&mut out, 1, h.uid as u32); // heroUid
    uint32(&mut out, 2, h.hero_id as u32); // heroId (DB_hero key)
    uint32(&mut out, 3, h.advance as u32); // advanceNum
    uint32(&mut out, 4, army_id as u32); // armyId
    uint32(&mut out, 5, h.attack_add as u32); // attackAdd
    uint32(&mut out, 6, h.awake_state as u32); // awakeState
    uint32(&mut out, 7, now); // cleanPointTime
    uint32(&mut out, 8, h.defence_add as u32); // defenceAdd
    uint32(&mut out, 9, h.destroy_add as u32); // destroyAdd
    uint32(&mut out, 10, h.energy.max(0) as u32); // energy（体力，显示 /10000）
    // energyAdd 与服务端 ENERGY_RECOVER_PER_SEC 同值，客户端在两次推送
    // 之间按秒连续显示恢复；服务端在扣体力前按同一个锚点结算。
    uint32(&mut out, 11, crate::logic::ENERGY_RECOVER_PER_SEC as u32); // energyAdd
    uint32(&mut out, 12, h.energy_time); // energyTime
    uint32(&mut out, 13, h.exp.max(0) as u32); // exp：当前等级内已累积（客户端经验条 = exp/下一级所需）
    uint32(&mut out, 14, h.hero_type as u32); // heroType
    // NOTE: empty string, NOT "[]" — StringUtil.AnalyzeMsg("[]") yields the
    // literal "[]" as a skill entry, and HeroUtil.getHeroFightPower then does
    // DB_skill["[]"] -> TypeError, silently killing the march confirm flow.
    string(&mut out, 15, ""); // heroTypeAvailable
    uint32(&mut out, 16, 0); // heroTypeEffect
    // heroHp = 当前兵力，由 pb_user() 按上阵/征兵状态派生：
    //   未上阵           -> 0（详情显示 0/上限，未上阵的卡不该带兵）
    //   上阵但未征兵     -> 100 固定基础兵，不随等级放大
    //   上阵且已征兵     -> level*100（补满）
    // 旧实现给所有卡固定 100，等于「不上阵也满编」，等级一高就成了
    // 满兵/满兵，上阵根本不用征兵。上限由客户端 HeroUtil.getHeroMaxHp
    // 自己按等级算，服务端只负责给当前值。
    uint32(&mut out, 17, h.hp.max(0) as u32); // heroHp
    uint32(&mut out, 18, h.hp_adding.max(0) as u32); // hpAdding（征兵中的待补兵数）
    uint32(&mut out, 19, h.hp_end); // hpEndTime（征兵到点时间）
    uint32(&mut out, 20, h.hurt_end); // hurtEndTime（重伤到期；0 = 正常）
    uint32(&mut out, 21, h.intel_add as u32); // intelAdd
    uint32(&mut out, 22, h.level as u32); // level
    uint32(&mut out, 23, h.lock_state as u32); // lockState
    uint32(&mut out, 24, h.point_left as u32); // pointLeft
    uint32(&mut out, 25, 0); // recruitPlace
    uint32(&mut out, 26, 0); // secondSkillEffect
    // skill "200001,1;200002,2;" — 空串表示无技能；"[]" 会让
    // HeroUtil.getHeroSkillList 解析出假技能并让 getHeroFightPower 崩溃。
    string(&mut out, 27, &h.skill); // skill
    uint32(&mut out, 28, h.speed_add as u32); // speedAdd
    uint32(&mut out, 29, h.state.max(0) as u32); // state (cardState.recruit=1)
    uint32(&mut out, 30, user_id as u32); // userId
    uint32(&mut out, 31, h.wounded.max(0) as u32); // woundedSoldier
    out
}

// Army ids are cityWid*10+slot; ArmyUtil.getCityHp(id) probes cityId*10+i and
// ArmyUtil.getArmyInfo(armyId) returns the AttrArmy row. Without rows the
// 总览 panel reports 0 troops and 0/0 army slots.
fn army_id(city_wid: i32, slot: i32) -> i32 {
    city_wid * 10 + slot
}

// Fresh-account state: heroes stay undeployed so the newbie guide's
// 点击【未配置】 step opens the hero chooser (ArmyScrollManager builds
// scroll_view/panelCardScroll/TableView only for an empty slot); a deployed
// hero opens the army detail instead and the guide's mask lookup fails with
// "Can't find widget". Deployments arrive via cmd 30 and live in
// User.deploys.

fn attr_hero_list(
    user_id: i32,
    city_wid: i32,
    deploys: &[(i32, i32)],
    fort_deploys: &[(i32, i32, i32)],
    heroes: &[Hero],
) -> Vec<u8> {
    let mut list = Vec::new();
    for h in heroes {
        let slot = deploys
            .iter()
            .find(|(_, hu)| *hu == h.uid)
            .map(|(s, _)| *s);
        // 主城队伍优先；不在主城时查要塞驻军。slot = team*10+pos；
        // AttrHero.armyId 只要队伍号，客户端据此判断该卡是否在阵上。
        let aid = if let Some(s) = slot {
            army_id(city_wid, s / 10)
        } else if let Some((fw, fs, _)) = fort_deploys.iter().find(|(_, _, hu)| *hu == h.uid) {
            army_id(*fw, fs / 10)
        } else {
            0
        };
        let row = attr_hero(user_id, h, aid);
        message(&mut list, 1, |m| m.extend_from_slice(&row));
    }
    list
}

// AttrArmy (Msg.proto). armyState 0 = 无状态（留在城内的部队）；出征/行军
// 途中为 chuzhenging(1) 并携带 beginTime/endTime；打完地按 returning(4) 返程。
// resideWid/targetWid 两个阶段取值相同（主城 / 地块），客户端对 returning
// 自行交换两者画回程（ArmySign: sign.from=targetWid, sign.to=resideWid）；
// 若服务端也交换，方向会画反。倒计时结束回 state=0 归位。
fn attr_army(user_id: i32, city_wid: i32, slot: i32, base_hero: i32, middle_hero: i32, front_hero: i32, at: Option<&ArmyOcc>) -> Vec<u8> {
    let now = now_u32();
    let (at_wid, at_state) = match at {
        Some(o) => (o.from_wid, o.state),
        None => (city_wid, 0),
    };
    let mut out = Vec::new();
    // 1/2/3 这三个字段客户端不读，但「缺字段」会让 protobuf.js 解出 undefined，
    // 而 JS 里 undefined 和 0 的行为完全不同（见下面 redifRes 的坑），
    // 所以所有标量字段都显式写出来，别省。
    uint32(&mut out, 1, 0); // alertDeceaseRate
    uint32(&mut out, 2, 0); // armyGroupId
    uint32(&mut out, 3, 0); // armyGroupState
    uint32(&mut out, 4, army_id(city_wid, slot) as u32); // armyId
    uint32(&mut out, 5, base_hero as u32); // baseHeroUid
    uint32(&mut out, 6, middle_hero as u32); // middleHeroUid
    uint32(&mut out, 7, front_hero as u32); // frontHeroUid
    uint32(&mut out, 8, at.map(|o| o.begin).unwrap_or(0)); // beginTime
    uint32(&mut out, 9, at.map(|o| o.from_wid).unwrap_or(at_wid) as u32); // centerWid
    uint32(&mut out, 10, at.map(|o| o.end).unwrap_or(0)); // endTime
    uint32(&mut out, 11, at.map(|o| o.target_wid).unwrap_or(at_wid) as u32); // finalWid
    uint32(&mut out, 12, 0); // joinId
    uint32(&mut out, 13, 0); // redifCount (UserCityUtil.getCarryRedifNums sums it)
    // redifRes = 补兵资源串。ArmyConscriptManager.initParamInfo 里写的是
    //   if (armyInfo.redifRes == "") { 全 0 } else { StringUtil.AnalyzeMsg(redifRes) }
    // 字段缺失 → undefined，"undefined == """ 为 false → 走进 else →
    // AnalyzeMsg(undefined) 抛 TypeError: msg is undefined，整个征兵面板
    // 建到一半就中断（点「征兵」按钮毫无反应、也不发 cmd 33）。
    // 写 0 时 JS 的 0 == "" 为 true，正好落到安全分支。
    uint32(&mut out, 14, 0); // redifRes
    uint32(&mut out, 15, now); // resideTime
    uint32(&mut out, 16, at_wid as u32); // resideWid = 所属主城（恒为 at_wid）
    uint32(&mut out, 17, 40000); // armySpeed (march duration ~ dist*k/speed)
    uint32(&mut out, 18, at_state); // armyState
    uint32(&mut out, 19, 0); // targetType
    uint32(&mut out, 20, at.map(|o| o.target_wid).unwrap_or(at_wid) as u32); // targetWid = 目标地块
    uint32(&mut out, 21, user_id as u32); // userid
    uint32(&mut out, 22, 0); // trainingCompleted
    uint32(&mut out, 23, 0); // trainingCount
    out
}

// occs = 所有在途队伍的覆盖（按 slot 匹配，同槽位只取第一个）。
// deploys = (army slot, heroUid) pairs from cmd 30 (hero drag & drop).
pub fn attr_army_list_with(user_id: i32, city_wid: i32, army_max: i32, occs: &[ArmyOcc], deploys: &[(i32, i32)]) -> Vec<u8> {
    let mut list = Vec::new();
    // 客户端 ArmyListInCityManager.enterArmyByIndex 用 army_max 判定可进入的
    // 队伍；这里只生成已解锁的队伍行，避免兵站 1 级却出现 5 支队伍。
    // 每支 3 个阵位分别读 baseHeroUid / middleHeroUid / frontHeroUid。
    // deploys 的 slot 编码为 team*10+pos（pos 1/2/3）。
    for team in 1..=army_max.clamp(1, 5) {
        let hero_at = |pos: i32| -> i32 {
            let slot = team * 10 + pos;
            deploys
                .iter()
                .find(|(s, _)| *s == slot)
                .map(|(_, h)| *h)
                .unwrap_or(0)
        };
        let at = occs.iter().find(|o| o.slot == team);
        let row = attr_army(user_id, city_wid, team, hero_at(1), hero_at(2), hero_at(3), at);
        message(&mut list, 1, |m| m.extend_from_slice(&row));
    }
    list
}

// Msg.AttrUpdateList (Msg.proto 410-424). Mid-session attr refresh: the client
// registers SYS_NOTIFY_DB_UPDATE_90005 -> AttrChangeUtil.updateData, which
// applies each AttrUpdate row into mAllAttrData (updateAttrData creates the
// key if missing, so AttrUpdate=2 works for both add and update). The
// login-time cmd=1 pb path removes its callback inside onPacketLogin, so full
// PlayerAttr pushes on cmd=1 are silently dropped after the first login.
//
// removed_heroes / removed_skills：进阶/觉醒消耗掉的武将材料 uid、被删除技能的
// skillIdU —— 客户端 AttrRemove 用 attrId 当 key 删行
// （AttrChangeUtil.dealWithAttrUpdate）。
pub fn attr_update_list(
    u: &User,
    occs: &[ArmyOcc],
    removed_heroes: &[i32],
    removed_skills: &[i32],
) -> Vec<u8> {
    let mut out = Vec::new();
    // 90005 的 AttrUpdate=2 是 upsert，不会删除旧行，所以仍推 5 行，但把
    // 超出 army_max / army_pos_front 的槽位写成 0（空位）——兵站降级后
    // 残留队伍立即被清空，卡片不再卡在「已上阵」状态。
    for team in 1..=5 {
        let hero_at = |pos: i32| -> i32 {
            if team > u.army_max || (pos == 3 && team > u.army_pos_front) {
                return 0;
            }
            let slot = team * 10 + pos;
            u.deploys
                .iter()
                .find(|(s, _)| *s == slot)
                .map(|(_, h)| *h)
                .unwrap_or(0)
        };
        let at = occs.iter().find(|o| o.slot == team);
        let row = attr_army(u.user_id, u.city_wid, team, hero_at(1), hero_at(2), hero_at(3), at);
        message(&mut out, 1, |m| {
            string(m, 1, "AttrArmy");
            uint32(m, 2, 2); // AttrUpdateType.AttrUpdate
            message(m, 4, |m2| m2.extend_from_slice(&row));
        });
    }
    for h in u.heroes.iter() {
        let slot = u
            .deploys
            .iter()
            .find(|(_, hu)| *hu == h.uid)
            .map(|(s, _)| *s)
            .unwrap_or(0);
        // slot = team*10+pos；AttrHero.armyId 必须是 cityWid*10+队伍号
        // （与 attr_hero_list 登录路径一致）。ArmySwapManager.dealWithHeroUpdate
        // 用 Math.floor(armyId/10) == cityId 决定是否重画拖拽界面，旧代码把
        // 完整 slot 塞进去后 floor 变成 cityId+team，导致换位后界面不刷新。
        let aid = if slot > 0 { army_id(u.city_wid, slot / 10) } else { 0 };
        let row = attr_hero(u.user_id, h, aid);
        message(&mut out, 1, |m| {
            string(m, 1, "AttrHero");
            uint32(m, 2, 2); // AttrUpdateType.AttrUpdate
            message(m, 5, |m2| m2.extend_from_slice(&row));
        });
    }
    for uid in removed_heroes {
        message(&mut out, 1, |m| {
            string(m, 1, "AttrHero");
            uint32(m, 2, 3); // AttrUpdateType.AttrRemove
            uint32(m, 3, *uid as u32); // attrId = heroUid
        });
    }
    for uid in removed_skills {
        message(&mut out, 1, |m| {
            string(m, 1, "AttrUserSkill");
            uint32(m, 2, 3); // AttrUpdateType.AttrRemove
            uint32(m, 3, *uid as u32); // attrId = skillIdU
        });
    }
    // AttrUser row: keeps the 顶栏 领地 N/100 counter (landCount, field 12) in
    // sync right after a conquer.
    let user_row = attr_user(u);
    message(&mut out, 1, |m| {
        string(m, 1, "AttrUser");
        uint32(m, 2, 2); // AttrUpdateType.AttrUpdate
        message(m, 6, |m2| m2.extend_from_slice(&user_row));
    });
    // AttrUserRes row: 技能经验（skillValueCur, field 26）变化后必须重推，
    // 否则强化/学习花费的经验数不变。
    let res_row = attr_user_res(u.user_id, u.skill_value, &u.field_add, &u.res);
    message(&mut out, 1, |m| {
        string(m, 1, "AttrUserRes");
        uint32(m, 2, 2);
        message(m, 7, |m2| m2.extend_from_slice(&res_row));
    });
    for s in u.skills.iter() {
        let row = attr_user_skill(u.user_id, s);
        message(&mut out, 1, |m| {
            string(m, 1, "AttrUserSkill");
            uint32(m, 2, 2);
            message(m, 8, |m2| m2.extend_from_slice(&row));
        });
    }
    out
}

// 只推一条 AttrUser 变更（个人介绍）。客户端 AttrChangeUtil.updateData 对同一
// attrName 的行按字段合并（updateAttrData 逐字段 setelem），所以这里只带
// userId + introduction，不会把其他属性清空。
pub fn attr_intro_update(uid: u32, introduction: &str) -> Vec<u8> {
    let mut row = Vec::new();
    uint32(&mut row, 33, uid); // userId（AttrKeyDefine.AttrUser 的主键）
    string(&mut row, 31, introduction); // introduction
    let mut out = Vec::new();
    message(&mut out, 1, |m| {
        string(m, 1, "AttrUser");
        uint32(m, 2, 2); // AttrUpdateType.AttrUpdate = upsert
        message(m, 6, |m2| m2.extend_from_slice(&row)); // AttrUser
    });
    out
}

// AttrUserSkill / AttrUserSkillList (Msg.proto 325-338). SkillDataUtil
// builds the 技能列表 page from this list; empty means 0/100.
// skillType 必须带 DB_skill.skill_type 原值：SkillDataUtil 按 skillType==0
// 判断 immutable（技能页第一个 tab），否则进 volatile（技能卡）。
fn attr_user_skill(user_id: i32, s: &UserSkill) -> Vec<u8> {
    let mut out = Vec::new();
    string(&mut out, 1, ""); // learedHero
    uint32(&mut out, 2, s.leared_num as u32); // learedNum (SkillItem badge = researchNum-learedNum "/" researchNum)
    uint32(&mut out, 3, s.uid as u32); // skillIdU
    uint32(&mut out, 4, s.progress as u32); // researchProgress
    uint32(&mut out, 5, s.research_num as u32); // researchNum
    uint32(&mut out, 6, s.skill_id as u32); // skillId (DB_skill key)
    uint32(&mut out, 7, s.skill_type as u32); // skillType
    uint32(&mut out, 8, user_id as u32); // userId
    out
}

fn attr_user_skill_list(user_id: i32, skills: &[UserSkill]) -> Vec<u8> {
    let mut list = Vec::new();
    for s in skills.iter() {
        let row = attr_user_skill(user_id, s);
        message(&mut list, 1, |m| m.extend_from_slice(&row));
    }
    list
}

pub fn attr_user(u: &User) -> Vec<u8> {
    let mut out = Vec::new();
    // affiliatedGuildId(1)/Name(2)：附属公会，未加入留空。
    uint32(&mut out, 1, 0);
    string(&mut out, 2, "");
    uint32(&mut out, 4, u.level as u32);
    uint32(&mut out, 5, u.city_wid as u32);
    uint32(&mut out, 10, u.diamond as u32);
    uint32(&mut out, 13, u.power as u32); // power（个人榜 >=500 门控）
    uint32(&mut out, 18, u.guild_id as u32); // guildId
    string(&mut out, 19, &u.guild_name); // guildName
    // newbieGuide >= CommonData.NewbiePhases.PHASE_FINISH(15) unlocks panels
    // gated on UserData.isNewbieTaskFinished() (ChatUI.create returns early
    // while the newbie guide is unfinished).
    uint32(&mut out, 11, u.guide.max(0) as u32);
    uint32(&mut out, 12, u.lands); // landCount (MainInterfaceTop HUD)
    // Land cap = floor(renownCur / 10000) (UserData.isRunOutOfTzl); 1200 gave
    // cap 0 -> "领地数已达上限，无法占领" on every march confirm panel.
    uint32(&mut out, 14, 10); // renownAdd /hour
    uint32(&mut out, 15, 1_000_000); // renownCur -> 100 land slots
    uint32(&mut out, 16, 1_000_000); // renownMax
    uint32(&mut out, 17, now_u32()); // renownTime
    message(&mut out, 20, |_| {}); // BlackListMemberList, client dereferences it
    uint32(&mut out, 27, u.reg_time); // regTime（新手区判定基准）
    string(&mut out, 31, &u.introduction); // introduction（个人介绍/编组编号）
    string(&mut out, 28, &u.country);
    uint32(&mut out, 33, u.user_id as u32);
    string(&mut out, 34, &u.name);
    string(&mut out, 37, &u.language);
    // ChatData.create does JSON.parse(UserData.getChatChannelReaded()); absent
    // field decodes as undefined and blows up the constructor.
    string(&mut out, 39, "{}");
    out
}

// BattleReportInfo (Msg.proto 106-136)：cmd 10 战报列表一行，客户端按
// battleId 键入 ReportItem。attackHp/defendHp 是战前逐卡兵力之和。
// 所有数值来自战斗快照（logic::BattleRecord）：attackHp/defendHp 是战前
// 逐卡兵力之和，逐槽的进阶/觉醒/兵种也取快照，与详情 5p/68 原子同源。
//
// attackAdvance/defendAdvance 是 "advance,awake" 对按 ';' 分隔，首段是
// 占位：DetailReportUI.initContent 按 entry[slot+1] 取 1..3 槽，4 段必需。
// attackHeroType/defendHeroType 是 ','-join 的兵种 id，同样带占位 0 段。
pub fn battle_report_info(rec: &crate::logic::BattleRecord, name: &str) -> Vec<u8> {
    let def = crate::game::land::land_def(rec.wid);
    let city = crate::game::world::city(rec.wid).filter(|c| c.city_type == 8);
    let place_name = city
        .map(|c| format!("Lv.{} NPC城池", c.level))
        .unwrap_or_else(|| def.name.clone());
    let defender_name = city
        .map(|c| format!("Lv.{} NPC守军", c.level))
        .unwrap_or_else(|| def.garrison_name.clone());
    let enc = |cards: &[crate::logic::BattleCard]| -> (String, String) {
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
    let (aadv, atyp) = enc(&rec.atk);
    let (dadv, dtyp) = enc(&rec.def);
    let hero_id = rec.atk.first().map(|c| c.hero_id).unwrap_or(100003);
    let dhero = rec.def.first().map(|c| c.hero_id).unwrap_or(def.garrison_hero);
    let dlv = rec.def.first().map(|c| c.level).unwrap_or(def.garrison_level);
    let mut out = Vec::new();
    uint32(&mut out, 1, 0); // ambush
    string(&mut out, 2, &aadv); // attackAdvance (slot0 dummy + 3 heroes)
    string(&mut out, 3, ""); // attackArmyGroup
    uint32(&mut out, 4, hero_id as u32); // attackBaseHeroId
    uint32(&mut out, 5, 1); // attackBaseLevel
    string(&mut out, 6, &atyp); // attackHeroType (slot0 dummy + 3 heroes)
    uint32(&mut out, 7, rec.atk_hp() as u32); // attackHp = 战前逐卡兵力之和
    string(&mut out, 8, name); // attackName
    string(&mut out, 9, ""); // attackGuildName
    uint32(&mut out, 10, 0); // attackGuildId
    uint32(&mut out, 11, 0); // attackerBandit
    uint32(&mut out, 12, rec.battle_id as u32); // battleId（递增，永不重排）
    string(&mut out, 13, &dadv); // defendAdvance
    string(&mut out, 14, ""); // defendArmyGroup
    // 守军武将/等级取战斗快照（land_def 同源），兵力 = 三卡之和。
    uint32(&mut out, 15, dhero as u32); // defendBaseHeroId
    uint32(&mut out, 16, dlv as u32); // defendBaseLevel
    string(&mut out, 17, &dtyp); // defendHeroType
    uint32(&mut out, 18, rec.def_hp() as u32); // defendHp = 守军总兵力
    string(&mut out, 19, &defender_name); // defendName
    string(&mut out, 20, ""); // defendGuildName
    uint32(&mut out, 21, 0); // defendGuildId
    uint32(&mut out, 22, 1); // defenderBandit (NPC garrison)
    uint32(&mut out, 23, 1); // npc
    uint32(&mut out, 24, 0); // pressAttack
    // result = REPORT_RESULT：2=SUC_OCCP(成功占领/扫荡)、0=FALSE(失败)。
    // 打 NPC 守军地块是占领战，不是掠夺战；bandit 必须 0，否则客户端
    // ReportItem.refreshResultTitle 会用 bandit=1 覆盖成
    // REPORT_STR_98「掠夺成功」/97「掠夺失败」。
    uint32(&mut out, 25, if rec.won { 2 } else { 0 });
    uint32(&mut out, 26, rec.time); // time
    uint32(&mut out, 27, rec.wid as u32); // wid
    string(&mut out, 28, &place_name); // widName：资源地或 NPC 城池
    uint32(&mut out, 29, 0); // bandit：攻方是玩家自己，不是土匪
    out
}

// BattleReportProfileList { repeated BattleReportInfo battleReportInfos = 1 }
// — the cmd 10 (GET_ALL_BATTLE_REPORT_PROFILE_CMD) pb reply.
pub fn battle_report_profile_list(reports: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    for r in reports {
        message(&mut out, 1, |m| m.extend_from_slice(r));
    }
    out
}

// BattleReportDetailInfo { battleId = 1, report = 2 } — the cmd 11
// (GET_THE_BATTLE_REPORT_CMD) pb reply feeding ReportUI.createReportInfoUI.
pub fn battle_report_detail(battle_id: i32, report: &str) -> Vec<u8> {
    let mut out = Vec::new();
    uint32(&mut out, 1, battle_id as u32);
    string(&mut out, 2, report);
    out
}

#[cfg(test)]
mod report_tests {
    use super::*;

    fn take_varint(pb: &mut &[u8]) -> u64 {
        let mut value = 0u64;
        for shift in (0..70).step_by(7) {
            let Some((&b, rest)) = pb.split_first() else { break };
            *pb = rest;
            value |= ((b & 0x7f) as u64) << shift;
            if b < 0x80 {
                break;
            }
        }
        value
    }

    fn take_string_field(mut pb: &[u8], wanted: u32) -> String {
        while !pb.is_empty() {
            let tag = take_varint(&mut pb) as u32;
            let field = tag >> 3;
            match tag & 7 {
                0 => { take_varint(&mut pb); }
                2 => {
                    let len = take_varint(&mut pb) as usize;
                    if pb.len() < len {
                        break;
                    }
                    let (bytes, rest) = pb.split_at(len);
                    pb = rest;
                    if field == wanted {
                        return String::from_utf8_lossy(bytes).into_owned();
                    }
                }
                _ => break,
            }
        }
        String::new()
    }

    #[test]
    fn city_report_uses_city_name_not_resource_land_name() {
        let rec = crate::logic::BattleRecord {
            battle_id: 3,
            wid: 6850612,
            time: 0,
            atk: Vec::new(),
            def: Vec::new(),
            won: true,
            report_body: None,
        };
        let pb = battle_report_info(&rec, "测试领主");
        assert_eq!(take_string_field(&pb, 28), "Lv.6 NPC城池");
        assert_eq!(take_string_field(&pb, 19), "Lv.6 NPC守军");
    }
}

// GCJsonCmd carries the protobuf snappy-compressed (snappy::Uncompress is
// called on it in the client's GCJsonCmd dispatcher). Literal-only output is
// a valid snappy stream, so no matches are needed for these tiny messages.
pub fn snappy_compress(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 60 + 8);
    varint(&mut out, data.len() as u64);
    let mut i = 0;
    while i < data.len() {
        let n = (data.len() - i).min(65536);
        if n <= 60 {
            out.push(((n - 1) as u8) << 2);
        } else {
            let v = (n - 1) as u32;
            let bytes = if v < 0x100 { 1 } else if v < 0x10000 { 2 } else { 3 };
            out.push(((59 + bytes) as u8) << 2);
            for k in 0..bytes {
                out.push(((v >> (8 * k)) & 0xff) as u8);
            }
        }
        out.extend_from_slice(&data[i..i + n]);
        i += n;
    }
    out
}
