// 武将/技能静态表：从 data/hero_skill.txt 加载（纯文本，避免引入 JSON 依赖）。
// 该文件由 _peek/gen_server_data.py 从客户端 DB_skill/DB_skill_level/
// DB_skill_research/DB_hero 的 dis 快照生成。
use std::collections::HashMap;
use std::sync::OnceLock;

// 武将基础表（Mock 只消费子集；其余字段保留供服务端后续扩展）
#[allow(dead_code)]
pub struct HeroBase {
    pub heroid: i32,
    pub quality: i32,
    pub skill_init: i32,
    pub awake_cost: String,
    pub hero_type: i32,
    pub hero_type_availible: String,
    /// DB_hero.sex：0=男 1=女。DB_hero_level 每 10 级发属性点 男 10 / 女 15。
    pub sex: i32,
    /// DB_hero.country：国家/阵营 1-5（国家队判定的唯一依据）。
    pub country: i32,
}

pub struct SkillBase {
    pub quality: i32,
    pub skill_type: i32,
}

pub struct LevelBase {
    pub exp: i32,
    pub total_exp: i32,
}

#[allow(dead_code)]
pub struct ResearchBase {
    pub research_num: i32,
    pub improve_heroid: String,
    /// DB_skill_research.allow_type（逗号分隔，空 = 不限兵系）。客户端
    /// SkillItem 的学习判定只看这一列，skill_type 不是兵系。
    pub allow_type: String,
}

// 战斗用原版静态表（data/battle_data.txt，由 _peek/gen_battle_data.py 导出）。
// 字段含义与 DB_hero / DB_skill / DB_skill_detail / DB_team / DB_team_hero /
// DB_hero_type_restrict 一一对应，未引入自造数值。
#[allow(dead_code)]
pub struct BattleHero {
    pub heroid: i32,
    pub attack_base: i32,
    pub defence_base: i32,
    pub intel_base: i32,
    pub speed_base: i32,
    pub destroy_base: i32,
    pub attack_grow: i32,
    pub defence_grow: i32,
    pub intel_grow: i32,
    pub speed_grow: i32,
    pub destroy_grow: i32,
    pub hit_range: i32,
    pub hero_type: i32,
    pub quality: i32,
}

#[allow(dead_code)]
pub struct SkillInfo {
    pub skill_id: i32,
    pub prob_init: i32,
    pub prob_max: i32,
    pub prepare: i32,
    pub main_detail: i32,
    pub skill_type: i32,
}

#[allow(dead_code)]
pub struct SkillDetail {
    pub detail_id: i32,
    pub effect_id: i32,
    pub attack_type: i32,
    pub available_round: i32,
    pub available_hit: i32,
    pub init_effect_ratio: i32,
    pub intel_param: i32,
    pub constant_param: i32,
}

#[allow(dead_code)]
pub struct TeamBase {
    pub teamid: i32,
    pub indexes: [i32; 3],
    pub difficulty: i32,
}

#[allow(dead_code)]
pub struct TeamHero {
    pub hero_index: i32,
    pub heroid: i32,
    pub level: i32,
    pub armsid: i32,
    pub troops: i32,
    pub attack: i32,
    pub defense: i32,
    pub intelligence: i32,
    pub speed: i32,
    pub destroy: i32,
    pub hit_range: i32,
    pub skills: [(i32, i32); 3],
}

#[allow(dead_code)]
pub struct Restriction {
    pub skill_id: i32,
    pub damage_percent: i32,
}

