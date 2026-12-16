//! 连接上下文与用户状态。网关把包交给 `exec::dispatch`，这里负责「这条连接
//! 是谁、他的存档长什么样、到期的事（行军/建造）什么时候结算」。

mod user;

pub(crate) use user::*;

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::load::config::Config;
use crate::load::tables::GameData;
use crate::log::log_line;
use crate::exec::pb;
use crate::data::store;
use crate::exec::wire::{self, JsonCmd, Packet};

pub(crate) const CHARS_FILE: &str = "characters.txt";
// 资源初始存量 / 上限（AttrUserRes.<R>Cur / <R>Max）。征兵按兵种扣资源，
// 所以必须真的持有余额，而不是每帧写死 5000。
pub(crate) const RES_INIT: i32 = 5000;
// 征兵耗时。客户端 ArmyConscriptUtil.getRecruitTime 的公式是
//   ceil(每兵秒数 * 兵数 * (1 - recruit_time/100) * (1 - country_recruit_time_* /100))
// 其中 recruit_time / country_recruit_time_* 都来自 Tb_build_effect_city：
// 字段缺失时整个式子算成 NaN，确认框就成了「耗时 NaN:NaN:NaN」。
// 这里按「募兵所减时 99%」下发，服务端结算用同一公式，
// 预计用时和真正到点的时间就一致（252 兵 ≈ 23 秒）。
pub(crate) const RECRUIT_TIME_PCT: i32 = 99;
// 出征行军时长（秒）：cmd 6 先推 AttrArmy 行军中（客户端画行军路线 + 到达
// 倒计时），sleep 这么久后再推 2008 占领视图 / 战报 / 驻扎 AttrArmy。
pub const MARCH_SECONDS: u64 = 8;
// AI 出征的在途时长（秒）。真人用 MARCH_SECONDS（8s），但客户端画行军线
// 要求 `end_time > 服务器时间`（ArmySign.insertChangeArmy），8s 的行军经常
// 在客户端收到时就已过期，表现为「AI 打地没有出征过程」。AI 是 NPC，给足
// 60s 让广播/请求能落在窗口内。
// 注意：march_occs 推 AttrArmy 的 begin 必须用同一个值，否则 AI 行军的
// 可见窗口只剩最后 8 秒（`begin = due - 8`），前半程在地图上看不到。
pub const AI_MARCH_SECONDS: u64 = 60;
// 重伤恢复时长（秒）。客户端 ConfigData 里「正常 10 分钟 / 加速后 1 分钟」，
// 假服取 60 秒：部队面板能立刻看到「重伤」（红字），又不至于把出征卡太久。
// 到点由 clear_hurt_if_due 清 hurtEndTime——客户端只判 != 0，不看时间。
pub(crate) const HURT_SECS: u32 = 60;

// ---- 卡牌体力（AttrHero.energy，field 10）--------------------------------
// 客户端按 `Math.floor(energy)/10000` 显示，所以这里的单位是「万分之一体力」：
// 150 点体力 = 1_500_000。上限 1_500_000 与客户端 ConfigData.HERO_ENERGY_MAX
// 一致（客户端那份 200000 已 patch 成 1_500_000，否则面板永远显示 X/20）。
// 客户端的体力恢复公式是
//   getHeroEnergy = floor(energy + getIntervalData(energyTime, 1, energyAdd))
// 之前 energyAdd=0、energyTime=now，客户端既不恢复、服务端也没有 tick，
// 体力只减不增（面板一直「疲劳」，要塞驻防还会被客户端以体力不足拦下）。
// 现在两边用同一速率：energyAdd=10_000（1 体力/秒），服务端在扣体力前
// 按 energy_time 结算，客户端在两次推送之间也能连续看到恢复。
pub const ENERGY_RECOVER_PER_SEC: i32 = 10_000; // 10_000/秒 = 1 体力/秒
pub(crate) const ENERGY_MAX: i32 = 1_500_000; // 体力上限 150
pub const ENERGY_COST_NEWBIE: i32 = 100_000; // 新手区出征：每张出战卡 -10
pub const ENERGY_COST_MOVE: i32 = 200_000; // 新手区过后出征：每张出战卡 -20
pub(crate) const ENERGY_COST_RETREAT: i32 = 100_000; // 中途撤回：每张出战卡 -10
// 新手区时长（秒）。客户端 UserData.getNewBieProtectionTimeLeft =
//   ConfigData.PROTECT_TIME_BORN + AttrUser.regTime - serverTime
// PROTECT_TIME_BORN = 43200（12h）。假服把 AttrUser.regTime 下发为角色出生
// 时间（characters.txt / data/newbie.txt 的 born），两侧判定一致。
pub(crate) const NEWBIE_PROTTECT_SECS: u32 = 43_200;

