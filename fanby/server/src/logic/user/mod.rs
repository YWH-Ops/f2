//! 角色存档模型与读写（从 `logic.rs` 拆出）。
//!
//! 一个玩家账号的全部可变状态都在这里：武将、队伍、行军队列、建造队列、战报，
//! 以及 `characters.txt` 的序列化/反序列化。拆出来是为了让连接循环那部分
//! （`handle_conn`/`march_tick`）不再被 1,800 行存档代码夹在中间。

use super::*;

// 武将持久化对象。skill 使用客户端 wire 格式 "200001,1;200002,2;"（空串=无技能）。
#[derive(Clone, PartialEq)]
pub struct Hero {
    pub uid: i32,
    pub hero_id: i32,
    pub level: i32,
    pub advance: i32,
    pub hero_type: i32,
    pub skill: String,
    // 配置加点（cmd 80 累加，cmd 81 洗点清零）
    pub attack_add: i32,
    pub defence_add: i32,
    pub destroy_add: i32,
    pub intel_add: i32,
    pub speed_add: i32,
    pub point_left: i32,
    pub awake_state: i32,
    pub lock_state: i32,
    // 征兵状态：0 = 正常，1 = 征兵中（CommonData.cardState.recruit）。
    // 客户端 ArmyUtil.getArmyConscriptState 只在 state==1 时显示「征兵中」，
    // 部队面板的「征兵」按钮能否点则由 hp < 上限决定，两者分工不同。
    pub state: i32,
    // 当前兵力（AttrHero.heroHp）。0 = 还没算过，按上阵/征兵状态派生。
    pub hp_cur: i32,
    // 征兵结束时间（unix 秒，0 = 不在征兵）。
    pub recruit_end: u32,
    // 伤兵数（AttrHero.woundedSoldier）：征兵完成后清零。
    pub wounded: i32,
    // 本次征兵要补的兵数（cmd 37 面板里滑条选的数量）。到期结算时
    // hp_cur += recruit_add 而不是直接补满——玩家可能只选了一部分。
    pub recruit_add: i32,
    // 重伤到期时间（unix 秒，0 = 没受伤）。AttrHero.hurtEndTime。
    // 客户端 HeroUtil.getHeroStateInArmy 的判定是
    //   if (heroInfo.hurtEndTime != 0) return CommonData.heroStateDefine.hurted;
    // **它不比较时间**，所以到点必须由服务端清 0，否则「重伤」会一直挂着。
    pub hurt_end: u32,
    // 卡牌体力（AttrHero.energy，field 10）。单位是「万分之一体力」，
    // 客户端显示 floor(energy)/10000，上限 ENERGY_MAX = 150。
    // 出征（cmd 6）按出战卡数扣 10/20，中途撤回（cmd 62/63/64）扣 10。
    pub energy: i32,
    // 体力恢复锚点（unix 秒）：energy 是这一时刻的值，之后按
    // ENERGY_RECOVER_PER_SEC 线性恢复。客户端 AttrHero.energyTime 用它，
    // 服务端在扣体力前也按同一锚点结算。旧档没有这一列时按
    // 「登录前 60 秒」补，既不会瞬间满体力，又能让已耗尽的号立刻回一点。
    pub energy_time: u32,
    // 当前等级内已累积经验（AttrHero.exp，field 13）。语义见 heroexp.rs：
    // 客户端经验条 = exp / DB_hero_level[qlid].exp，不是累计总量。
    // 旧档没有这一列时按 0（刚招募的英雄本来就是 0）。
    pub exp: i32,
}

// 已研究技能（AttrUserSkillList 行）。uid = skillIdU（客户端行 key）。
#[derive(Clone, PartialEq)]
pub struct UserSkill {
    pub uid: i32,
    pub skill_id: i32,
    pub research_num: i32,
    pub leared_num: i32,
    pub progress: i32,
    pub skill_type: i32,
}