#[derive(Default)]
pub struct GameData {
    pub heroes: HashMap<i32, HeroBase>,
    // 每兵征兵消耗 [木, 石, 铁, 粮] + 每兵秒数。来自 DB_hero.recruit_cost，
    // 与客户端 HeroCfgUtil.getHeroConscriptResForCfg 的成品值一致
    // （系数已含在表里：裂颅 100005 = 12/5/13，实测面板 252 兵扣 3024/1260/3276）。
    pub recruits: HashMap<i32, [i32; 5]>,
    pub skills: HashMap<i32, SkillBase>,
    pub levels: HashMap<i32, LevelBase>,
    pub research: HashMap<i32, ResearchBase>,
    pub battle_heroes: HashMap<i32, BattleHero>,
    pub skill_infos: HashMap<i32, SkillInfo>,
    pub skill_details: HashMap<i32, SkillDetail>,
    pub teams: HashMap<i32, TeamBase>,
    pub team_heroes: HashMap<i32, TeamHero>,
    pub restrictions: HashMap<i32, Restriction>,
    pub hero_type_learn: HashMap<i32, Vec<i32>>,
    /// 官方预设阵容（DB_team，data/team_presets.txt）：
    /// heroid -> [(大营, 中军, 前锋), ...]，AI 组队直接抄官方作业。
    pub team_presets: HashMap<i32, Vec<[i32; 3]>>,
    /// 技能亲和度（data/skill_affinity.txt）：skill_id -> 0均衡 1兵刃 2谋略，
    /// 来自「自带该技能的武将五维」投票，AI 给英雄配技能时按亲和度选。
    pub skill_affinity: HashMap<i32, i32>,
    /// 修仙版战斗配置（data/xianxia.txt）：英雄 id -> 境界/五行/灵根/法宝/阵法。
    pub x_heroes: HashMap<i32, XHero>,
    /// 修仙版术法配置（data/xianxia.txt）：技能 id -> 类型/五行/威能/灵力/目标/持续。
    pub x_skills: HashMap<i32, XSkill>,
}

#[allow(dead_code)] // 表/协议保留字段：解析时填充，当前链路不读；删掉会丢原始数据
/// 修仙版英雄属性。id 与原版 heroid 严格一致，缺行时 `xianxia` 用等级兜底。
#[derive(Clone, Copy, Default, Debug)]
pub struct XHero {
    /// 境界 1..7（炼气/筑基/金丹/元婴/化神/合体/大乘）。
    pub realm: i32,
    /// 五行 0金 1木 2水 3火 4土。
    pub element: i32,
    /// 灵根 1..5。
    pub root: i32,
    /// 法宝 1..7，0 = 无。
    pub artifact: i32,
    /// 阵法 1..7，0 = 无。
    pub formation: i32,
}

#[allow(dead_code)] // 表/协议保留字段：解析时填充，当前链路不读；删掉会丢原始数据
/// 修仙版术法属性。
#[derive(Clone, Copy, Default, Debug)]
pub struct XSkill {
    /// 0攻 1治 2增益 3减益 4护盾。
    pub kind: i32,
    pub element: i32,
    pub power: i32,
    pub mana: i32,
    /// 0敌单 1友单 2敌群 3友群 4自身。
    pub target: i32,
    pub duration: i32,
}

static DATA: OnceLock<GameData> = OnceLock::new();