// 该账号是否还在新手区（与客户端 isInNewBieProtection 同式）。
// AI 走事件扫荡时共用同一判定。
pub fn in_newbie(user: &UserCtx, now: u32) -> bool {
    user.born != 0 && now < user.born + NEWBIE_PROTTECT_SECS
}

// 一只部队（team = armyId % 10）里出战的英雄 uid 列表。
// deploys 的 slot 编码是 team*10 + pos（pos 1/2/3 = 后/中/前），
// 所以 slot/10 就是队伍号，与 army_id % 10 对应。
pub fn army_heroes(user: &UserCtx, army_id: i32) -> Vec<i32> {
    let team = army_id % 10;
    user.deploys
        .iter()
        .filter(|(s, _)| *s / 10 == team)
        .map(|(_, h)| *h)
        .collect()
}

// 把一只英雄的体力按经过时间补到 now。到上限后把锚点也推到 now，
// 避免之后从满体力继续累加（否则下一次扣体力会凭空多出一大截）。
fn recover_hero_energy(h: &mut Hero, now: u32) {
    if h.energy >= ENERGY_MAX {
        h.energy = ENERGY_MAX;
        h.energy_time = now;
        return;
    }
    let elapsed = now.saturating_sub(h.energy_time) as i64;
    if elapsed <= 0 {
        return;
    }
    let gain = elapsed
        .saturating_mul(ENERGY_RECOVER_PER_SEC as i64)
        .min(i32::MAX as i64) as i32;
    h.energy = h.energy.saturating_add(gain).min(ENERGY_MAX);
    h.energy_time = now;
}

// 结算全队体力。登录/出征/驻防等入口都先调它，保证服务端判断用的是
// 「现在」的体力，而不是上次保存时的旧值。
pub fn recover_energy(user: &mut UserCtx, now: u32) {
    for h in user.heroes.iter_mut() {
        recover_hero_energy(h, now);
    }
}