// ---------------------------------------------------------------------------
// 战报快照（BattleRecord）
//
// 每打一仗 append 一条到 data/battles.txt，battleId 全局递增、永不重排。
// 战报列表（Tb_battle_report_attack 行 / BattleReportProfileList）、战报详情
// （cmd 11 原子体）全部从快照生成——不再从 lands 下标现算，所以：
//   * 重复攻打同一地块也会累积出多条独立战报（旧实现 lands 原地更新，
//     battleId 永远只有 1..n，客户端看起来「永远只有一条战报」）；
//   * 战前/战后兵力、伤兵是战斗当刻的真实逐卡数值，不会随后续升级漂移。
// 每卡字段（battles.txt 里 8 段 ':' 分隔）：
//   hero_id:level:advance:awake:hero_type:hp_before:hp_after:wounded:wounded_total
//   wounded       = 本场伤兵（68 原子第 3 参数 this_wounded_soldier）
//   wounded_total = 累计战斗伤兵（6p 原子 wounded_soldier「总伤兵」，
//                   统计面板逐卡列）：从 0 起累加各场损失，与战果成
//                   比例——不是容量缺口 max-hp（那样 1 级武将未打一仗
//                   就先挂 200 伤兵）。
// ---------------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleCard {
    pub hero_id: i32,
    pub level: i32,
    pub advance: i32,
    pub awake: i32,
    pub hero_type: i32,
    pub hp_before: i32,
    pub hp_after: i32,
    pub wounded: i32,
    pub wounded_total: i32,
}

/// 单次 90005 战报包最多携带的行数（普通占领 + 训练各自独立计数）。
/// 见 battle_report_rows_json 的说明：不限制会让客户端卡死重连。
/// 20 条 ≈ 26KB，心跳每 30s 推一次就占掉客户端主线程一大块；8 条足够
/// 战报列表显示最近记录，历史战报在面板打开时按需再拉。
pub const REPORT_PUSH_MAX: usize = 8;

#[derive(Clone)]
pub struct BattleRecord {
    pub battle_id: i32,
    pub wid: i32,
    pub time: u32,
    pub atk: Vec<BattleCard>,
    pub def: Vec<BattleCard>,
    /// 本场胜负（true=攻方胜）。旧快照没有该列时按胜利回放。
    pub won: bool,
    /// 战斗当刻生成的完整战报原子串（回合、普攻、技能、伤害都固定在
    /// 快照里）。旧快照没有该列时 report_body() 会按老的简化规则重建。
    pub report_body: Option<String>,
}

impl BattleRecord {
    pub fn atk_hp(&self) -> i32 {
        self.atk.iter().map(|c| c.hp_before).sum()
    }
    pub fn def_hp(&self) -> i32 {
        self.def.iter().map(|c| c.hp_before).sum()
    }
    pub fn atk_wounded(&self) -> i32 {
        self.atk.iter().map(|c| c.wounded).sum()
    }
    pub fn def_wounded(&self) -> i32 {
        self.def.iter().map(|c| c.wounded).sum()
    }

    pub(crate) fn card_enc(c: &BattleCard) -> String {
        format!(
            "{}:{}:{}:{}:{}:{}:{}:{}:{}",
            c.hero_id, c.level, c.advance, c.awake, c.hero_type,
            c.hp_before, c.hp_after, c.wounded, c.wounded_total
        )
    }

    pub(crate) fn card_dec(s: &str) -> Option<BattleCard> {
        let f: Vec<i32> = s.trim().split(':').filter_map(|p| p.parse().ok()).collect();
        if f.len() < 8 {
            return None;
        }
        Some(BattleCard {
            hero_id: f[0],
            level: f[1],
            advance: f[2],
            awake: f[3],
            hero_type: f[4],
            hp_before: f[5],
            hp_after: f[6],
            wounded: f[7],
            // 旧快照没有第 9 段时退化为本场伤兵
            wounded_total: *f.get(8).unwrap_or(&f[7]),
        })
    }

    pub(crate) fn to_line(&self, account: &str) -> String {
        let atk = self.atk.iter().map(Self::card_enc).collect::<Vec<_>>().join(";");
        let def = self.def.iter().map(Self::card_enc).collect::<Vec<_>>().join(";");
        let body = self.report_body.as_deref().unwrap_or("");
        format!(
            "{account}\t{}\t{}\t{}\t{atk}\t{def}\t{}\t{body}",
            self.battle_id,
            self.wid,
            self.time,
            if self.won { 1 } else { 0 }
        )
    }

