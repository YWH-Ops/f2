// 存储读写：GuildStore + guilds.txt/user_guild.txt 读写

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::fs;

use super::*;

// ---------------------------------------------------------------------------
// 存储读写
// ---------------------------------------------------------------------------

pub(crate) fn guilds_path(data_dir: &str) -> String {
    format!("{data_dir}/guilds.txt")
}
pub(crate) fn user_guild_path(data_dir: &str) -> String {
    format!("{data_dir}/user_guild.txt")
}
pub(crate) fn relations_path(data_dir: &str) -> String {
    format!("{data_dir}/guild_relations.txt")
}
pub(crate) fn applies_path(data_dir: &str) -> String {
    format!("{data_dir}/guild_applies.txt")
}

pub(crate) fn seed_guilds() -> Vec<Guild> {
    SEED_GUILDS
        .iter()
        .enumerate()
        .map(|(i, (name, leader, uid, level, notice, region, power))| {
            let members = vec![
                GuildMember {
                    uid: *uid,
                    name: (*leader).to_string(),
                    position: 1,
                    donate: 12000,
                    donate_weekly: 2400,
                    power: *power / 3,
                    region: *region,
                    country: "CN".into(),
                },
                GuildMember {
                    uid: uid + 1000,
                    name: format!("{leader}·副手"),
                    position: 2,
                    donate: 8600,
                    donate_weekly: 1500,
                    power: *power / 5,
                    region: *region,
                    country: "CN".into(),
                },
                GuildMember {
                    uid: uid + 2000,
                    name: format!("{leader}·同伴"),
                    position: 0,
                    donate: 3200,
                    donate_weekly: 600,
                    power: *power / 8,
                    region: *region,
                    country: "CN".into(),
                },
            ];
            Guild {
                id: (i as i32) + 1,
                name: (*name).to_string(),
                leader_uid: *uid,
                leader_name: (*leader).to_string(),
                level: *level,
                exp: (*level as u32).saturating_sub(1) * 300,
                notice: (*notice).to_string(),
                region: *region,
                power: *power,
                apply_state: true,
                language: "zh".into(),
                npc_city_count: (i as u32) % 3,
                members,
            }
        })
        .collect()
}

impl GuildStore {
    pub(crate) fn load(data_dir: &str) -> GuildStore {
        let mut guilds = Vec::new();
        let text = fs::read_to_string(guilds_path(data_dir)).unwrap_or_default();
        for line in text.lines() {
            let l = line.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 11 {
                continue;
            }
            // 表头/坏行兜底：id 必须是正整数，否则会把「name/leader_name」
            // 这类表头字面量当成一个 id=0 的空公会。
            let id = match f[0].trim().parse::<i32>() {
                Ok(v) if v > 0 => v,
                _ => continue,
            };
            let members = f
                .get(11)
                .unwrap_or(&"")
                .split(';')
                .filter_map(|m| {
                    let p: Vec<&str> = m.split(':').collect();
                    if p.len() < 7 {
                        return None;
                    }
                    Some(GuildMember {
                        uid: p[0].parse().ok()?,
                        name: p[1].to_string(),
                        position: p[2].parse().unwrap_or(0),
                        donate: p[3].parse().unwrap_or(0),
                        donate_weekly: p[4].parse().unwrap_or(0),
                        power: p[5].parse().unwrap_or(0),
                        region: p[6].parse().unwrap_or(1),
                        country: p.get(7).unwrap_or(&"CN").to_string(),
                    })
                })
                .collect();
            guilds.push(Guild {
                id,
                name: f[1].to_string(),
                leader_uid: f[2].parse().unwrap_or(0),
                leader_name: f[3].to_string(),
                level: f[4].parse().unwrap_or(1),
                exp: f[5].parse().unwrap_or(0),
                notice: f[6].to_string(),
                region: f[7].parse().unwrap_or(1),
                power: f[8].parse().unwrap_or(0),
                apply_state: f[9].trim() != "0",
                language: f[10].to_string(),
                npc_city_count: f.get(12).and_then(|v| v.parse().ok()).unwrap_or(0),
                members,
            });
        }
        if guilds.is_empty() {
            guilds = seed_guilds();
        }
        let mut my_guild = HashMap::new();
        for line in fs::read_to_string(user_guild_path(data_dir))
            .unwrap_or_default()
            .lines()
        {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() >= 2 {
                if let Ok(gid) = f[1].parse::<i32>() {
                    my_guild.insert(f[0].to_string(), gid);
                }
            }
        }
        // 公会关系：gid \t target \t kind \t set_at
        let mut relations: HashMap<i32, Vec<Relation>> = HashMap::new();
        for line in fs::read_to_string(relations_path(data_dir))
            .unwrap_or_default()
            .lines()
        {
            let l = line.split('#').next().unwrap_or("").trim();
            if l.is_empty() {
                continue;
            }
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 3 {
                continue;
            }
            let (Ok(gid), Ok(target), Ok(kind)) = (
                f[0].trim().parse::<i32>(),
                f[1].trim().parse::<i32>(),
                f[2].trim().parse::<u8>(),
            ) else {
                continue;
            };
            let set_at = f.get(3).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
            relations
                .entry(gid)
                .or_default()
                .push(Relation { target, kind, set_at });
        }
        // 入会申请：gid \t account \t uid \t name \t power \t region \t time
        let mut applies: Vec<Apply> = Vec::new();
        for line in fs::read_to_string(applies_path(data_dir))
            .unwrap_or_default()
            .lines()
        {
            let l = line.split('#').next().unwrap_or("").trim();
            if l.is_empty() {
                continue;
            }
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 7 {
                continue;
            }
            let Ok(gid) = f[0].trim().parse::<i32>() else {
                continue;
            };
            applies.push(Apply {
                guild_id: gid,
                account: f[1].to_string(),
                uid: f[2].trim().parse().unwrap_or(0),
                name: f[3].to_string(),
                power: f[4].trim().parse().unwrap_or(0),
                region: f[5].trim().parse().unwrap_or(0),
                time: f[6].trim().parse().unwrap_or(0),
            });
        }
        GuildStore { data_dir: data_dir.to_string(), guilds, my_guild, relations, applies }
    }