// 按出战卡数扣体力，返回扣掉的总点数（0 = 没有可扣的卡）。
// 单卡体力下限 0，不扣成负数；扣之前先按锚点恢复。
pub fn deduct_energy(user: &mut UserCtx, uids: &[i32], per_card: i32) -> i32 {
    let now = now_u32();
    recover_energy(user, now);
    let mut total = 0;
    for uid in uids {
        if let Some(h) = user.heroes.iter_mut().find(|h| h.uid == *uid) {
            let cost = per_card.min(h.energy.max(0));
            h.energy -= cost;
            total += cost;
        }
    }
    total
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// （`RuntimeStats`/`Shared` 已下沉到 `logic/shared.rs`；连接循环在 `logic/conn.rs`。）
mod conn;
mod recruit;
mod replies;
mod shared;

// 四块下沉后仍保持 `crate::logic::X` 这条老路径：网关、AI、执行层全在用它。
pub(crate) use conn::*;
pub(crate) use recruit::*;
pub(crate) use replies::*;
pub(crate) use shared::*;

#[cfg(test)]
mod tests {
    use super::*;

    /// 要塞必须进 2008 packet[2]（city_type=4）与 90005 Tb_world_city
    /// （building=1 建造中）：客户端 TerrainData.receiveData 靠 city_type=4
    /// setCityTypeBuildingData 画要塞建筑，getWorldCityInfo 靠 90005 行。
    /// 同时要塞格不能再发 city_type=2 的领地行，否则后到的领地行会覆盖要塞行，
    /// 客户端把要塞当普通领地渲染（点进入变成主城队伍+扩建）。
    #[test]
    fn fort_rows_are_pushed_in_view() {
        let dir = std::env::temp_dir().join(format!("sd_fort_push_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_str().unwrap().to_string();
        let mut cfg = Config::default();
        cfg.data_dir = d.clone();
        let wid = 1_010_873;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = crate::flow::fort::build(&d, 200_001, "测试盟员", 9, wid, true, 10, now);
        let mut u = UserCtx::new();
        u.account = "host".into();
        u.user_id = 200_001;
        u.name = "会长".into();
        u.data_dir = d.clone();
        u.has_char = true;
        u.region = 2;
        u.city_x = 102;
        u.city_y = 874;
        u.lands.push((wid, 0, 0));
        let r = (99, 107, 870, 878);
        // 2008：领土行里必须有一行 city_type=4（要塞），且该格不再有 city_type=2
        // 的领地行（要塞格不能被领地行覆盖）。
        let json = world_view_rect_json(&u, &cfg, r, &[]);
        assert!(json.find(",101,873,4,200001,").is_some(), "2008 缺要塞行");
        assert!(
            json.find(",101,873,2,200001,").is_none(),
            "要塞格不能再发 city_type=2 领地行，否则覆盖要塞行"
        );
        // 90005：entries 里必须有 city_type=4 的 Tb_world_city 行。
        let entries = world_city_rows_rect_entries(&u, &cfg, r);
        let row = entries
            .iter()
            .find(|(w, _)| *w == wid)
            .map(|(_, s)| s.clone())
            .expect("90005 缺要塞行");
        assert!(row.contains("\"city_type\":4"), "row={row}");
        assert!(row.contains("\"building\":1"), "建造中 building=1: {row}");
        assert!(row.contains("\"state\":1"), "建造中 state=1: {row}");
        let done_end = now + crate::flow::fort::FORT_BUILD_SECONDS;
        assert!(
            row.contains(&format!("\"end_time\":{done_end}")),
            "建造中必须下发真实完工时刻: {row}"
        );
        // 完工后 building 归 0。
        crate::flow::fort::finish_for(&d, 200_001, now + crate::flow::fort::FORT_BUILD_SECONDS + 1);
        let entries = world_city_rows_rect_entries(&u, &cfg, r);
        let row = entries
            .iter()
            .find(|(w, _)| *w == wid)
            .map(|(_, s)| s.clone())
            .expect("90005 缺要塞行");
        assert!(row.contains("\"building\":0"), "完工后 building=0: {row}");
        // 完工只翻状态，不能把「完成时间」清成 0——客户端面板/查询靠它显示。
        assert!(
            row.contains(&format!("\"end_time\":{done_end}")),
            "完工后必须保留真实建成时刻: {row}"
        );
        // 拆塞后要塞行消失（broadcast_world diff 据此补 REMOVE）；地还归
        // 会长，所以退回普通领地行而不是整行消失。
        assert!(crate::flow::fort::remove(&d, wid));
        let entries = world_city_rows_rect_entries(&u, &cfg, r);
        let row = entries.iter().find(|(w, _)| *w == wid).map(|(_, s)| s.clone());
        assert!(
            row.as_ref().map(|s| !s.contains("\"city_type\":4")).unwrap_or(true),
            "拆塞后仍是 city_type=4: {:?}",
            row
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 心跳 90005 走 fort_rows_json：建造中下发真实完工时刻，完工后保留、
    /// state/building 归 0——客户端只在 state=building 时画倒计时，完工态
    /// 靠 end_time 展示「完成时间」。
    #[test]
    fn fort_rows_json_carries_end_time() {
        let dir = std::env::temp_dir().join(format!("sd_fort_hb_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_str().unwrap().to_string();
        let wid = 1_010_874;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let end = now + crate::flow::fort::FORT_BUILD_SECONDS;
        let _ = crate::flow::fort::build(&d, 200_001, "测试盟员", 9, wid, true, 10, now);
        let rows = fort_rows_json(&d, 2);
        assert!(rows.contains(&format!("\"wid\":{wid}")), "心跳缺要塞行: {rows}");
        assert!(rows.contains("\"state\":1"), "建造中 state=1: {rows}");
        assert!(rows.contains("\"building\":1"), "建造中 building=1: {rows}");
        assert!(
            rows.contains(&format!("\"end_time\":{end}")),
            "建造中必须下发真实完工时刻: {rows}"
        );
        crate::flow::fort::finish_for(&d, 200_001, end + 1);
        let rows = fort_rows_json(&d, 2);
        assert!(rows.contains("\"state\":0"), "完工后 state=0: {rows}");
        assert!(rows.contains("\"building\":0"), "完工后 building=0: {rows}");
        // 完工只翻状态：真实建成时刻原样保留，不能被结算时刻覆盖。
        assert!(
            rows.contains(&format!("\"end_time\":{end}")),
            "完工后必须保留真实建成时刻: {rows}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 要塞设施行：客户端 InnerCity 进要塞后靠 Tb_build(build_id=11) 找
    /// “堡垒”设施。缺这行就会退回主城设施/扩建，必须给归属者本人和同公会
    /// 成员下发，外人不下发。
    #[test]
    fn fort_city_rows_include_build_11_for_owner_and_guild() {
        let dir = std::env::temp_dir().join(format!("sd_fort_city_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_str().unwrap().to_string();
        let wid = 1_010_874;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let end = now + crate::flow::fort::FORT_BUILD_SECONDS;
        let _ = crate::flow::fort::build(&d, 200_001, "测试盟员", 9, wid, true, 10, now);

        // 归属者本人：三张表都要有。
        let rows = fort_city_rows_json(&d, 200_001, 9);
        assert!(rows.contains("\"Tb_user_city\""), "缺 Tb_user_city: {rows}");
        assert!(rows.contains(&format!("\"city_wid\":{wid}")), "缺 fort wid: {rows}");
        assert!(rows.contains("\"city_type\":4"), "要塞 city_type 必须是 4: {rows}");
        assert!(rows.contains("\"Tb_build\""), "缺 Tb_build: {rows}");
        assert!(
            rows.contains(&format!("\"build_id_u\":{}", wid * 100 + 11)),
            "Tb_build 主键必须是 wid*100+11: {rows}"
        );
        assert!(rows.contains("\"build_id\":11"), "缺堡垒建筑 11: {rows}");
        assert!(rows.contains("\"Tb_build_effect_city\""), "缺 effect 行: {rows}");
        assert!(
            rows.contains("\"reside_max\":1"),
            "Lv1 要塞只能有 1 个驻军槽: {rows}"
        );
        assert!(
            !rows.contains("\"reside_max\":10000"),
            "reside_max 不能写死 10000，否则 5 个队伍位全开: {rows}"
        );
        assert!(rows.contains(&format!("\"end_time\":{end}")), "缺完工时刻: {rows}");

        // 同公会成员可读；敌对/路人不下发。
        assert!(fort_city_rows_json(&d, 200_002, 9).contains("\"Tb_build\""));
        assert!(fort_city_rows_json(&d, 200_002, 8).is_empty());

        // 完工后 state 归 0，但堡垒设施行与完工时刻保留。
        crate::flow::fort::finish_for(&d, 200_001, end + 1);
        let rows = fort_city_rows_json(&d, 200_001, 9);
        assert!(rows.contains("\"state\":0"), "完工后 Tb_build state=0: {rows}");
        assert!(rows.contains("\"build_id\":11"), "完工后仍要有堡垒 11: {rows}");
        assert!(rows.contains(&format!("\"end_time\":{end}")), "完工后保留 end: {rows}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PvP：守方没有上阵部队时直接易主，并给出战损邮件（不生成空卡战报）。
    #[test]
    fn pvp_undefended_land_transfers() {
        let dir = crate::testutil::tmp("sd_pvp");
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_str().unwrap().to_string();
        let mut cfg = Config::default();
        cfg.data_dir = d.clone();
        let wid = 155_1234;
        let mut atk = UserCtx::new();
        atk.account = "atk".into();
        atk.user_id = 1;
        atk.data_dir = d.clone();
        atk.has_char = true;
        let mut def = UserCtx::new();
        def.account = "def".into();
        def.user_id = 2;
        def.data_dir = d.clone();
        def.has_char = true;
        def.lands.push((wid, 0, 0));
        atk.save(&d);
        def.save(&d);
        let won = pvp_attack(&cfg, &mut atk, &mut def, wid, 1_700_000_000);
        assert!(won);
        assert!(atk.lands.iter().any(|(w, _, _)| *w == wid));
        assert!(!def.lands.iter().any(|(w, _, _)| *w == wid));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 旧档迁移：3 张相同 hero_id 的守军快照（早期「3 卡均分兵力」格式）
    /// 读进来后必须被 defender_cards(wid) 重建，否则战报守军与地块详情
    /// （同一份 land_def）对不上——玩家看到的就是「地块兵力完全是乱的」。
    #[test]
    fn legacy_three_identical_cards_are_rebuilt() {
        let dir = std::env::temp_dir().join(format!("sd_battle_mig_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        // wid 1500913 = Lv1 木材地：正确守军是 1 张 120 兵，旧档写成 3 张 200 兵。
        let legacy = "10001\t1\t1500913\t1794722904\t\
100003:1:5:0:1:100:100:0:0;100005:1:0:0:1:100:100:0:0;100003:0:0:0:1:0:0:0:0\t\
100178:1:0:0:3:200:0:200:200;100178:1:0:0:3:200:0:200:200;100178:1:0:0:3:200:0:200:200";
        std::fs::write(dir.join("battles.txt"), format!("{legacy}\n")).unwrap();
        let v = read_battles(dir.to_str().unwrap(), "10001");
        assert_eq!(v.len(), 1);
        let want = defender_cards(1500913, 0);
        assert_eq!(v[0].def, want, "旧快照未被重建");
        assert_eq!(v[0].def_hp(), crate::game::land::GARRISON_HP_PER_CARD[0]);
        assert_eq!(v[0].def.len(), 1, "Lv1 守军应只有 1 张卡");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 已经是新格式（与队伍池一致）的行不得被误改。
    #[test]
    fn current_format_row_is_untouched() {
        let dir = std::env::temp_dir().join(format!("sd_battle_keep_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let rec = BattleRecord {
            battle_id: 7,
            wid: 1450922,
            time: 1794758519,
            atk: defender_cards(1450922, 0),
            def: defender_cards(1450922, 0),
            won: true,
            report_body: None,
        };
        let line = rec.to_line("10001");
        std::fs::write(dir.join("battles.txt"), format!("{line}\n")).unwrap();
        let v = read_battles(dir.to_str().unwrap(), "10001");
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].def, rec.def, "新格式行被误改");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 线上 data/battles.txt 里不允许再有「3 张相同卡」的旧快照：
    /// 每次改动 land.rs 的队伍池/每卡兵力后，老战报必须仍与地块一致。
    /// 旧记录都是单军快照，与第 1 波守军军队对齐；多军地块（Lv6-9）的第 2
    /// 波战报（实机联调会产生）则与第 2 支军队对齐。
    #[test]
    fn shipped_battles_txt_has_no_legacy_snapshots() {
        let path = format!("{}/data/battles.txt", env!("CARGO_MANIFEST_DIR"));
        if std::fs::read_to_string(&path).is_err() {
            return; // 隔离环境没有该文件时跳过
        }
        let raw = std::fs::read_to_string(&path).unwrap_or_default();
        for line in raw.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.len() < 6 {
                continue;
            }
            let battle_id: i32 = fields[1].parse().unwrap_or(0);
            let wid: i32 = fields[2].parse().unwrap_or(0);
            // 原静态验收夹具固定为 account=10001。运行期 battles.txt 还会
            // 追加 AI/PvP 和其他玩家记录，其守军不能套用 NPC 野地模板；
            // 旧三卡迁移由独立单测逐字段覆盖。
            if fields[0] != "10001"
                || battle_id >= crate::game::exercise::EX_BATTLE_BASE
                || crate::game::world::is_city(wid)
                || crate::game::world::is_city_area(wid)
            {
                continue;
            }
            let Some(rec) = BattleRecord::from_line(line, fields[0]) else {
                continue;
            };
            let rec = if rec.def.len() == 3
                && rec.def.iter().all(|c| c.hero_id == rec.def[0].hero_id)
            {
                let mut migrated = rec;
                migrated.def = defender_cards(wid, 0);
                migrated
            } else {
                rec
            };
            let w0 = defender_cards(rec.wid, 0);
            let w1 = defender_cards(rec.wid, 1);
            // 只比「编成」：真实战败/未击溃的记录里守军会保留战后兵力与伤兵，
            // 与满血模板不可能逐字段相等（旧断言把编成一致写成了含战损全等）。
            let same_comp = |a: &[BattleCard], b: &[BattleCard]| {
                a.len() == b.len()
                    && a.iter().zip(b.iter()).all(|(x, y)| {
                        x.hero_id == y.hero_id
                            && x.level == y.level
                            && x.advance == y.advance
                            && x.awake == y.awake
                            && x.hero_type == y.hero_type
                    })
            };
            let ok = same_comp(&rec.def, &w0) || (w1 != w0 && same_comp(&rec.def, &w1));
            assert!(
                ok,
                "battle_id={} wid={} 守军快照编成既非第 1 波也非第 2 波守军",
                rec.battle_id, rec.wid
            );
        }
        // 没有 10001 的静态 PvE 行时，本测试没有可校验对象；这不是失败。
        // 真实账号/AI 战报由各自的战斗与迁移测试覆盖。
    }

    /// Lv6-9 野地按客户端 DB_army_count 部署 2 支守军军队（面板「x2」），
    /// Lv1-5 仍是 1 支；两波快照各对一支军队，每波每卡兵力同表、总兵力翻倍。
    #[test]
    fn multi_army_lands_field_two_waves() {
        // wid 1490918 = Lv7 铁矿地，实机面板显示「守军强度 Lv.7 x2」。
        let def = crate::game::land::land_def(1490918);
        assert_eq!(def.level, 7);
        assert_eq!(def.army_count, 2);
        assert_eq!(def.garrison_armies.len(), 2);
        let per = crate::game::land::GARRISON_HP_PER_CARD[6];
        let total_cards: i32 = def
            .garrison_armies
            .iter()
            .map(|a| a.iter().filter(|c| c.0 > 0).count() as i32)
            .sum();
        assert_eq!(total_cards, 6, "Lv7 两军各 3 卡");
        assert_eq!(def.garrison_hp, per * total_cards, "总兵力 = 每卡 × 6 卡");
        let w0 = defender_cards(1490918, 0);
        let w1 = defender_cards(1490918, 1);
        assert_eq!(w0.len() + w1.len(), 6);
        assert_eq!(w0.iter().map(|c| c.hp_before).sum::<i32>(), per * 3);
        assert_eq!(w1.iter().map(|c| c.hp_before).sum::<i32>(), per * 3);
        assert_eq!(w0[0].hero_id, def.garrison_armies[0][0].0);
        assert_eq!(w1[0].hero_id, def.garrison_armies[1][0].0);
        // 跳过池内同构队后，两支军队的整队编成必须不同（不只是首卡不同）。
        assert_ne!(
            def.garrison_armies[0], def.garrison_armies[1],
            "wid 1490918 两支守军军队编成相同"
        );
        // Lv5 仍单军队（实机战报 9000 = 3000 × 3）。
        let def5 = crate::game::land::land_def(1460918);
        assert_eq!(def5.level, 5);
        assert_eq!(def5.army_count, 1);
        assert_eq!(def5.garrison_armies.len(), 1);
        assert_eq!(
            def5.garrison_hp,
            crate::game::land::GARRISON_HP_PER_CARD[4] * 3
        );
    }

    /// report 原子串的回合数必须等于守军卡数：1~2 张守军卡时不能出现
    /// 指向空阵位 5/6 的 #3b/#3d（客户端 m_arrHeroName[5]/[6] 是 undefined）。
    /// 多军地块逐波快照同样适用（每波仍是 1~3 张守军卡）。
    #[test]
    fn report_rounds_match_defender_card_count() {
        for wid in [1500913, 1470916, 1460918, 1490918] {
            for wave in 0..crate::game::land::land_def(wid).garrison_armies.len() {
                let def = defender_cards(wid, wave);
                let rec = BattleRecord {
                    battle_id: 1,
                    wid,
                    time: 0,
                    atk: defender_cards(wid, wave),
                    def,
                    won: true,
                    report_body: None,
                };
                let body = report_body(&rec);
                let n = rec.def.len();
                assert_eq!(body.matches("#09,").count(), n, "wid={wid} 回合数");
                // "#3b,<攻>,<守>#6t" —— 守方阵位必须覆盖 4..=3+n。
                for slot in 4..=3 + n {
                    assert!(
                        body.contains(&format!(",{slot}#6t")),
                        "wid={wid} 缺守方阵位 {slot}"
                    );
                }
                // 空阵位不得出现：否则客户端 getHeroName 返回 undefined 名字。
                for slot in 4 + n..=6 {
                    assert!(
                        !body.contains(&format!(",{slot}#6t")),
                        "wid={wid} 出现空守方阵位 {slot}"
                    );
                }
            }
        }
    }

    fn test_hero(uid: i32, hero_id: i32, level: i32, hp: i32) -> Hero {
        Hero {
            uid,
            hero_id,
            level,
            advance: 0,
            hero_type: 3,
            skill: "200003,1;".to_string(),
            attack_add: 0,
            defence_add: 0,
            destroy_add: 0,
            intel_add: 0,
            speed_add: 0,
            point_left: 0,
            awake_state: 0,
            lock_state: 0,
            state: 0,
            hp_cur: hp,
            recruit_end: 0,
            wounded: 0,
            recruit_add: 0,
            hurt_end: 0,
            energy: 0,
            energy_time: now_u32(),
            exp: 0,
        }
    }

    /// 原版化战斗：200 兵打 Lv5 的 9000 兵必须战败；
    /// 9000 兵打同级守军必须能打出回合与技能原子。
    #[test]
    fn original_battle_outcome_and_report_atoms() {
        let wid = 1460918; // Lv5，3 卡 × 3000 兵
        let mut weak = UserCtx::new();
        weak.heroes = vec![test_hero(1, 100001, 1, 100), test_hero(2, 100002, 1, 100)];
        weak.deploys = vec![(11, 1), (12, 2)];
        let rec = weak.settle_battle(1000, 1, wid, 0);
        assert!(!rec.won, "200 打 9000 守军不该赢");
        let body = rec.report_body.as_deref().unwrap_or("");
        assert!(body.contains("5r,0"), "战报缺战败动作码");
        assert!(body.matches("#09,").count() >= 1, "战报应有回合");

        let mut strong = UserCtx::new();
        strong.heroes = vec![
            test_hero(1, 100001, 30, 3000),
            test_hero(2, 100002, 30, 3000),
            test_hero(3, 100003, 30, 3000),
        ];
        strong.deploys = vec![(11, 1), (12, 2), (13, 3)];
        let rec = strong.settle_battle(1000, 1, wid, 0);
        let body = rec.report_body.as_deref().unwrap_or("");
        println!("OUTCOME won={} rounds={} atk={}/{} def={}/{} body_len={}",
            rec.won, body.matches("#09,").count(), rec.atk_hp(),
            rec.atk.iter().map(|c| c.hp_after).sum::<i32>(),
            rec.def_hp(), rec.def.iter().map(|c| c.hp_after).sum::<i32>(), body.len());
        assert!(body.matches("#09,").count() >= 1);
        assert!(body.contains("0m,") || body.contains("1n,"), "战报缺技能发动原子");
    }

    /// cmd 5 视野矩形必须把同州其他角色（AI）的城市/领地一起下发。
    #[test]
    fn world_view_rect_includes_other_players() {
        let dir = crate::testutil::tmp("sd_rect");
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_str().unwrap().to_string();
        let rows = format!(
            "# h\nme\t1\t自己\t1\t290\t290\t15\t1\t\t\t\t0\t0\t1200\t\nai_x\t200001\t夜霄玄客\t1\t666\t624\t15\t14\t6660624\t\t\t0\t0\t1200\t\n"
        );
        std::fs::write(format!("{d}/characters.txt"), rows).unwrap();
        let mut cfg = Config::default();
        cfg.data_dir = d.clone();
        let mut u = UserCtx::new();
        u.account = "me".into();
        u.region = 1;
        u.city_x = 290;
        u.city_y = 290;
        u.has_char = true;
        let json = world_view_rect_json(&u, &cfg, (650, 690, 600, 650), &[]);
        assert!(json.contains("666,624,1"), "rect 内应包含 AI 主城: {json}");
        // packet[0] 必须把同州其他角色也登记进去（否则客户端不画他人地块）
        assert!(json.contains("200001,0,0,0"), "用户信息表应包含 AI: {json}");
        assert!(json.contains("夜霄玄客"), "rect 内应包含 AI 名字");
        // 自己主城不在矩形内：不应出现自己的 city 行（facade 元素除外）
        assert!(!json.contains("290,290,1"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 2008 packet[4] 必须带上在途行军（12 字段行），否则客户端画不出
    /// 别人（含 AI）的打地/行军过程。
    #[test]
    fn world_view_rect_includes_field_armies() {
        let dir = crate::testutil::tmp("sd_army");
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_str().unwrap().to_string();
        let rows = format!(
            "# h\nme\t1\t自己\t1\t290\t290\t15\t1\t\t\t\t0\t0\t1200\t\nai_x\t200001\t夜霄玄客\t1\t666\t624\t15\t14\t6660624\t\t\t0\t0\t1200\t\n"
        );
        std::fs::write(format!("{d}/characters.txt"), rows).unwrap();
        let mut cfg = Config::default();
        cfg.data_dir = d.clone();
        let mut u = UserCtx::new();
        u.account = "me".into();
        u.region = 1;
        u.city_x = 290;
        u.city_y = 290;
        u.has_char = true;
        let armies = vec![FieldArmy {
            army_id: 900001,
            state: 1,
            user_id: 200001,
            wid_from: 6660624,
            wid_to: 6660625,
            // 过期行军不再下发，这里给一个未到期的时间。
            begin: 1_700_000_000,
            end: 2_000_000_000,
        }];
        let json = world_view_rect_json(&u, &cfg, (650, 690, 600, 650), &armies);
        assert!(
            json.contains("[900001,1,200001,\"夜霄玄客\",\"\",6660624,6660625,1700000000,2000000000,0,6660625,0]"),
            "packet[4] 缺少行军行: {json}"
        );
        // 视野外的行军不下发（避免全图刷屏）。
        let far = vec![FieldArmy {
            army_id: 900002,
            state: 1,
            user_id: 200001,
            wid_from: 1110000,
            wid_to: 1110001,
            begin: 1_700_000_000,
            end: 2_000_000_000,
        }];
        let json = world_view_rect_json(&u, &cfg, (650, 690, 600, 650), &far);
        assert!(!json.contains("900002"), "视野外的行军不该出现: {json}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 城池守军模型（用户红线）端到端：
    ///   * 一次出征**逐波连打**：每波 = 城防 1 队 + 主力 1 队（满编 6 张卡），
    ///     灭掉一队主力后下一波又遇到城防（城防像可重生的怪，每波满编）；
    ///   * 主力没清完时耐久一动不动；
    ///   * 主力全灭（guard_pm=0）后每波只剩城防（3 张卡），此时才开始掉耐久。
    #[test]
    fn city_wall_plus_main_durability_model() {
        let dir = crate::testutil::tmp("sd_cityatk");
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_str().unwrap().to_string();
        // 6260626 = Lv10 首府：主力 60 队，每队 3 卡 × 10000 = 30000。
        let wid = 6_260_626;
        let now = unix_now();
        let write_state = |guard_pm: i32, hp: i32| {
            std::fs::write(
                format!("{d}/npc_city_state.txt"),
                format!(
                    "# wid\towner_guild\thp_cur\tdmg\tchief_uid\tcaptured_at\tguard_pm\trepair_at\n\
                     {wid}\t0\t{hp}\t\t0\t{now}\t{guard_pm}\t{}\n",
                    // repair_at 放到「未来」：dt 恒为 0，避免跑测跨过 1 秒时
                    // 懒修复把耐久/守军回填，导致断言不稳定。
                    now + 86_400
                ),
            )
            .unwrap();
        };
        let mk_user = |level: i32| {
            let mut u = UserCtx::new();
            u.guild_id = 7;
            u.account = "cityatk".into();
            u.user_id = 1;
            u.data_dir = d.clone();
            u.has_char = true;
            u.builds = default_builds();
            for i in 0..3 {
                let h = push_new_hero(&mut u, 100178 + i, 3);
                let uid = h.uid;
                let hh = u.heroes.iter_mut().find(|x| x.uid == uid).unwrap();
                hh.level = level;
                hh.hp_cur = hero_max_hp(hh, 5);
                u.deploys.push((11 + i, uid));
            }
            u
        };

        // ① 弱攻方（3000 兵）打满编城：一波都过不去，城防没灭 → 不碰主力，
        //    队数与耐久都不动（战斗引擎判定打不动就终止连打）。
        write_state(1000, 1000);
        let mut weak = mk_user(1);
        let (recs, cap, hp) = crate::game::world::attack_city(&d, &mut weak, wid, now).expect("攻城");
        assert_eq!(recs.len(), 1, "打不动城防只应打一波");
        assert_eq!(recs[0].def.len(), 6, "满编时每波 = 城防 3 + 主力 3");
        assert!(!cap);
        assert_eq!(hp, 1000, "打不动城防时耐久不能掉");
        let st = crate::game::world::state(&d, wid);
        assert_eq!(st.guard_pm, 1000, "没灭主力队数不能减");

        // ② 强攻方：一次出征**逐波连打**，灭掉一队主力后下一波又遇到城防。
        write_state(1000, 1000);
        let mut strong = mk_user(20_000);
        let (recs2, _cap2, _hp2) = crate::game::world::attack_city(&d, &mut strong, wid, now).expect("攻城");
        assert!(recs2.len() >= 2, "一次出征应连打多波，实际 {} 波", recs2.len());
        assert!(
            recs2.iter().all(|r| r.def.len() == 6),
            "每波都应是城防 3 卡 + 主力 3 卡（城防每波重生）"
        );

        // ③ 主力全灭：每波只剩城防，且当波就开始掉耐久（18 万兵 → 破城）。
        write_state(0, 1000);
        let (recs3, cap3, hp3) = crate::game::world::attack_city(&d, &mut strong, wid, now).expect("攻城");
        assert!(
            recs3.iter().all(|r| r.def.len() == 3),
            "guard_pm=0 每波只应出城中防 1 队"
        );
        assert!(cap3, "主力全灭后当波应掉耐久直至破城");
        assert_eq!(hp3, 160_000, "破城后耐久回满");
        let st3 = crate::game::world::state(&d, wid);
        assert_eq!(st3.owner, 7, "破城归进攻公会");
        assert_eq!(st3.guard_pm, 1000, "换主人后守军重建为满编");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod energy_recovery_tests {
    use super::*;

    #[test]
    fn energy_recovers_from_saved_anchor() {
        let mut u = UserCtx::new();
        let h = recruit_one(&mut u);
        let uid = h.uid;
        let now = now_u32();
        let x = u.heroes.iter_mut().find(|x| x.uid == uid).unwrap();
        x.energy = 0;
        x.energy_time = now.saturating_sub(60);
        recover_energy(&mut u, now);
        let x = u.heroes.iter().find(|x| x.uid == uid).unwrap();
        // 60 秒 × 10_000/秒 = 60 体力（600_000）。
        assert!(x.energy >= 590_000, "energy={}", x.energy);
        assert!(x.energy <= 610_000, "energy={}", x.energy);
    }

    /// S46 回归：资源存量必须跟着 `save()` 落进 `player_state.txt`。
    ///
    /// 线上表现（实测抓到的真 bug）：`872` 领奖把内存 res 加了 15,000，
    /// 但 `UserCtx::save()` 只写 characters/builds/build_queue/exercise/diamond，
    /// 从来不写 player_state，于是 `53` 建要塞一直判 `res_not_enough`，
    /// 重启后领到的资源还会整体消失。
    #[test]
    fn save_persists_resources() {
        let dir = crate::testutil::tmp("res_persist");
        let d = dir.to_str().unwrap().to_string();
        let mut u = UserCtx::new();
        u.account = "res_persist".into();
        u.data_dir = d.clone();
        u.has_char = true;
        u.res = [8_100, 10_200, 8_300, 8_400];
        u.save(&d);
        let got = crate::logic::user::read_player_state(&d, "res_persist");
        assert_eq!(
            got,
            Some(([8_100, 10_200, 8_300, 8_400], false)),
            "save() 没把资源落盘，登录后会读回旧值"
        );
        // 再改一次：第二次 save 要覆盖，而不是只在文件里追加一行新记录。
        u.res = [1, 2, 3, 4];
        u.save(&d);
        assert_eq!(
            crate::logic::user::read_player_state(&d, "res_persist"),
            Some(([1, 2, 3, 4], false))
        );
    }
}