impl GameData {
    fn parse(path: &str) -> GameData {
        let mut gd = GameData::default();
        let Ok(text) = std::fs::read_to_string(path) else {
            return gd;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split_whitespace().collect();
            match f.first().copied() {
                Some("hero") if f.len() >= 7 => {
                    let heroid = f[1].parse().unwrap_or(0);
                    gd.heroes.insert(
                        heroid,
                        HeroBase {
                            heroid,
                            quality: f[2].parse().unwrap_or(0),
                            skill_init: f[3].parse().unwrap_or(0),
                            awake_cost: f[4].to_string(),
                            hero_type: f[5].parse().unwrap_or(0),
                            // f[6] 是 country，真正的可学兵系在 f[7]
                            // （如 `hero 100003 4 200003 4;99;99;2; 3 1 3,23,33,`）。
                            hero_type_availible: f.get(7).copied().unwrap_or("").to_string(),
                            // f[8] = DB_hero.sex（0=男 1=女），升级发属性点用。
                            sex: f.get(8).and_then(|x| x.parse().ok()).unwrap_or(0),
                            // f[6] = DB_hero.country（1-5 国家/阵营）。
                            country: f[6].parse().unwrap_or(0),
                        },
                    );
                }
                Some("recruit") if f.len() >= 6 => {
                    let heroid = f[1].parse().unwrap_or(0);
                    let v = [
                        f[2].parse().unwrap_or(0),
                        f[3].parse().unwrap_or(0),
                        f[4].parse().unwrap_or(0),
                        f[5].parse().unwrap_or(0),
                        f.get(6).and_then(|x| x.parse().ok()).unwrap_or(0),
                    ];
                    gd.recruits.insert(heroid, v);
                }
                Some("skill") if f.len() >= 4 => {
                    let skill_id = f[1].parse().unwrap_or(0);
                    gd.skills.insert(
                        skill_id,
                        SkillBase {
                            quality: f[2].parse().unwrap_or(0),
                            skill_type: f[3].parse().unwrap_or(0),
                        },
                    );
                }
                Some("level") if f.len() >= 4 => {
                    let id = f[1].parse().unwrap_or(0);
                    gd.levels.insert(
                        id,
                        LevelBase {
                            exp: f[2].parse().unwrap_or(0),
                            total_exp: f[3].parse().unwrap_or(0),
                        },
                    );
                }
                Some("research") if f.len() >= 3 => {
                    let skill_id = f[1].parse().unwrap_or(0);
                    gd.research.insert(
                        skill_id,
                        ResearchBase {
                            research_num: f[2].parse().unwrap_or(0),
                            // 生成侧用 '-' 占位空 improve_heroid，避免空字段被
                            // split_whitespace 挤掉让 allow_type 错位。
                            improve_heroid: match f.get(3).copied().unwrap_or("") {
                                "-" => String::new(),
                                s => s.to_string(),
                            },
                            allow_type: f.get(4).copied().unwrap_or("").to_string(),
                        },
                    );
                }
                Some("typeeffect") if f.len() >= 3 => {
                    let ht = f[1].parse().unwrap_or(0);
                    let list = f[2]
                        .split(',')
                        .filter_map(|x| x.trim().parse().ok())
                        .collect();
                    gd.hero_type_learn.insert(ht, list);
                }
                _ => {}
            }
        }
        gd.parse_battle("data/battle_data.txt");
        gd.parse_ai_extra("data/team_presets.txt", "data/skill_affinity.txt");
        gd.parse_xianxia("data/xianxia.txt");
        gd
    }