    pub(crate) fn save(&self) {
        let mut out = String::from(
            "# id\tname\tleader_uid\tleader_name\tlevel\texp\tnotice\tregion\tpower\tapply_state\tlanguage\tmembers\tnpc_city_count\n",
        );
        for g in &self.guilds {
            let members = g
                .members
                .iter()
                .map(|m| {
                    format!(
                        "{}:{}:{}:{}:{}:{}:{}:{}",
                        m.uid, clean_tsv(&m.name), m.position, m.donate, m.donate_weekly, m.power, m.region, m.country
                    )
                })
                .collect::<Vec<_>>()
                .join(";");
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                g.id,
                clean_tsv(&g.name),
                g.leader_uid,
                clean_tsv(&g.leader_name),
                g.level,
                g.exp,
                clean_tsv(&g.notice),
                g.region,
                g.power,
                if g.apply_state { 1 } else { 0 },
                g.language,
                members,
                g.npc_city_count,
            ));
        }
        let _ = fs::write(guilds_path(&self.data_dir), out);
        let mut ug = String::from("# account\tguild_id\n");
        for (acct, gid) in &self.my_guild {
            if *gid > 0 {
                ug.push_str(&format!("{acct}\t{gid}\n"));
            }
        }
        let _ = fs::write(user_guild_path(&self.data_dir), ug);
        // 公会关系
        let mut rel = String::from("# guild_id\ttarget_guild\tkind(1友好/2敌对)\tset_at\n");
        let mut gids: Vec<&i32> = self.relations.keys().collect();
        gids.sort();
        for gid in gids {
            for r in &self.relations[gid] {
                rel.push_str(&format!("{}\t{}\t{}\t{}\n", gid, r.target, r.kind, r.set_at));
            }
        }
        let _ = fs::write(relations_path(&self.data_dir), rel);
        // 入会申请
        let mut ap = String::from("# guild_id\taccount\tuid\tname\tpower\tregion\ttime\n");
        for a in &self.applies {
            ap.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                a.guild_id,
                a.account,
                a.uid,
                clean_tsv(&a.name),
                a.power,
                a.region,
                a.time
            ));
        }
        let _ = fs::write(applies_path(&self.data_dir), ap);
    }

    pub(crate) fn my_guild_id(&self, u: &UserView) -> i32 {
        self.my_guild.get(&u.account).copied().unwrap_or(0)
    }

    /// 当前账号在本公会的职位（1 会长 2 副会长 3/4 官员 5 指挥官 0 普通/不在会）。
    /// 权限判定统一走 `perm::roles`，这里只负责把职位取出来。
    pub(crate) fn my_position(&self, u: &UserView) -> u32 {
        self.my_guild_ref(u)
            .and_then(|g| g.members.iter().find(|m| m.uid == u.user_id))
            .map(|m| m.position)
            .unwrap_or(0)
    }

    pub(crate) fn my_guild_ref(&self, u: &UserView) -> Option<&Guild> {
        let gid = self.my_guild_id(u);
        self.guilds.iter().find(|g| g.id == gid)
    }

    pub(crate) fn applied(&self, account: &str, gid: i32) -> bool {
        self.applies
            .iter()
            .any(|a| a.account == account && a.guild_id == gid)
    }

    /// 真正解散公会：公会本体、成员绑定、入会申请、外交关系（含别人指向它的）
    /// 一起清；编组/标记/编号在各自文件里，逐个清干净。
    /// 不清的话，`guilds.txt` 里删掉后 `guild_groups.txt`、`guild_marks.txt`
    /// 还留着旧 gid 的数据，下一个拿到同一 gid 的公会会直接看到别人的编组和旗子。
    /// 返回被解散公会的成员 uid（调用方要给这些人推刷新）。
    pub(crate) fn dissolve(&mut self, gid: i32) -> Option<Vec<u32>> {
        let idx = self.guilds.iter().position(|g| g.id == gid)?;
        let guild = self.guilds.remove(idx);
        let uids: Vec<u32> = guild.members.iter().map(|m| m.uid).collect();

        self.my_guild.retain(|_, v| *v != gid);
        self.applies.retain(|a| a.guild_id != gid);
        self.relations.remove(&gid);
        for list in self.relations.values_mut() {
            list.retain(|r| r.target != gid);
        }
        self.save();

        let mut groups = crate::game::guild_group::load(&self.data_dir);
        groups.retain(|g| g.guild_id != gid);
        crate::game::guild_group::save(&self.data_dir, &groups);

        let mut marks = crate::game::guild_mark::load(&self.data_dir);
        marks.retain(|m| m.gid != gid);
        crate::game::guild_mark::save(&self.data_dir, &marks);

        crate::game::guild_number::clear(&self.data_dir, &uids);
        Some(uids)
    }
}

