// UserCtx 构造、存档 load/save/row

use crate::log::log_line;

use super::*;

impl UserCtx {
    pub fn new() -> Self {
        UserCtx {
            account: String::new(),
            data_dir: "data".into(),
            user_id: 10001,
            // 主界面势力名、战报 attackName 都直接渲染这个字段，默认值要保持中文
            name: "本地领主".into(),
            region: 1,
            city_x: DEFAULT_CITY_X,
            city_y: DEFAULT_CITY_Y,
            guide: 0,
            level: 1,
            has_char: false,
            lands: Vec::new(),
            born: 0,
            deploys: Vec::new(),
            fort_deploys: Vec::new(),
            heroes: Vec::new(),
            skill_value: 1200,
            skills: Vec::new(),
            remove_heroes: Vec::new(),
            remove_skills: Vec::new(),
            banned: false,
            reports_read: 0,
            battles: Vec::new(),
            conscripted: false,
            builds: default_builds(),
            build_job: None,
            res: [RES_INIT; 4],
            nation: false,
            guild_id: 0,
            guild_name: String::new(),
            marches: Vec::new(),
            exercise: crate::game::exercise::ExerciseState::default(),
            tax: crate::game::tax::TaxState::default(),
            diamond: 1000,
            tasks_done: Vec::new(),
        }
    }

    pub fn city_wid(&self) -> i32 {
        self.city_x * 10000 + self.city_y
    }