    /// 修仙版战斗表。缺文件时两张 map 都空，`xianxia` 用 fallback 兜底，
    /// 不会 panic——这是复活 631 行死代码的最小前提。
    fn parse_xianxia(&mut self, path: &str) {
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split_whitespace().collect();
            match f.first().copied() {
                Some("xhero") if f.len() >= 7 => {
                    self.x_heroes.insert(
                        f[1].parse().unwrap_or(0),
                        XHero {
                            realm: f[2].parse().unwrap_or(1),
                            element: f[3].parse().unwrap_or(0),
                            root: f[4].parse().unwrap_or(1),
                            artifact: f[5].parse().unwrap_or(0),
                            formation: f[6].parse().unwrap_or(0),
                        },
                    );
                }
                Some("xskill") if f.len() >= 8 => {
                    self.x_skills.insert(
                        f[1].parse().unwrap_or(0),
                        XSkill {
                            kind: f[2].parse().unwrap_or(0),
                            element: f[3].parse().unwrap_or(0),
                            power: f[4].parse().unwrap_or(0),
                            mana: f[5].parse().unwrap_or(0),
                            target: f[6].parse().unwrap_or(0),
                            duration: f[7].parse().unwrap_or(0),
                        },
                    );
                }
                _ => {}
            }
        }
    }

    /// AI 学官方配置用的两张表（缺失时留空，AI 退回启发式组队）。
    fn parse_ai_extra(&mut self, presets_path: &str, affinity_path: &str) {
        if let Ok(text) = std::fs::read_to_string(presets_path) {
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let f: Vec<&str> = line.split_whitespace().collect();
                if f.len() < 4 || f[0] != "preset" {
                    continue;
                }
                let (Ok(h), Ok(a), Ok(m), Ok(q)) = (
                    f[1].parse::<i32>(),
                    f[2].parse::<i32>(),
                    f[3].parse::<i32>(),
                    f[4].parse::<i32>(),
                ) else {
                    continue;
                };
                self.team_presets.entry(h).or_default().push([a, m, q]);
            }
        }
        if let Ok(text) = std::fs::read_to_string(affinity_path) {
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let f: Vec<&str> = line.split_whitespace().collect();
                if f.len() < 3 || f[0] != "aff" {
                    continue;
                }
                if let (Ok(sid), Ok(arch)) = (f[1].parse::<i32>(), f[2].parse::<i32>()) {
                    self.skill_affinity.insert(sid, arch);
                }
            }
        }
    }

    fn parse_battle(&mut self, path: &str) {
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split_whitespace().collect();
            let num = |i: usize| -> i32 { f.get(i).and_then(|v| v.parse().ok()).unwrap_or(0) };
            match f.first().copied() {
                Some("bhero") if f.len() >= 14 => {
                    let heroid = num(1);
                    self.battle_heroes.insert(heroid, BattleHero {
                        heroid,
                        attack_base: num(2), defence_base: num(3), intel_base: num(4),
                        speed_base: num(5), destroy_base: num(6),
                        attack_grow: num(7), defence_grow: num(8), intel_grow: num(9),
                        speed_grow: num(10), destroy_grow: num(11),
                        hit_range: num(12), hero_type: num(13), quality: num(14),
                    });
                }
                Some("skillinfo") if f.len() >= 6 => {
                    let skill_id = num(1);
                    self.skill_infos.insert(skill_id, SkillInfo {
                        skill_id,
                        prob_init: num(2), prob_max: num(3), prepare: num(4),
                        main_detail: num(5), skill_type: num(6),
                    });
                }
                Some("skilldetail") if f.len() >= 8 => {
                    let detail_id = num(1);
                    self.skill_details.insert(detail_id, SkillDetail {
                        detail_id,
                        effect_id: num(2), attack_type: num(3),
                        available_round: num(4), available_hit: num(5),
                        init_effect_ratio: num(6), intel_param: num(7),
                        constant_param: num(8),
                    });
                }
                Some("team") if f.len() >= 5 => {
                    let teamid = num(1);
                    self.teams.insert(teamid, TeamBase {
                        teamid,
                        indexes: [num(2), num(3), num(4)],
                        difficulty: num(5),
                    });
                }
                Some("teamhero") if f.len() >= 17 => {
                    let hero_index = num(1);
                    self.team_heroes.insert(hero_index, TeamHero {
                        hero_index,
                        heroid: num(2), level: num(3), armsid: num(4), troops: num(5),
                        attack: num(6), defense: num(7), intelligence: num(8),
                        speed: num(9), destroy: num(10), hit_range: num(11),
                        skills: [(num(12), num(13)), (num(14), num(15)), (num(16), num(17))],
                    });
                }
                Some("restrict") if f.len() >= 3 => {
                    self.restrictions.insert(num(1), Restriction {
                        skill_id: num(2), damage_percent: num(3),
                    });
                }
                _ => {}
            }
        }
    }

    pub fn get() -> &'static GameData {
        DATA.get_or_init(|| GameData::parse("data/hero_skill.txt"))
    }

    pub fn hero(&self, heroid: i32) -> Option<&HeroBase> {
        self.heroes.get(&heroid)
    }

    /// 每兵征兵消耗 [木, 石, 铁, 粮, 秒]。缺表返回 None，由调用方兜底。
    pub fn recruit(&self, heroid: i32) -> Option<&[i32; 5]> {
        self.recruits.get(&heroid)
    }

    pub fn skill(&self, skill_id: i32) -> Option<&SkillBase> {
        self.skills.get(&skill_id)
    }

    /// DB_skill_level 主键 = quality*100 + level。
    pub fn level(&self, quality: i32, level: i32) -> Option<&LevelBase> {
        self.levels.get(&(quality * 100 + level))
    }

    pub fn research(&self, skill_id: i32) -> Option<&ResearchBase> {
        self.research.get(&skill_id)
    }

    /// 指定技能升到 next_level 所需的技能经验（客户端 requestStrengthHeroSkill
    /// 读 DB_skill_level[q*100+newLevel].exp；表内查不到时按 0 处理，_allow 免费升级）。
    pub fn strengthen_cost(&self, skill_id: i32, next_level: i32) -> i32 {
        match self.skill(skill_id) {
            Some(s) => self.level(s.quality, next_level).map(|l| l.exp).unwrap_or(0),
            None => 0,
        }
    }

    /// 技能当前等级累计经验（转换/遗忘返还的基数）。
    pub fn total_exp(&self, skill_id: i32, level: i32) -> i32 {
        match self.skill(skill_id) {
            Some(s) => self.level(s.quality, level).map(|l| l.total_exp).unwrap_or(0),
            None => 0,
        }
    }

    /// 技能最高级：DB_skill_level 中该品质的最高 level。
    pub fn max_level(&self, skill_id: i32) -> i32 {
        match self.skill(skill_id) {
            Some(s) => (1..=99999)
                .rev()
                .find(|l| self.levels.contains_key(&(s.quality * 100 + l)))
                .unwrap_or(1),
            None => 1,
        }
    }

    /// 研究需要的次数上限（DB_skill_research.research_num，缺省 1）。
    pub fn research_num(&self, skill_id: i32) -> i32 {
        self.research(skill_id).map(|r| r.research_num).unwrap_or(1)
    }

    /// 客户端 HeroCfgUtil.checkSkillAbleLearnedByHeroType 的等价判定：
    ///   * allow_type 非空 → 兵系必须命中其中任一值；为空表示不限兵系。
    ///   * 未命中时再看 DB_hero_type_effect 的 EFFECT_SKILL_LEARN(3)：
    ///     该兵系「额外可学」的兵系与 allow_type 有交集即可。
    /// 服务端 cmd 71 本身不做这道校验，AI 主动按同一规则选技能，
    /// 避免学出客户端点不出来的技能。
    pub fn skill_learnable(&self, hero_type: i32, skill_id: i32) -> bool {
        let allow = self
            .research(skill_id)
            .map(|r| r.allow_type.as_str())
            .unwrap_or("");
        let hit = |t: i32| allow.split(',').any(|x| x.trim().parse::<i32>().ok() == Some(t));
        if allow.trim().is_empty() {
            return true;
        }
        if hit(hero_type) {
            return true;
        }
        self.hero_type_learn
            .get(&hero_type)
            .map(|extra| extra.iter().any(|t| hit(*t)))
            .unwrap_or(false)
    }

    pub fn battle_hero(&self, heroid: i32) -> Option<&BattleHero> {
        self.battle_heroes.get(&heroid)
    }

    /// 官方预设阵容（DB_team）：heroid -> [(大营,中军,前锋), ...]。
    pub fn team_presets(&self, heroid: i32) -> Option<&Vec<[i32; 3]>> {
        self.team_presets.get(&heroid)
    }

    /// 技能亲和度：0=均衡 1=兵刃(菜刀) 2=谋略；无投票记录返回 None。
    pub fn skill_affinity(&self, skill_id: i32) -> Option<i32> {
        self.skill_affinity.get(&skill_id).copied()
    }

    /// 修仙版英雄属性；表里没有该 id 时返回 None（调用方用等级兜底）。
    pub fn x_hero(&self, heroid: i32) -> Option<&XHero> {
        self.x_heroes.get(&heroid)
    }

    /// 修仙版术法属性；表里没有该 id 时返回 None。
    pub fn x_skill(&self, skill_id: i32) -> Option<&XSkill> {
        self.x_skills.get(&skill_id)
    }

    pub fn skill_info(&self, skill_id: i32) -> Option<&SkillInfo> {
        self.skill_infos.get(&skill_id)
    }

    pub fn skill_detail(&self, detail_id: i32) -> Option<&SkillDetail> {
        self.skill_details.get(&detail_id)
    }

    pub fn team(&self, teamid: i32) -> Option<&TeamBase> {
        self.teams.get(&teamid)
    }

    pub fn team_hero(&self, hero_index: i32) -> Option<&TeamHero> {
        self.team_heroes.get(&hero_index)
    }

    pub fn restriction(&self, key: i32) -> Option<&Restriction> {
        self.restrictions.get(&key)
    }

    /// SkillUtil.getSkillPerformRate：1 级取 probability_init，10 级到
    /// probability_max，中间线性 9 段。
    pub fn skill_rate(&self, skill_id: i32, level: i32) -> i32 {
        self.skill_info(skill_id).map_or(0, |s| {
            let lv = level.clamp(1, 10);
            s.prob_init + (s.prob_max - s.prob_init) * (lv - 1) / 9
        })
    }

    /// SkillUtil.getSkillDetailInfo 的数值部分：
    /// ratio = init + (100-init)*(lv-1)/9
    /// base  = constant + intel_param*intel/200/100
    /// value = floor(ratio*base/100)
    pub fn skill_value(&self, skill_id: i32, level: i32, intel: i32) -> i32 {
        let Some(info) = self.skill_info(skill_id) else { return 0 };
        let Some(d) = self.skill_detail(info.main_detail) else { return 0 };
        let lv = level.clamp(1, 10);
        let ratio = d.init_effect_ratio + (100 - d.init_effect_ratio) * (lv - 1) / 9;
        let base = d.constant_param + d.intel_param * intel / 200 / 100;
        ratio * base / 100
    }
}