// 每个数据目录一份公会库。原实现是进程级单例 + init(第一个目录)，
// 多区服同进程时第二个区服会读写第一个区服的 guilds.txt。
// 键 = 规范化 data_dir；值为 Box::leak 出来的 'static Mutex，便于继续
// 返回 MutexGuard<'static, _>，调用点不需要改锁的用法。
pub(crate) static STORES: OnceLock<Mutex<HashMap<String, &'static Mutex<GuildStore>>>> = OnceLock::new();

pub(crate) fn norm_dir(data_dir: &str) -> String {
    data_dir.trim_end_matches(['/', '\\']).to_string()
}

pub(crate) fn store(data_dir: &str) -> MutexGuard<'static, GuildStore> {
    let key = norm_dir(data_dir);
    let map = STORES.get_or_init(|| Mutex::new(HashMap::new()));
    let mut m = map.lock().unwrap_or_else(|e| e.into_inner());
    let slot = m.entry(key.clone()).or_insert_with(|| {
        Box::leak(Box::new(Mutex::new(GuildStore::load(&key))))
    });
    slot.lock().unwrap_or_else(|e| e.into_inner())
}

/// 按 guildId 取公会名（pb_user 填 AttrUser.guildName）。登录时缓存到
/// UserCtx.guild_name，避免 pb 层再依赖 data_dir。
pub fn guild_name_of(data_dir: &str, gid: i32) -> Option<String> {
    store(data_dir)
        .guilds
        .iter()
        .find(|g| g.id == gid)
        .map(|g| g.name.clone())
}

/// 读账号所属公会 id（登录时回填 UserCtx.guild_id）。
pub fn guild_id_of(data_dir: &str, account: &str) -> i32 {
    for line in fs::read_to_string(user_guild_path(data_dir))
        .unwrap_or_default()
        .lines()
    {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 2 && f[0] == account {
            return f[1].parse().unwrap_or(0);
        }
    }
    0
}