    // <data_dir>/characters.txt:
    // account \t user_id \t name \t region \t x \t y \t guide \t level \t lands \t deploys \t heroes \t banned \t reports_read
    pub(crate) fn load(&mut self, account: &str, data_dir: &str, cfg: &Config) {
        self.account = account.to_string();
        self.data_dir = data_dir.to_string();
        // 地块覆盖表按区服隔离：本线程后续所有 land_def 都读本服的
        // land_overrides.txt。
        crate::game::land::set_cur_data_dir(data_dir);
        self.diamond = read_diamond(data_dir, account).unwrap_or(1000);
        let text = store::read_chars(&format!("{data_dir}/{CHARS_FILE}"));
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 7 || f[0] != account {
                continue;
            }
            self.user_id = f[1].parse().unwrap_or(self.user_id);
            self.name = f[2].to_string();
            self.region = f[3].parse().unwrap_or(self.region);
            self.city_x = f[4].parse().unwrap_or(self.city_x);
            self.city_y = f[5].parse().unwrap_or(self.city_y);
            self.guide = f[6].parse().unwrap_or(0);
            self.level = f.get(7).and_then(|v| v.parse().ok()).unwrap_or(1);
            self.banned = f.get(11).map(|v| v.trim() == "1").unwrap_or(false);
            // col 13: 已读战报数（cmd 10/11/91 推进；旧档没有该列时默认 0）
            self.reports_read = f.get(12).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
            // col 9: occupied land wids "wid" / "wid:protect_end" /
            // "wid:protect_end:drop_end", ';' separated. 第三段是放弃倒计时的
            // 到期时间（0/缺省 = 正常状态），旧档没有该段时按 0 处理。
            self.lands = f
                .get(8)
                .unwrap_or(&"")
                .split(';')
                .filter_map(|s| {
                    let mut it = s.trim().split(':');
                    let wid: i32 = it.next()?.parse().ok()?;
                    let prot: u32 = it.next().and_then(|p| p.parse().ok()).unwrap_or(0);
                    let del: u32 = it.next().and_then(|p| p.parse().ok()).unwrap_or(0);
                    Some((wid, prot, del))
                })
                // 历史脏数据：早期 AI 把主城格自己也占了一次，lands 里混进
                // city_wid。若不下发时过滤，2008/90005 会先写主城行(city_type=1)
                // 再写领地行(city_type=2)覆盖同一格，客户端 buildingData 把主城
                // 当成普通领地——表现为主城点不出「进入内城」、只给「筑城」。
                .filter(|(wid, _, _)| *wid != self.city_wid())
                .collect();
            self.deploys = f
                .get(9)
                .unwrap_or(&"")
                .split(';')
                .filter_map(|s| {
                    let mut it = s.trim().split(':');
                    let a = it.next()?.parse().ok()?;
                    let b = it.next()?.parse().ok()?;
                    Some((a, b))
                })
                .collect();
            // 旧档把 slot 当成「部队编号 1..3」，新模型是 team*10+pos
            // (1=后排 base / 2=中排 middle / 3=前排 front)。迁移到后排位。
            self.deploys = self
                .deploys
                .iter()
                .map(|(s, h)| if *s > 0 && *s < 10 { (s * 10 + 1, *h) } else { (*s, *h) })
                .collect();
            // 历史脏数据：旧版 AI 编制重排把锁定槽 retain+extend 写了两遍。
            // 同槽只保留第一条（重复条目会让客户端同格画两张卡，还会虚增
            // 编排总分让自愈失效），同一武将重复上阵同理只留第一个槽。
            {
                let mut seen_slot = HashSet::new();
                let mut seen_uid = HashSet::new();
                self.deploys.retain(|(s, h)| seen_slot.insert(*s) && seen_uid.insert(*h));
            }
            self.fort_deploys = load_fort_deploys(data_dir, account);
            self.builds = read_builds(data_dir, account);
            self.build_job = read_build_queue(data_dir, account);
            // 出生时间：新手保护期的起点。旧账号没有记录时按「本次登录」补写，
            // 这样老存档也能立刻拿到 48h 主城保护（否则主城永远没有保护区）。
            self.born = match read_born(data_dir, account) {
                Some(t) => t,
                None => {
                    let now = now_u32();
                    write_born(data_dir, account, now);
                    now
                }
            };
            // 资源存量 / 势力标记：单独文件，登录时读回；没有记录就按初始值
            // 建一份（老存档也能立刻征兵）。
            match read_player_state(data_dir, account) {
                Some((res, nation)) => {
                    self.res = res;
                    self.nation = nation;
                }
                None => {
                    self.res = [RES_INIT; 4];
                    self.nation = false;
                    write_player_state(data_dir, account, &self.res, self.nation);
                }
            }
            // 所属公会：从 user_guild.txt 读回（guild 模块管理的独立文件）。
            // 当前目录的公会库按 data_dir 隔离，多区服不会再串档。
            self.guild_id = crate::game::guild::guild_id_of(data_dir, account);
            self.guild_name = crate::game::guild::guild_name_of(data_dir, self.guild_id).unwrap_or_default();
            // 编组编号兜底重算（最多每分钟一次）：老存档里已有分组但没有编号，
            // 或被手工改乱时，登录即可补齐写进个人介绍。
            maybe_refresh_numbers(data_dir, self.guild_id, unix_now());
            // 训练状态：data/exercise.txt（无记录时保持 default，首次访问
            // 训练功能时按 EX_INIT_ID 初始化）。AI 不玩演武，跳过读盘避免
            // 每次 tick 刷一行 "read_state no record"。
            self.exercise = if account.starts_with("ai_") {
                crate::game::exercise::ExerciseState::default()
            } else {
                crate::game::exercise::read_state(data_dir, account)
            };
            // 税收状态：data/tax.txt（无记录时保持 default）。每日次数/条目
            // 按 GMT0:00 归零，登录时先重置一次。
            self.tax = crate::game::tax::read_state(data_dir, account);
            self.tax.daily_reset(now_u32());
            // col 11: owned heroes; entries ';' separated. Old saves carry
            // "uid:heroId:level:advance:type"; new ones append
            // ":skill:pointLeft:awake:lock:attackAdd:defenceAdd:destroyAdd:intelAdd:speedAdd"
            // （skill_raw 内部用 '|' 分隔技能条目，避免与行分隔符 ';' 冲突）
            let mut dirtied = false;
            // 离线/重启期间到期的设施任务：登录时补结算，否则客户端会一直
            // 停在「升级中 0 秒」而等级永不变化。
            if self.finish_build_if_due(unix_now()) {
                dirtied = true;
            }
            self.heroes = f
                .get(10)
                .unwrap_or(&"")
                .split(';')
                .filter_map(|s| {
                    let parts: Vec<&str> = s.trim().split(':').collect();
                    if parts.len() < 5 {
                        return None;
                    }
                    let nums: Vec<i32> = parts.iter().take(5).map(|p| p.parse().unwrap_or(0)).collect();
                    // 持久化层用 '|' 分隔技能条目（避开行分隔符 ';'），
                    // 还原为客户端 wire 格式 ";" 结尾。
                    let skill = if parts.len() > 5 {
                        let raw = parts[5].replace('|', ";");
                        if raw.ends_with(';') || raw.is_empty() {
                            raw
                        } else {
                            format!("{raw};")
                        }
                    } else {
                        String::new()
                    };
                    // 旧档空技能：客户端进阶面板/材料列表对 heroSkillList[0]
                    // 直接取值，空列表 → TypeError，升阶界面打不开。
                    // 按招募规则补 skill_init 1 级。
                    let skill = if skill.is_empty() {
                        match GameData::get().hero(nums[1]) {
                            Some(b) => format!("{},1;", b.skill_init),
                            None => skill,
                        }
                    } else {
                        skill
                    };
                    Some(Hero {
                        uid: nums[0],
                        hero_id: nums[1],
                        level: nums[2],
                        advance: nums[3],
                        hero_type: nums[4],
                        skill,
                        point_left: parts.get(6).and_then(|p| p.parse().ok()).unwrap_or(0),
                        awake_state: parts.get(7).and_then(|p| p.parse().ok()).unwrap_or(0),
                        lock_state: parts.get(8).and_then(|p| p.parse().ok()).unwrap_or(0),
                        attack_add: parts.get(9).and_then(|p| p.parse().ok()).unwrap_or(0),
                        defence_add: parts.get(10).and_then(|p| p.parse().ok()).unwrap_or(0),
                        destroy_add: parts.get(11).and_then(|p| p.parse().ok()).unwrap_or(0),
                        intel_add: parts.get(12).and_then(|p| p.parse().ok()).unwrap_or(0),
                        speed_add: parts.get(13).and_then(|p| p.parse().ok()).unwrap_or(0),
                        state: parts.get(14).and_then(|p| p.parse().ok()).unwrap_or(0),
                        hp_cur: parts.get(15).and_then(|p| p.parse().ok()).unwrap_or(0),
                        recruit_end: parts.get(16).and_then(|p| p.parse().ok()).unwrap_or(0),
                        wounded: parts.get(17).and_then(|p| p.parse().ok()).unwrap_or(0),
                        recruit_add: parts.get(18).and_then(|p| p.parse().ok()).unwrap_or(0),
                        hurt_end: parts.get(19).and_then(|p| p.parse().ok()).unwrap_or(0),
                        // 体力：旧档没有这一列时按满体力补（老存档里英雄本来就是
                        // 永远满体力，直接沿用比按 0 开始更贴近原体验）。
                        energy: parts
                            .get(20)
                            .and_then(|p| p.parse().ok())
                            .filter(|e| *e >= 0)
                            .unwrap_or(ENERGY_MAX),
                        exp: parts.get(21).and_then(|p| p.parse().ok()).unwrap_or(0),
                        // 旧档没有体力锚点：按登录前 60 秒补，能立刻恢复
                        // 60 点（足够一次要塞驻防的客户端体力校验），但不会满。
                        energy_time: parts
                            .get(22)
                            .and_then(|p| p.parse().ok())
                            .filter(|t| *t > 0)
                            .unwrap_or_else(|| now_u32().saturating_sub(60)),
                    })
                })
                .collect();
            // 非法 hero_type 自愈：存档里可能残留不在
            // {DB_hero.hero_type} ∪ hero_type_availible 里的值（例如
            // 10001 的 uid=1 / 100003 被写成 1，而静态表是 3、可学 3,23,33）。
            // 客户端 SkillItem 的 checkSkillAbleLearnedByHeroType 会因此永远
            // 判「兵种不符」，连本命技能都学不回来，表现为「无法给武将配置技能」。
            // 这里按静态表重置回默认兵系（只影响确实非法的行）。
            let gd = GameData::get();
            for h in self.heroes.iter_mut() {
                let Some(b) = gd.hero(h.hero_id) else { continue };
                let mut allowed = vec![b.hero_type];
                for x in b.hero_type_availible.split(',') {
                    if let Ok(v) = x.trim().parse::<i32>() {
                        allowed.push(v);
                    }
                }
                if !allowed.contains(&h.hero_type) {
                    log_line(&format!(
                        "[fix] {} hero uid={} hid={} hero_type {} -> {}",
                        self.account, h.uid, h.hero_id, h.hero_type, b.hero_type
                    ));
                    h.hero_type = b.hero_type;
                }
            }
            // col 14: 技能经验（旧档缺省 1200）
            self.skill_value = f.get(13).and_then(|v| v.trim().parse().ok()).unwrap_or(1200);
            // col 15: 已研究技能 "uid:skillId:researchNum:learedNum:progress:type;..."
            let skill_col = f.get(14).unwrap_or(&"");
            self.skills = skill_col
                .split(';')
                .filter_map(|s| {
                    let it: Vec<i32> = s.trim().split(':').filter_map(|p| p.parse().ok()).collect();
                    if it.len() == 6 {
                        Some(UserSkill {
                            uid: it[0],
                            skill_id: it[1],
                            research_num: it[2],
                            leared_num: it[3],
                            progress: it[4],
                            skill_type: it[5],
                        })
                    } else {
                        None
                    }
                })
                .collect();
            // col 16: 已领奖任务 "id;id;..."（Tb_task.got_award=1 集合）。
            self.tasks_done = f
                .get(15)
                .map(|c| {
                    c.split(';')
                        .filter_map(|x| x.trim().parse::<i32>().ok())
                        .collect()
                })
                .unwrap_or_default();
            // 旧档（无技能列）补一套基础技能：六个 base skill，researchNum=1，
            // progress=100（可直接研习/学习）。
            if self.skills.is_empty() && skill_col.trim().is_empty() {
                self.seed_base_skills();
                dirtied = true;
            }
            self.has_char = true;
            // 跳过新手指导：login 携带的 newbieGuide >= PHASE_FINISH(15) 后
            // 客户端 NewGuideManager 不再进入（UserData.isNewbieTaskFinished）。
            if skip_guide(cfg) && self.guide < 15 {
                self.guide = 15;
                dirtied = true;
                log_line(&format!(
                    "[skip-guide] account {} guide forced to 15",
                    self.account
                ));
            }
            // 设施等级决定可编队数：旧档里可能存在兵站降级后越界的队伍，
            // 登录时按当前兵站/统帅厅等级撤军，卡片回到卡库（不删除）。
            if self.trim_deploys() > 0 {
                dirtied = true;
            }
            // 同一武将重复上阵去重（抽卡重复卡 + 早期 auto_deploy 只按 uid
            // 去重的脏数据）：只留等级/进阶最高的一张，其余退回卡库自愈。
            if self.dedup_deploys() > 0 {
                dirtied = true;
            }
            // 战报快照：单独存 data/battles.txt。旧档没有快照时按已占土地
            // 合成迁移记录（battleId=占地下标+1，与旧版表行对齐），升级后
            // 战报列表不丢历史；之后每场战斗 append 新记录，battleId 递增。
            self.battles = read_battles(data_dir, account);
            if self.battles.is_empty() && !self.lands.is_empty() {
                let lands = self.lands.clone();
                for (i, (wid, _, _)) in lands.iter().enumerate() {
                    // 合成记录的时间用当前时间：旧档的 protect_end 已不再是
                    // 「占领时刻 + 3600」（占领不再赠免战），不能再反推。
                    let rec = synth_battle_record(self, i as i32 + 1, *wid, now_u32());
                    append_battle(data_dir, &self.account, &rec);
                    self.battles.push(rec);
                }
                log_line(&format!(
                    "[migrate] account {} synthesized {} battle snapshot(s)",
                    account,
                    self.battles.len()
                ));
            }
            // 旧版占领会写 protect_end = 占领时刻 + 3600，客户端扫荡分支
            // （MapSelect_Round，OP_TYPE 4）只看 protect_end_time 是否大于
            // serverTime 就弹 errorTable_218，已占地块永远扫不了。该规则
            // 已删除，这里把旧档残留的时间戳一次性清零；migrations.txt 做
            // 幂等标记，将来若有真实保护来源（坚守/放弃保护等）不会被误清。
            let mig_path = format!("{data_dir}/migrations.txt");
            let migrated = store::read_chars(&mig_path)
                .lines()
                .any(|l| l.trim() == "no_conquer_protect");
            if !migrated {
                let cleared = self.lands.iter().filter(|(_, p, _)| *p > 0).count();
                for l in self.lands.iter_mut() {
                    l.1 = 0;
                }
                let _ = store::update_chars(&mig_path, |cur| {
                    let mut s = cur.to_string();
                    if !s.is_empty() && !s.ends_with('\n') {
                        s.push('\n');
                    }
                    s.push_str("no_conquer_protect\n");
                    s
                });
                if cleared > 0 {
                    dirtied = true;
                    log_line(&format!(
                        "[migrate] account {} cleared {} stale land protect_end (conquer no longer grants truce)",
                        account, cleared
                    ));
                }
            }
            if dirtied {
                self.save(data_dir);
            }
            return;
        }
    }

    // 新账号/新角色的默认技能：六个 base skill（200001-200006，DB_skill 中
    // skill_type=3），researchNum=1，progress=100（视为已完成研究）。
    pub(crate) fn seed_base_skills(&mut self) {
        for (i, id) in [200001, 200002, 200003, 200004, 200005, 200006].iter().enumerate() {
            self.skills.push(UserSkill {
                uid: (i + 1) as i32,
                skill_id: *id,
                research_num: 1,
                leared_num: 0,
                progress: 100,
                skill_type: 3,
            });
        }
    }

    pub(crate) fn save(&self, data_dir: &str) {
        let path = format!("{data_dir}/{CHARS_FILE}");
        store::ensure_chars(&path);
        let row = self.row();
        let account = self.account.clone();
        if !self.account.is_empty() {
            write_builds(data_dir, &self.account, &self.builds);
            write_build_queue(data_dir, &self.account, self.build_job.as_ref());
            crate::game::exercise::write_state(data_dir, &self.account, &self.exercise);
            write_diamond(data_dir, &self.account, self.diamond);
            // 资源存量也是独立文件，**必须在这里落盘**：登录时从 player_state.txt
            // 读回，不写回去就只剩内存里的数（重启/换连接即丢）。S46 实测抓到的
            // 真 bug：`872` 领奖加了 15,000 资源，`53` 建要塞仍被判
            // `res_not_enough`，因为文件里始终是登录时那份旧值。
            write_player_state(data_dir, &self.account, &self.res, self.nation);
        }
        // One locked read-modify-write: the admin UI rewrites the same file
        // from another thread, so a separate read then write would drop
        // whichever side persisted last.
        if let Err(e) = store::update_chars(&path, move |cur| {
            let mut lines: Vec<String> = Vec::new();
            let mut replaced = false;
            for line in cur.lines() {
                let line = line.trim_end();
                let acc = line.split('\t').next().unwrap_or("");
                if !line.trim().is_empty() && !line.starts_with('#') && acc == account {
                    lines.push(row.clone());
                    replaced = true;
                } else {
                    lines.push(line.to_string());
                }
            }
            if !replaced {
                lines.push(row.clone());
            }
            lines.join("\n") + "\n"
        }) {
            log_line(&format!("save FAILED {path}: {e}"));
        }
    }

    pub(crate) fn row(&self) -> String {
        let name = self.name.replace(['\t', '\n', '\r'], " ");
        let lands = self
            .lands
            .iter()
            .map(|(w, p, d)| {
                // 只在有值时补段：wid / wid:protect / wid:protect:drop_end
                if *d > 0 {
                    format!("{w}:{p}:{d}")
                } else if *p > 0 {
                    format!("{w}:{p}")
                } else {
                    w.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(";");
        let deploys = self
            .deploys
            .iter()
            .map(|(s, h)| format!("{s}:{h}"))
            .collect::<Vec<_>>()
            .join(";");
        let heroes = self
            .heroes
            .iter()
            .map(|h| {
                // 技能条目持久化时改用 '|' 分隔，避免与条目的 ';' 冲突。
                let skill_raw = h.skill.replace(';', "|");
                format!(
                    "{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}",
                    h.uid, h.hero_id, h.level, h.advance, h.hero_type, skill_raw, h.point_left, h.awake_state,
                    h.lock_state, h.attack_add, h.defence_add, h.destroy_add, h.intel_add, h.speed_add,
                    h.state, h.hp_cur, h.recruit_end, h.wounded, h.recruit_add, h.hurt_end, h.energy, h.exp,
                    h.energy_time
                )
            })
            .collect::<Vec<_>>()
            .join(";");
        let skills = self
            .skills
            .iter()
            .map(|s| format!("{}:{}:{}:{}:{}:{}", s.uid, s.skill_id, s.research_num, s.leared_num, s.progress, s.skill_type))
            .collect::<Vec<_>>()
            .join(";");
        let tasks_done = self
            .tasks_done
            .iter()
            .map(|t| t.to_string())
            .collect::<Vec<_>>()
            .join(";");
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.account, self.user_id, name, self.region, self.city_x, self.city_y, self.guide, self.level, lands, deploys, heroes,
            if self.banned { "1" } else { "0" },
            self.reports_read,
            self.skill_value,
            skills,
            tasks_done
        )
    }
}