    pub(crate) fn from_line(line: &str, account: &str) -> Option<BattleRecord> {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 6 || f[0] != account {
            return None;
        }
        let won = f.get(6).and_then(|v| v.parse::<i32>().ok()).unwrap_or(1) != 0;
        let report_body = f
            .get(7)
            .map(|s| s.trim_end_matches('\r').to_string())
            .filter(|s| !s.is_empty());
        Some(BattleRecord {
            battle_id: f[1].parse().ok()?,
            wid: f[2].parse().ok()?,
            time: f[3].parse().unwrap_or(0),
            atk: f[4].split(';').filter_map(Self::card_dec).collect(),
            def: f[5].split(';').filter_map(Self::card_dec).collect(),
            won,
            report_body,
        })
    }
}

// 一次出征的两阶段状态。曾经用 std::thread::sleep(8s)×2 直接在 dispatch
// 里硬等，把整条连接的读循环堵死 16 秒：期间客户端的 cmd 10 战报轮询
// （每 1.25s 一次）全部超时，界面弹「网络不给力，请检查网络连接」，
// 玩家看到的就是「出征卡死」。现在改为：dispatch 只推阶段 1 并登记 due，
// 由 handle 的主循环到期结算，连接线程始终能响应其他命令。
// 每支在途队伍各存一份（按 slot 区分），见 UserCtx.marches。
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct MarchState {
    pub wid: i32,
    pub army_id: i32,
    pub slot: i32,
    // 0 = 去程（chuzhenging）已推，等到达；1 = 战斗 + 返程（returning）已推，等归位
    pub phase: u8,
    pub due: u64,
}