#[cfg(test)]
mod tests {
    use super::GameData;

    // hero 行的第 7 列才是可学兵系；第 6 列是 country。此前误读成 country，
    // 会让 100003 的可学兵系变成 "1"，自愈逻辑把合法存档也改掉。
    #[test]
    fn hero_availible_column_is_country_not_type() {
        let gd = GameData::get();
        let b = gd.hero(100003).expect("100003 在表里");
        assert_eq!(b.hero_type, 3);
        assert_eq!(b.hero_type_availible, "3,23,33,");
    }

    // 客户端 HeroCfgUtil.checkSkillAbleLearnedByHeroType 的等价判定：
    // allow_type 命中即可；未命中再看 DB_hero_type_effect 的
    // EFFECT_SKILL_LEARN（全表只有兵系 33 额外可学 1,11,21,31,41）。
    #[test]
    fn skill_learnable_matches_client_rule() {
        let gd = GameData::get();
        // 200003/200004 系别 3；200001/200002/200005 系别 1；200006 系别 2
        assert!(gd.skill_learnable(3, 200003));
        assert!(gd.skill_learnable(33, 200003));
        assert!(!gd.skill_learnable(1, 200003));
        assert!(gd.skill_learnable(1, 200001));
        assert!(!gd.skill_learnable(3, 200001));
        assert!(gd.skill_learnable(2, 200006));
        assert!(!gd.skill_learnable(3, 200006));
        // 兵系 33 经 DB_hero_type_effect 二次放宽，可学系别 1 的技能
        assert!(gd.skill_learnable(33, 200001));
        assert!(!gd.skill_learnable(23, 200001));
    }

    /// 修仙表真的被读进来了：`data/xianxia.txt` 现为 596 xhero + 1429 xskill。
    /// 缺文件时这两张 map 会是空的（xianxia 走 fallback），不会 panic，所以
    /// 必须有断言盯住「表没读到」这种静默降级。
    #[test]
    fn xianxia_tables_are_loaded() {
        let gd = GameData::get();
        assert!(
            gd.x_heroes.len() >= 500,
            "xhero 只读到 {} 行，检查 data/xianxia.txt 是否还在",
            gd.x_heroes.len()
        );
        assert!(
            gd.x_skills.len() >= 1200,
            "xskill 只读到 {} 行",
            gd.x_skills.len()
        );
        let h = gd.x_hero(100001).expect("xhero 100001 应在表里");
        assert!((1..=7).contains(&h.realm), "realm 越界: {}", h.realm);
        assert!((0..=4).contains(&h.element), "element 越界: {}", h.element);
        let s = gd
            .x_skill(200001)
            .or_else(|| gd.x_skills.values().next())
            .expect("至少一条 xskill");
        assert!((0..=4).contains(&s.kind), "skill kind 越界: {}", s.kind);
    }
}