pub struct UserCtx {
    pub account: String,
    /// 该角色所属数据目录（登录时记录，供 pb/战报等无 cfg 的层复用）。
    pub data_dir: String,
    pub user_id: u32,
    pub name: String,
    pub region: i32,
    pub city_x: i32,
    pub city_y: i32,
    pub guide: i32,
    pub level: i32,
    pub has_char: bool,
    // occupied lands, each (wid, protect_end, drop_end):
    //   wid        = x*10000+y
    //   protect_end = 免战 end timestamp (rendered as owned_land cityType 2 rows
    //                appended to the 2008 territory array; receiveData reads the
    //                row's 7th field (index 6) as protectEndTime and TerrainData
    //                draws the shield + countdown from buildingData[x][y])
    //   drop_end   = 0 when the land is normal; otherwise the moment the
    //                abandonment finishes. While non-zero the Tb_world_city row
    //                must carry state=2 (cityState.removing) + end_time so the
    //                client's TerrainCountDown draws the countdown over the tile
    //                and TerrainMessageUI.getOpContent offers OP_TYPE_DEGIVEUP
    //                (取消放弃, PacketDefine.PACKET_CANCEL_DROP_LAND=308).
    pub lands: Vec<(i32, u32, u32)>,
    // 角色建立时间（unix 秒）。新手保护期 = born + ConfigData.PROTECT_TIME_BORN
    // (172800 = 48h)，主城 Tb_world_city.protect_end_time 与 2008 第 6 字段都取它，
    // MapSelect_Top 的 truceItem 显示「保护区剩余时间」。
    // 单独存 data/newbie.txt：后台「保存玩家」会把 characters.txt 按固定列重写。
    pub born: u32,
    // (army slot, heroUid) pairs deployed via cmd 30（主城）
    pub deploys: Vec<(i32, i32)>,
    // 要塞驻军：(fort_wid, slot, heroUid)，slot = team*10+pos。
    // 独立存 data/fort_armies.txt：characters.txt 会被后台按固定列重写，
    // 新增列会被丢掉。AttrHero.armyId 用 fort_wid*10+team，客户端据此
    // 把卡片画进要塞的驻军槽。
    pub fort_deploys: Vec<(i32, i32, i32)>,
    // owned heroes; starts empty and grows one per cmd 301 recruit draw
    pub heroes: Vec<Hero>,
    // 技能经验（AttrUserRes.skillValueCur）：强化/学习消耗，遗忘/转换返还
    pub skill_value: i32,
    // 已研究技能列表（AttrUserSkillList）
    pub skills: Vec<UserSkill>,
    // 下一次 90005 推送里需要 AttrRemove 的行（cmd 77 删技能 / 进阶觉醒消耗材料）
    pub remove_heroes: Vec<i32>,
    pub remove_skills: Vec<i32>,
    // col 12 of characters.txt, set from the admin UI; carried through every
    // save so a login no longer wipes the ban flag
    pub banned: bool,
    // 已读战报数量：cmd 10/11/91 推进，心跳重推 90005 时按它生成 read 字段。
    // 客户端 RemindManager.unreadMessageUpdata 见到 read:0 行会每 30s 弹一次
    // “占领土地成功”提示，必须让服务端记住已读状态才能断掉这个循环。
    // 语义是**已读 battleId 高水位**：read = battle_id <= reports_read。
    pub reports_read: usize,
    // 战报快照历史（append-only，battleId 递增）。单独存 data/battles.txt。
    pub battles: Vec<BattleRecord>,
    // 是否已经执行过 cmd 33 征兵。未征兵时上阵英雄只有 100 基础兵，
    // 征兵后补到等级对应的上限；未上阵英雄恒为 0 兵。
    // 这是会话内状态（mock 无需跨重启持久化）。
    pub conscripted: bool,
    // 主城设施等级 (build_id, level)。单独存 data/builds.txt：后台「保存玩家」
    // 会把 characters.txt 按 12 列重写，任何新增列都会被丢掉。
    pub builds: Vec<(i32, i32)>,
    // 当前正在进行的设施建造/升级任务（同时只允许一个队列）。
    pub build_job: Option<BuildJob>,
    // 当前资源存量 [wood, stone, iron, food]（AttrUserRes.<R>Cur）。
    pub res: [i32; 4],
    // 是否已在主城建立势力（NATION_ESTABLISH=641 成功后置 1）。
    // 势力标记会影响主城地块的显示（在野 -> 势力名）与日志提示。
    pub nation: bool,
    // 所属公会 id（0 = 未加入）。公会主数据存 guilds.txt，
    // 这里只缓存本账号的归属，登录时从 user_guild.txt 读回。
    pub guild_id: i32,
    /// 公会名缓存（登录时按 data_dir 查一次；pb_user 直接读）。
    pub guild_name: String,
    // 进行中的出征（见 MarchState），按队伍槽位并存。原版每支队伍各发一条
    // CONQUER_FIELD_CMD([targetWid, armyId])，AttrArmy 每队一行独立 armyState，
    // 所以允许多队同时出征，也允许多队打同一块地；客户端只拦「同一支部队
    // 处于非待命状态」。同一槽位未归位前不重复受理，空 Vec = 全部待命。
    pub marches: Vec<MarchState>,
    // 训练（演武）状态：Tb_user_exercise / Tb_user_exercise_land /
    // Tb_battle_report_exersice 三张表的数据源。独立存 data/exercise.txt。
    pub exercise: crate::game::exercise::ExerciseState,
    // 内政-税收状态：Tb_user_revenue 行的数据源（cmd 750/751）。
    // 独立存 data/tax.txt。
    pub tax: crate::game::tax::TaxState,
    // 钻石（AttrUser.diamondCur，顶栏显示）。充值发货会修改它，
    // 单独存 data/diamond.txt——characters.txt 会被后台按固定列重写。
    pub diamond: i32,
    // 已领奖任务 id（Tb_task.got_award=1 的集合）。col 16 持久化
    // "id;id;..."；is_completed 不落盘——每次 facility_rows 推送时按当前
    // 存档状态实时重算（task.rs）。
    pub tasks_done: Vec<i32>,
}


// ---------------------------------------------------------------------------
// 子模块（S23 拆分，切点落在原文件的分节/条目边界上）
// ---------------------------------------------------------------------------

mod city;
mod rules;
mod born;
mod battle;
mod files;
mod archive;

pub(crate) use city::*;
pub(crate) use rules::*;
pub(crate) use born::*;
pub(crate) use battle::*;
pub(crate) use files::*;
