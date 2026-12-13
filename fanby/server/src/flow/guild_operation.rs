// 公会作战任务（结构化“同盟标记”内容）。
//
// 原版标记只有名称/描述/坐标；这里在其上加一层可机器读取的任务：
// 参与范围、建设范围、要塞数量与等级、队伍门槛、攻击窗口和目标。
// 存储用扁平 TSV，避免给这个无依赖的服务端引入 serde；嵌套字段用分号列表。
use std::fs;

pub const STATE_RECRUITING: u8 = 1;
pub const STATE_PREPARING: u8 = 2;
pub const STATE_WAITING_ATTACK: u8 = 3;
pub const STATE_EXECUTING: u8 = 4;
pub const STATE_SUCCEEDED: u8 = 5;
pub const STATE_FAILED: u8 = 6;
pub const STATE_CANCELLED: u8 = 7;
pub const STATE_EXPIRED: u8 = 8;

pub const KIND_FORT: u8 = 1;
pub const KIND_CITY: u8 = 2;
pub const KIND_PASS: u8 = 3;
pub const KIND_WAR: u8 = 4;

pub const SCOPE_ALL: u8 = 0;
pub const SCOPE_GROUPS: u8 = 1;
pub const SCOPE_MEMBERS: u8 = 2;

#[derive(Clone, Debug, Default)]
pub struct Op {
    pub id: i32,
    pub guild_id: i32,
    pub mark_id: i32,
    pub kind: u8,
    pub creator_uid: u32,
    pub creator_ai: bool,
    pub anchor_wid: i32,
    pub targets: Vec<i32>,
    pub scope: u8,
    pub groups: Vec<i32>,
    pub members: Vec<u32>,
    pub radius: i32,
    pub fort_total: u32,
    pub fort_main: u32,
    pub fort_reserve: u32,
    pub fort_min_level: u32,
    pub allow_existing: bool,
    pub build_deadline: u64,
    pub attack_start: u64,
    pub attack_end: u64,
    pub main_per: u32,
    pub siege_per: u32,
    pub main_total: u32,
    pub siege_total: u32,
    pub min_troops: u32,
    pub min_main_attack: u32,
    pub min_main_intel: u32,
    pub min_main_power: u32,
    pub min_siege: u32,
    pub min_siege_troops: u32,
    pub dual_role: bool,
    pub allow_late_join: bool,
    pub state: u8,
    pub revision: i32,
    pub created_at: u64,
    pub updated_at: u64,
    pub fail_reason: String,
}

fn path(dir: &str) -> String {
    format!("{dir}/guild_operations.txt")
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

fn nums<T: std::str::FromStr + Copy>(s: &str, sep: char) -> Vec<T> {
    s.split(sep)
        .filter_map(|x| x.trim().parse::<T>().ok())
        .collect()
}

fn join_nums<T: std::fmt::Display>(v: &[T], sep: char) -> String {
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(&sep.to_string())
}

fn b01(s: &str) -> bool {
    s.trim() == "1"
}

fn u64_at(f: &[&str], i: usize) -> u64 {
    f.get(i).and_then(|v| v.parse().ok()).unwrap_or(0)
}
fn u32_at(f: &[&str], i: usize) -> u32 {
    f.get(i).and_then(|v| v.parse().ok()).unwrap_or(0)
}
fn i32_at(f: &[&str], i: usize) -> i32 {
    f.get(i).and_then(|v| v.parse().ok()).unwrap_or(0)
}

pub fn load(dir: &str) -> Vec<Op> {
    let Ok(text) = fs::read_to_string(path(dir)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim_end();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 34 {
            continue;
        }
        out.push(Op {
            id: i32_at(&f, 0),
            guild_id: i32_at(&f, 1),
            mark_id: i32_at(&f, 2),
            kind: u32_at(&f, 3).min(255) as u8,
            creator_uid: u32_at(&f, 4),
            creator_ai: b01(f[5]),
            anchor_wid: i32_at(&f, 6),
            targets: nums::<i32>(f[7], ';'),
            scope: u32_at(&f, 8).min(255) as u8,
            groups: nums::<i32>(f[9], ';'),
            members: nums::<u32>(f[10], ';'),
            radius: i32_at(&f, 11),
            fort_total: u32_at(&f, 12),
            fort_main: u32_at(&f, 13),
            fort_reserve: u32_at(&f, 14),
            fort_min_level: u32_at(&f, 15),
            allow_existing: b01(f[16]),
            build_deadline: u64_at(&f, 17),
            attack_start: u64_at(&f, 18),
            attack_end: u64_at(&f, 19),
            main_per: u32_at(&f, 20),
            siege_per: u32_at(&f, 21),
            main_total: u32_at(&f, 22),
            siege_total: u32_at(&f, 23),
            min_troops: u32_at(&f, 24),
            min_main_attack: u32_at(&f, 25),
            min_main_intel: u32_at(&f, 26),
            min_main_power: u32_at(&f, 27),
            min_siege: u32_at(&f, 28),
            min_siege_troops: u32_at(&f, 36),
            dual_role: b01(f[29]),
            allow_late_join: b01(f[30]),
            state: u32_at(&f, 31).min(255) as u8,
            revision: i32_at(&f, 32),
            fail_reason: f[33].to_string(),
            created_at: u64_at(&f, 34),
            updated_at: u64_at(&f, 35),
        });
    }
    out
}

pub fn save(dir: &str, ops: &[Op]) {
    let mut out = String::from(
        "# id\tgid\tmark_id\tkind\tcreator_uid\tcreator_ai\tanchor\ttargets\tscope\tgroups\tmembers\tradius\tfort_total\tfort_main\tfort_reserve\tfort_min_level\tallow_existing\tbuild_deadline\tattack_start\tattack_end\tmain_per\tsiege_per\tmain_total\tsiege_total\tmin_troops\tmin_main_attack\tmin_main_intel\tmin_main_power\tmin_siege\tdual_role\tallow_late_join\tstate\trevision\tfail_reason\tcreated_at\tupdated_at\tmin_siege_troops\n",
    );
    for o in ops {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            o.id, o.guild_id, o.mark_id, o.kind, o.creator_uid, o.creator_ai as u8,
            o.anchor_wid, join_nums(&o.targets, ';'), o.scope, join_nums(&o.groups, ';'),
            join_nums(&o.members, ';'), o.radius, o.fort_total, o.fort_main, o.fort_reserve,
            o.fort_min_level, o.allow_existing as u8, o.build_deadline, o.attack_start,
            o.attack_end, o.main_per, o.siege_per, o.main_total, o.siege_total, o.min_troops,
            o.min_main_attack, o.min_main_intel, o.min_main_power, o.min_siege,
            o.dual_role as u8, o.allow_late_join as u8, o.state, o.revision,
            clean(&o.fail_reason), o.created_at, o.updated_at, o.min_siege_troops
        ));
    }
    let _ = fs::write(path(dir), out);
}

pub fn find(dir: &str, id: i32) -> Option<Op> {
    load(dir).into_iter().find(|o| o.id == id)
}

pub fn for_guild(dir: &str, gid: i32) -> Vec<Op> {
    load(dir)
        .into_iter()
        .filter(|o| o.guild_id == gid)
        .collect()
}

pub fn detach_mark(dir: &str, id: i32) -> bool {
    let mut all = load(dir);
    let Some(o) = all.iter_mut().find(|o| o.id == id) else {
        return false;
    };
    if o.mark_id <= 0 {
        return false;
    }
    o.mark_id = 0;
    o.updated_at = 0;
    save(dir, &all);
    true
}

pub fn by_mark(dir: &str, mark_id: i32) -> Option<Op> {
    let mut rows: Vec<Op> = load(dir)
        .into_iter()
        .filter(|o| o.mark_id == mark_id)
        .collect();
    rows.sort_by_key(|o| o.is_done());
    rows.into_iter().next()
}

pub fn validate(o: &mut Op, now: u64) -> Result<(), &'static str> {
    if o.guild_id <= 0 || o.mark_id <= 0 || o.anchor_wid <= 0 {
        return Err("bad_mark");
    }
    if !(KIND_FORT..=KIND_WAR).contains(&o.kind) {
        return Err("bad_kind");
    }
    if !(1..=40).contains(&o.radius) {
        return Err("bad_radius");
    }
    if o.scope > SCOPE_MEMBERS || (o.scope == SCOPE_GROUPS && o.groups.is_empty())
        || (o.scope == SCOPE_MEMBERS && o.members.is_empty())
    {
        return Err("bad_participants");
    }
    if o.fort_total != o.fort_main + o.fort_reserve {
        return Err("fort_sum");
    }
    if o.fort_total > 0 && !(1..=10).contains(&o.fort_min_level) {
        return Err("fort_level");
    }
    if o.attack_end <= o.attack_start || o.attack_start <= now {
        return Err("bad_time");
    }
    if o.fort_total > 0
        && (o.build_deadline <= now || o.build_deadline > o.attack_start)
    {
        return Err("bad_build_deadline");
    }
    if o.kind != KIND_FORT && o.targets.is_empty() {
        return Err("no_target");
    }
    if o.main_total < o.main_per || o.siege_total < o.siege_per {
        return Err("quota");
    }
    o.revision = o.revision.max(0) + 1;
    o.updated_at = now;
    Ok(())
}

pub fn create(dir: &str, mut o: Op, now: u64) -> Result<Op, &'static str> {
    let mut all = load(dir);
    if all
        .iter()
        .any(|x| x.guild_id == o.guild_id && x.by_mark_id(o.mark_id) && !x.is_done())
    {
        return Err("exists");
    }
    if all
        .iter()
        .filter(|x| x.guild_id == o.guild_id && x.is_active())
        .count()
        >= 2
    {
        return Err("limit");
    }
    o.id = all.iter().map(|x| x.id).max().unwrap_or(0) + 1;
    o.state = STATE_RECRUITING;
    o.created_at = now;
    o.updated_at = now;
    o.revision = 0;
    validate(&mut o, now)?;
    all.push(o.clone());
    save(dir, &all);
    Ok(o)
}

impl Op {
    fn by_mark_id(&self, mark_id: i32) -> bool {
        self.mark_id == mark_id
    }
    pub fn is_active(&self) -> bool {
        matches!(
            self.state,
            STATE_RECRUITING | STATE_PREPARING | STATE_WAITING_ATTACK | STATE_EXECUTING
        )
    }
    pub fn is_done(&self) -> bool {
        matches!(
            self.state,
            STATE_SUCCEEDED | STATE_FAILED | STATE_CANCELLED | STATE_EXPIRED
        )
    }
    pub fn attack_kind(&self) -> bool {
        self.kind != KIND_FORT
    }
    pub fn in_area(&self, wid: i32) -> bool {
        let (ax, ay) = (self.anchor_wid / 10000, self.anchor_wid % 10000);
        let (x, y) = (wid / 10000, wid % 10000);
        (x - ax).abs() <= self.radius && (y - ay).abs() <= self.radius
    }
    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            KIND_FORT => "fort",
            KIND_CITY => "city",
            KIND_PASS => "pass",
            KIND_WAR => "war",
            _ => "unknown",
        }
    }
    pub fn state_name(&self) -> &'static str {
        match self.state {
            STATE_RECRUITING => "recruiting",
            STATE_PREPARING => "preparing",
            STATE_WAITING_ATTACK => "waiting_attack",
            STATE_EXECUTING => "executing",
            STATE_SUCCEEDED => "succeeded",
            STATE_FAILED => "failed",
            STATE_CANCELLED => "cancelled",
            STATE_EXPIRED => "expired",
            _ => "unknown",
        }
    }
    pub fn target_name(&self) -> String {
        self.targets
            .iter()
            .map(|w| format!("({},{})", w / 10000, w % 10000))
            .collect::<Vec<_>>()
            .join("/")
    }
    pub fn local_hhmm(t: u64) -> String {
        let sec = (t + 28_800) % 86_400;
        format!("{:02}:{:02}", sec / 3600, sec % 3600 / 60)
    }
    fn civil_from_days(z: i64) -> (i64, u32, u32) {
        let z = z + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = mp + if mp < 10 { 3 } else { -9 };
        (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
    }
    /// 绝对时间：年月日 + 时分秒，避免裸 HH:MM 需要猜日期。
    pub fn local_stamp(t: u64) -> String {
        if t == 0 {
            return "未设置".to_string();
        }
        let local = t + 28_800;
        let days = (local / 86_400) as i64;
        let sec = local % 86_400;
        let (y, m, d) = Self::civil_from_days(days);
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            y,
            m,
            d,
            sec / 3_600,
            sec % 3_600 / 60,
            sec % 60
        )
    }
    pub fn summary(&self) -> String {
        let mut s = if self.fort_total > 0 {
            format!(
                "{}格内建{}主{}备Lv{}要塞；",
                self.radius, self.fort_main, self.fort_reserve, self.fort_min_level
            )
        } else {
            "无要塞前置；".to_string()
        };
        let who = match self.scope {
            SCOPE_ALL => "全员".into(),
            SCOPE_GROUPS => format!("{}组", self.groups.len()),
            _ => format!("{}人", self.members.len()),
        };
        s.push_str(&format!(
            "{}每{}主力{}攻城；主力{}队单队兵{}",
            who, self.main_per, self.siege_per, self.main_total, self.min_troops
        ));
        if self.min_main_attack > 0 || self.min_main_intel > 0 || self.min_main_power > 0 {
            s.push_str(&format!(
                "攻{}智{}战{}",
                self.min_main_attack, self.min_main_intel, self.min_main_power
            ));
        }
        s.push_str(&format!(
            "；攻城{}队单队兵{}攻城{}；",
            self.siege_total, self.min_siege_troops, self.min_siege
        ));
        if self.kind == KIND_WAR {
            s.push_str(&format!(
                "{} 作战：敌对势力，范围{}格，坐标{}",
                Self::local_stamp(self.attack_start),
                self.radius,
                self.target_name()
            ));
        } else if self.attack_kind() {
            s.push_str(&format!(
                "{} 攻城：单点坐标{}",
                Self::local_stamp(self.attack_start),
                self.target_name()
            ));
        }
        s
    }
    /// 给公会公告 / 联盟频道 / 系统邮件用的多行任务简报。
    /// 不依赖客户端改造，原版界面里就能看到。
    pub fn brief(&self, dir: &str) -> String {
        let (fm, fr) = fort_progress(dir, self);
        let (mt, st) = team_counts(dir, self.id);
        let p = resolve_participants(dir, self).len() as u32;
        let mut s = format!(
            "【作战#{} {}】{}\n要塞 每人主{}/备{} Lv{}，到位 主{}/{}人 备{}/{}人\n队伍 主力{}+攻城{}，已到位{}/{}\n参与 {}，攻击 {} 截止 {}",
            self.id,
            state_zh(self.state),
            self.target_name(),
            self.fort_main,
            self.fort_reserve,
            self.fort_min_level,
            fm,
            p,
            fr,
            p,
            self.main_total,
            self.siege_total,
            mt + st,
            self.main_total + self.siege_total,
            match self.scope {
                SCOPE_ALL => "全体成员".to_string(),
                SCOPE_GROUPS => format!("{} 个分组", self.groups.len()),
                _ => format!("{} 名指定成员", self.members.len()),
            },
            Self::local_hhmm(self.attack_start),
            Self::local_hhmm(self.attack_end),
        );
        s.push_str("\n在「公会标记」里查看进度、绑定队伍/要塞、报名或退出。");
        s
    }
}

pub fn update(dir: &str, mut o: Op, now: u64) -> Result<Op, &'static str> {
    let mut all = load(dir);
    let Some(i) = all.iter().position(|x| x.id == o.id) else {
        return Err("missing");
    };
    if all[i].is_done() {
        return Err("done");
    }
    o.created_at = all[i].created_at;
    o.revision = all[i].revision;
    validate(&mut o, now)?;
    all[i] = o.clone();
    save(dir, &all);
    Ok(o)
}

pub fn set_state(dir: &str, id: i32, state: u8, reason: &str, now: u64) -> bool {
    let mut all = load(dir);
    let Some(o) = all.iter_mut().find(|o| o.id == id) else {
        return false;
    };
    if o.state == state && o.fail_reason == reason {
        return false;
    }
    o.state = state;
    o.fail_reason = clean(reason);
    o.updated_at = now;
    save(dir, &all);
    true
}

// ---------------------------------------------------------------------------
// 参与规则解析。全体/分组按当前成员动态解析，指定成员按 uid 列表。
// ---------------------------------------------------------------------------
pub fn resolve_participants(dir: &str, o: &Op) -> Vec<u32> {
    let members = crate::game::guild::members_of(dir, o.guild_id);
    let mut out: Vec<u32> = match o.scope {
        SCOPE_ALL => members.iter().map(|m| m.uid).collect(),
        SCOPE_GROUPS => {
            let mut uids = Vec::new();
            for g in &o.groups {
                uids.extend(crate::game::guild_group::member_uids(dir, o.guild_id, *g));
            }
            uids
        }
        _ => o.members.clone(),
    };
    out.retain(|u| members.iter().any(|m| m.uid == *u));
    out.retain(|u| !is_opted_out(dir, o.id, *u));
    out.sort_unstable();
    out.dedup();
    out
}

pub fn is_participant(dir: &str, o: &Op, uid: u32) -> bool {
    resolve_participants(dir, o).contains(&uid)
}

fn optout_path(dir: &str) -> String {
    format!("{dir}/guild_op_optout.txt")
}

fn optout_rows(dir: &str) -> Vec<(i32, u32)> {
    let Ok(text) = fs::read_to_string(optout_path(dir)) else {
        return Vec::new();
    };
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 2).then(|| (i32_at(&f, 0), u32_at(&f, 1)))
        })
        .collect()
}

pub fn is_opted_out(dir: &str, op_id: i32, uid: u32) -> bool {
    optout_rows(dir).iter().any(|(o, u)| *o == op_id && *u == uid)
}

/// 成员主动退出：只影响本人，不改变任务的全体/分组口径。
pub fn set_optout(dir: &str, op_id: i32, uid: u32, out: bool) {
    let mut rows = optout_rows(dir);
    if out {
        if rows.iter().any(|(o, u)| *o == op_id && *u == uid) {
            return;
        }
        rows.push((op_id, uid));
    } else {
        rows.retain(|(o, u)| !(*o == op_id && *u == uid));
    }
    let mut text = String::from("# op_id\tuid\n");
    for (o, u) in rows {
        text.push_str(&format!("{o}\t{u}\n"));
    }
    let _ = fs::write(optout_path(dir), text);
}

/// 目标是否已经归本公会：城/关隘查 world 城状态，普通地块查地主所属公会。
pub fn target_owned(dir: &str, gid: i32, wid: i32) -> bool {
    if crate::game::world::is_city(wid) {
        return crate::game::world::state(dir, wid).owner == gid;
    }
    crate::logic::land_owner(dir, wid)
        .and_then(|(account, _)| crate::game::guild::guild_of_account(dir, &account))
        .map(|g| g.id == gid)
        .unwrap_or(false)
}

fn final_state(state: u8) -> bool {
    matches!(
        state,
        STATE_SUCCEEDED | STATE_FAILED | STATE_CANCELLED | STATE_EXPIRED
    )
}

/// 由当前要塞/队伍进度与目标归属推导状态。纯函数，便于 tick 与查询复用。
pub fn derive_state(dir: &str, o: &Op, now: u64) -> u8 {
    if final_state(o.state) {
        return o.state;
    }
    let owned = o.targets.iter().any(|w| target_owned(dir, o.guild_id, *w));
    if owned && o.kind != KIND_FORT {
        return STATE_SUCCEEDED;
    }
    if o.attack_end > 0 && now > o.attack_end {
        return STATE_FAILED;
    }
    if o.attack_start > 0 && now >= o.attack_start {
        return STATE_EXECUTING;
    }
    let (fm, fr) = fort_progress(dir, o);
    let (mt, st) = team_counts(dir, o.id);
    // 每成员口径：主/备配额按人算，全体参与成员都达标才算要塞就绪。
    let p = resolve_participants(dir, o).len() as u32;
    let forts_ok = o.fort_total == 0 || (p > 0 && fm >= p && fr >= p);
    let teams_ok = mt >= o.main_total && st >= o.siege_total;
    if forts_ok && teams_ok {
        return STATE_WAITING_ATTACK;
    }
    if o.build_deadline > 0 && now > o.build_deadline {
        return STATE_EXPIRED;
    }
    STATE_PREPARING
}

/// 推进公会所有未结束任务；状态变化写事件流，供推送/战报使用。
pub fn refresh_all(dir: &str, now: u64) -> Vec<(i32, u8, u8)> {    let all = load(dir);
    let mut changed = Vec::new();
    for o in all.iter().filter(|o| !final_state(o.state)) {
        let next = derive_state(dir, o, now);
        if next != o.state {
            set_state(dir, o.id, next, "", now);
            event(
                dir,
                o.id,
                o.creator_uid,
                "state",
                &format!("{}=>{}", o.state_name(), state_name(next)),
                now,
            );
            changed.push((o.id, o.state, next));
        }
    }
    changed
}

static LAST_REFRESH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// AI 每 tick 都会调用，做 15 秒节流，避免几百个 AI 反复读写任务表。
pub fn refresh_throttled(dir: &str, now: u64) -> bool {
    let last = LAST_REFRESH.load(std::sync::atomic::Ordering::Relaxed);
    if now < last || now - last < 15 {
        return false;
    }
    LAST_REFRESH.store(now, std::sync::atomic::Ordering::Relaxed);
    !refresh_all(dir, now).is_empty()
}

pub fn state_name(state: u8) -> &'static str {
    match state {
        STATE_RECRUITING => "recruiting",
        STATE_PREPARING => "preparing",
        STATE_WAITING_ATTACK => "waiting_attack",
        STATE_EXECUTING => "executing",
        STATE_SUCCEEDED => "succeeded",
        STATE_FAILED => "failed",
        STATE_CANCELLED => "cancelled",
        STATE_EXPIRED => "expired",
        _ => "unknown",
    }
}

pub fn state_zh(state: u8) -> &'static str {
    match state {
        STATE_RECRUITING => "招募",
        STATE_PREPARING => "备战",
        STATE_WAITING_ATTACK => "待攻",
        STATE_EXECUTING => "进攻中",
        STATE_SUCCEEDED => "完成",
        STATE_FAILED => "失败",
        STATE_CANCELLED => "取消",
        STATE_EXPIRED => "过期",
        _ => "未知",
    }
}

// ---------------------------------------------------------------------------
// 增强请求解析：621/623 第 4 个参数是任务对象。旧客户端只有三元组，
// 这里只在检测到对象时覆盖默认值。
// ---------------------------------------------------------------------------
fn object_part(text: &str) -> Option<&str> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    (end > start).then(|| &text[start..=end])
}

fn raw_field<'a>(obj: &'a str, key: &str) -> Option<&'a str> {
    // 必须连同冒号一起匹配：否则 `"scope":"groups"` 里的值会被当成 `groups` 键。
    let pat = format!("\"{key}\":");
    let at = obj.find(&pat)?;
    let rest = obj[at + pat.len()..].trim_start();
    let bytes = rest.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for (i, b) in bytes.iter().enumerate() {
        match *b {
            b'"' if !esc => in_str = !in_str,
            b'\\' if in_str => esc = !esc,
            b'{' | b'[' if !in_str => depth += 1,
            b'}' | b']' if !in_str => {
                if depth == 0 {
                    return Some(rest[..i].trim());
                }
                depth -= 1;
            }
            b',' if !in_str && depth == 0 => return Some(rest[..i].trim()),
            _ => {}
        }
        if *b != b'\\' {
            esc = false;
        }
    }
    Some(rest.trim())
}

fn f_int(obj: &str, key: &str, def: i64) -> i64 {
    raw_field(obj, key)
        .and_then(|v| v.trim_matches('"').parse().ok())
        .unwrap_or(def)
}
fn f_bool(obj: &str, key: &str, def: bool) -> bool {
    raw_field(obj, key)
        .map(|v| v == "1" || v == "true")
        .unwrap_or(def)
}
fn f_str(obj: &str, key: &str) -> Option<String> {
    raw_field(obj, key).map(|v| v.trim().trim_matches('"').to_string())
}
fn f_list(obj: &str, key: &str) -> Vec<i64> {
    raw_field(obj, key)
        .map(|v| {
            v.trim()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .split(',')
                .filter_map(|x| x.trim().trim_matches('"').parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// 旧客户端只有 `[wid,title,content]`；增强请求第 4 个参数带任务键。
pub fn is_enhanced(text: &str) -> bool {
    object_part(text).is_some()
        && ["\"kind\"", "\"radius\"", "\"fort_total\"", "\"scope\""]
            .iter()
            .any(|k| text.contains(k))
}

/// 用增强请求对象覆盖 base。没有对象就原样返回（旧客户端路径）。
pub fn apply_request(base: &mut Op, text: &str, now: u64) {    let Some(obj) = object_part(text) else {
        return;
    };
    if let Some(k) = f_str(&obj, "kind") {
        base.kind = match k.as_str() {
            "fort" | "fort_prepare" => KIND_FORT,
            "pass" | "pass_break" => KIND_PASS,
            "war" | "guild_war" => KIND_WAR,
            _ => KIND_CITY,
        };
    }
    if let Some(s) = f_str(&obj, "scope") {
        base.scope = match s.as_str() {
            "groups" => SCOPE_GROUPS,
            "members" => SCOPE_MEMBERS,
            _ => SCOPE_ALL,
        };
    }
    let tg: Vec<i32> = f_list(&obj, "targets").into_iter().map(|v| v as i32).collect();
    if !tg.is_empty() {
        base.targets = tg;
    }
    let gr: Vec<i32> = f_list(&obj, "groups").into_iter().map(|v| v as i32).collect();
    if !gr.is_empty() {
        base.groups = gr;
    }
    let mb: Vec<u32> = f_list(&obj, "members").into_iter().map(|v| v as u32).collect();
    if !mb.is_empty() {
        base.members = mb;
    }
    base.radius = f_int(&obj, "radius", base.radius as i64).clamp(1, 40) as i32;
    base.fort_total = f_int(&obj, "fort_total", base.fort_total as i64).max(0) as u32;
    base.fort_main = f_int(&obj, "fort_main", base.fort_main as i64).max(0) as u32;
    base.fort_reserve = f_int(&obj, "fort_reserve", base.fort_reserve as i64).max(0) as u32;
    base.fort_min_level = f_int(&obj, "fort_min_level", base.fort_min_level.max(1) as i64)
        .clamp(1, 10) as u32;
    base.allow_existing = f_bool(&obj, "allow_existing", base.allow_existing);
    base.build_deadline = f_int(&obj, "build_deadline", base.build_deadline as i64).max(0) as u64;
    base.attack_start = f_int(&obj, "attack_start", base.attack_start as i64).max(0) as u64;
    base.attack_end = f_int(&obj, "attack_end", base.attack_end as i64).max(0) as u64;
    base.main_per = f_int(&obj, "main_per", base.main_per as i64).max(0) as u32;
    base.siege_per = f_int(&obj, "siege_per", base.siege_per as i64).max(0) as u32;
    base.main_total = f_int(&obj, "main_total", base.main_total as i64).max(0) as u32;
    base.siege_total = f_int(&obj, "siege_total", base.siege_total as i64).max(0) as u32;
    base.min_troops = f_int(&obj, "min_troops", base.min_troops as i64).max(0) as u32;
    base.min_main_attack =
        f_int(&obj, "min_main_attack", base.min_main_attack as i64).max(0) as u32;
    base.min_main_intel =
        f_int(&obj, "min_main_intel", base.min_main_intel as i64).max(0) as u32;
    base.min_main_power =
        f_int(&obj, "min_main_power", base.min_main_power as i64).max(0) as u32;
    base.min_siege = f_int(&obj, "min_siege", base.min_siege as i64).max(0) as u32;
    base.min_siege_troops =
        f_int(&obj, "min_siege_troops", base.min_troops as i64).max(0) as u32;
    base.dual_role = f_bool(&obj, "dual_role", base.dual_role);
    base.allow_late_join = f_bool(&obj, "allow_late_join", base.allow_late_join);
    // 缺省时间：原版要塞建造 time_cost = 16200s（4h30m）。作战单必须给足这段建造期，
    // 否则按原版时长根本建不完；攻击窗口放在建造结束后 30 分钟。
    let build_secs = crate::flow::fort::FORT_BUILD_SECONDS;
    if base.attack_start <= now {
        base.attack_start = now + build_secs + 1800;
        base.attack_end = base.attack_start + 1800;
    }
    if base.fort_total > 0 && base.attack_start < now + build_secs + 900 {
        base.attack_start = now + build_secs + 900;
        base.attack_end = base.attack_start + 1800;
    }
    if base.fort_total > 0 && base.build_deadline <= now {
        base.build_deadline = now + build_secs;
    }
}

/// 原生客户端只有标题/描述两个输入框。描述里写 `@OP ...` 即可携带完整任务：
/// `@OP T120890 R10 F2,1 L2 S6,4 N3000 A100 I80 P200 G60 O1:1,2 H2000`
pub fn is_text_request(content: &str) -> bool {
    content.contains("@OP")
}

fn text_kv<'a>(body: &'a str, key: char) -> Option<&'a str> {
    body.split_whitespace()
        .find(|t| t.chars().next() == Some(key))
        .map(|t| &t[1..])
}

fn csv_ints<T: std::str::FromStr + Copy>(s: &str) -> Vec<T> {
    s.split(',')
        .filter_map(|x| x.trim().parse::<T>().ok())
        .collect()
}

fn hhmm_epoch(s: &str, now: u64) -> Option<u64> {
    if s.len() != 4 && s.len() != 6 {
        return None;
    }
    let h: u64 = s[..2].parse().ok()?;
    let m: u64 = s[2..4].parse().ok()?;
    let sec: u64 = if s.len() == 6 { s[4..].parse().ok()? } else { 0 };
    if h > 23 || m > 59 || sec > 59 {
        return None;
    }
    let local = now + 28_800;
    let midnight = (local / 86_400 * 86_400).saturating_sub(28_800);
    let mut t = midnight + h * 3600 + m * 60 + sec;
    if t <= now {
        t += 86_400;
    }
    Some(t)
}

/// Howard Hinnant days_from_civil: 公历日期 -> Unix 天数。
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `Y20261125` + 时分秒 -> 绝对 epoch（UTC+8 本地时间）。已过去则顺延一天。
fn ymd_hms_epoch(s: &str, h: u64, m: u64, sec: u64, now: u64) -> Option<u64> {
    if s.len() != 8 {
        return None;
    }
    let y: i64 = s[..4].parse().ok()?;
    let mo: u32 = s[4..6].parse().ok()?;
    let d: u32 = s[6..8].parse().ok()?;
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || m > 59 || sec > 59 {
        return None;
    }
    let days = days_from_civil(y, mo, d);
    if days < 0 {
        return None;
    }
    let t = days as u64 * 86_400 - 28_800 + h * 3600 + m * 60 + sec;
    if t < 1_000_000_000 || t > 4_000_000_000 {
        return None;
    }
    let mut t = t;
    if t <= now {
        t += 86_400;
    }
    Some(t)
}

pub fn apply_text_request(base: &mut Op, content: &str, now: u64) {
    let Some(at) = content.find("@OP") else {
        return;
    };
    let body = &content[at + 3..];
    if let Some(k) = text_kv(body, 'K') {
        base.kind = match k.trim() {
            "1" => KIND_FORT,
            "3" => KIND_PASS,
            "4" => KIND_WAR,
            _ => KIND_CITY,
        };
    }
    if let Some(t) = text_kv(body, 'T') {
        let v: Vec<i32> = csv_ints(t);
        if !v.is_empty() {
            base.targets = v;
        }
    }
    if base.kind != KIND_FORT && base.targets.is_empty() {
        base.targets = vec![base.anchor_wid];
    }
    if let Some(r) = text_kv(body, 'R').and_then(|v| v.parse::<i32>().ok()) {
        base.radius = r.clamp(1, 40);
    }
    if let Some(f) = text_kv(body, 'F') {
        let v: Vec<u32> = csv_ints(f);
        if v.len() >= 2 {
            base.fort_main = v[0];
            base.fort_reserve = v[1];
            base.fort_total = v[0] + v[1];
        }
    }
    if let Some(l) = text_kv(body, 'L').and_then(|v| v.parse::<u32>().ok()) {
        base.fort_min_level = l.clamp(1, 10);
    }
    if let Some(s) = text_kv(body, 'S') {
        let v: Vec<u32> = csv_ints(s);
        if v.len() >= 2 {
            base.main_total = v[0];
            base.siege_total = v[1];
            // 单队最低门槛只在「该角色确实要出队」时抬到 1；
            // S1,0（1 主队 0 攻城队）不能把 siege_per 抬成 1，
            // 否则 validate 的 quota 校验 0<1 直接误拒（11-27 实测）。
            if v[0] > 0 {
                base.main_per = base.main_per.max(1);
            }
            if v[1] > 0 {
                base.siege_per = base.siege_per.max(1);
            }
        }
    }
    if let Some(k) = text_kv(body, 'K').and_then(|v| v.parse::<u32>().ok()) {
        base.kind = match k {
            1 => KIND_FORT,
            3 => KIND_PASS,
            4 => KIND_WAR,
            _ => KIND_CITY,
        };
    }
    for (k, slot) in [
        ('N', 0usize),
        ('A', 1),
        ('I', 2),
        ('P', 3),
        ('G', 4),
        ('X', 5),
    ] {
        if let Some(v) = text_kv(body, k).and_then(|v| v.parse::<u32>().ok()) {
            match slot {
                0 => base.min_troops = v,
                1 => base.min_main_attack = v,
                2 => base.min_main_intel = v,
                3 => base.min_main_power = v,
                4 => base.min_siege = v,
                _ => base.min_siege_troops = v,
            }
        }
    }
    if let Some(o) = text_kv(body, 'O') {
        let (scope, list) = o.split_once(':').unwrap_or((o, ""));
        base.scope = match scope.trim() {
            "1" => SCOPE_GROUPS,
            "2" => SCOPE_MEMBERS,
            _ => SCOPE_ALL,
        };
        if base.scope == SCOPE_GROUPS {
            base.groups = csv_ints(list);
        } else if base.scope == SCOPE_MEMBERS {
            base.members = csv_ints(list);
        }
    }
    let start = match (text_kv(body, 'Y'), text_kv(body, 'H')) {
        (Some(y), Some(hv)) => {
            let (hh, mm, ss) = if hv.len() == 6 {
                (
                    hv[..2].parse().unwrap_or(0),
                    hv[2..4].parse().unwrap_or(0),
                    hv[4..].parse().unwrap_or(0),
                )
            } else {
                (hv[..2].parse().unwrap_or(0), hv[2..].parse().unwrap_or(0), 0)
            };
            ymd_hms_epoch(y, hh, mm, ss, now)
        }
        (None, Some(hv)) => hhmm_epoch(hv, now),
        _ => None,
    };
    if let Some(h) = start {
        base.attack_start = h;
        base.attack_end = text_kv(body, 'D')
            .and_then(|v| hhmm_epoch(v, base.attack_start))
            .filter(|e| *e > h)
            .unwrap_or(h + 1800);
    }
    if base.fort_total > 0 {
        // 原版要塞建一座要 16200s（4h30m）。开战时间必须留出这段建造期，
        // 否则按原版时长必然建不完，作战单从发布那刻就是废的。
        let need = crate::flow::fort::FORT_BUILD_SECONDS;
        if base.attack_start < now + need + 900 {
            base.attack_start = now + need + 900;
            base.attack_end = base.attack_start + 1800;
        }
        base.build_deadline = text_kv(body, 'B')
            .and_then(|v| hhmm_epoch(v, now))
            .unwrap_or(base.attack_start.saturating_sub(900));
        if base.build_deadline < now + need {
            base.build_deadline = now + need;
        }
    }
}

// ---------------------------------------------------------------------------
// 要塞绑定与队伍绑定。存两张小表，进度按“角色不同且合格”去重。
// ---------------------------------------------------------------------------
fn forts_path(dir: &str) -> String {
    format!("{dir}/guild_op_forts.txt")
}
fn teams_path(dir: &str) -> String {
    format!("{dir}/guild_op_teams.txt")
}

#[derive(Clone, Copy, Debug)]
pub struct FortBind {
    pub op_id: i32,
    pub wid: i32,
    pub role: u8, // 1=main 2=reserve
    pub uid: u32,
}

pub fn fort_binds(dir: &str, op_id: i32) -> Vec<FortBind> {
    let Ok(text) = fs::read_to_string(forts_path(dir)) else {
        return Vec::new();
    };
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 4 && f[0].parse().ok() == Some(op_id)).then(|| FortBind {
                op_id,
                wid: i32_at(&f, 1),
                role: u32_at(&f, 2) as u8,
                uid: u32_at(&f, 3),
            })
        })
        .collect()
}

pub fn bind_fort(dir: &str, op_id: i32, wid: i32, role: u8, uid: u32) -> Result<(), &'static str> {
    let o = find(dir, op_id).ok_or("missing")?;
    if o.fort_total == 0 {
        return Err("no_fort_requirement");
    }
    if !o.in_area(wid) {
        return Err("out_of_area");
    }
    let f = crate::flow::fort::find(dir, wid).ok_or("no_fort")?;
    // 只认「本人建的要塞，建在本人占领的地块上」：敌人的、没占领的都不算。
    if f.owner_uid != uid {
        return Err("not_your_fort");
    }
    if f.state != 1 {
        return Err("fort_building");
    }
    if !lands_by_uid(dir)
        .get(&uid)
        .map(|l| l.contains(&wid))
        .unwrap_or(false)
    {
        return Err("land_not_occupied");
    }
    if (f.level as u32) < o.fort_min_level {
        return Err("fort_level");
    }
    let mut rows = fort_binds(dir, op_id);
    if rows.iter().any(|b| b.wid == wid) {
        return Err("duplicate_fort");
    }
    // 配额按成员算：每人最多绑 主X + 备Y 个自己的要塞。
    let role_count = rows.iter().filter(|b| b.uid == uid && b.role == role).count() as u32;
    let cap = if role == 1 { o.fort_main } else { o.fort_reserve };
    if role_count >= cap {
        return Err("role_full");
    }
    rows.push(FortBind { op_id, wid, role, uid });
    let mut out = String::from("# op_id\twid\trole\tuid\n");
    for b in &rows {
        out.push_str(&format!("{}\t{}\t{}\t{}\n", b.op_id, b.wid, b.role, b.uid));
    }
    let _ = fs::write(forts_path(dir), out);
    Ok(())
}

/// 全服 uid → 已占领地块集合（characters.txt 一次解析）。
pub(crate) fn lands_by_uid(dir: &str) -> std::collections::HashMap<u32, std::collections::HashSet<i32>> {
    let mut out = std::collections::HashMap::new();
    let text = fs::read_to_string(format!("{dir}/characters.txt")).unwrap_or_default();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 9 || f[0].starts_with('#') {
            continue;
        }
        let Ok(uid) = f[1].trim().parse::<u32>() else {
            continue;
        };
        let set = out.entry(uid).or_insert_with(std::collections::HashSet::new);
        for part in f[8].split(';') {
            if let Some(w) = part.split(':').next().and_then(|s| s.parse::<i32>().ok()) {
                set.insert(w);
            }
        }
    }
    out
}

/// 某成员对本任务的有效要塞绑定数 (主, 备)。
/// 有效 = 要塞是本人建的 + 建在本人占领的地块上 + 圈内 + 已建成 + 等级达标。
/// 敌人的要塞、没占领的地上的要塞、圈外「十万八千里」的要塞都不算。
pub fn member_fort_counts(
    dir: &str,
    o: &Op,
    uid: u32,
    lands: &std::collections::HashSet<i32>,
) -> (u32, u32) {
    let mut m = 0;
    let mut r = 0;
    for b in fort_binds(dir, o.id) {
        if b.uid != uid {
            continue;
        }
        let Some(f) = crate::flow::fort::find(dir, b.wid) else {
            continue;
        };
        if f.owner_uid != uid || f.state != 1 {
            continue;
        }
        if (f.level as u32) < o.fort_min_level || !o.in_area(b.wid) {
            continue;
        }
        if !lands.contains(&b.wid) {
            continue;
        }
        if b.role == 1 {
            m += 1;
        } else {
            r += 1;
        }
    }
    (m, r)
}

/// 要塞进度（每成员口径）：(主配额达标成员数, 备配额达标成员数)。
/// 配额按人算：主X备Y = 每个参与成员自己建 X 个主要塞 + Y 个备用要塞。
pub fn fort_progress(dir: &str, o: &Op) -> (u32, u32) {
    if o.fort_total == 0 {
        return (0, 0);
    }
    let lands = lands_by_uid(dir);
    let empty = std::collections::HashSet::new();
    let mut ok_main = 0;
    let mut ok_res = 0;
    for uid in resolve_participants(dir, o) {
        let (m, r) = member_fort_counts(dir, o, uid, lands.get(&uid).unwrap_or(&empty));
        if m >= o.fort_main {
            ok_main += 1;
        }
        if r >= o.fort_reserve {
            ok_res += 1;
        }
    }
    (ok_main, ok_res)
}

#[derive(Clone, Copy, Debug)]
pub struct TeamBind {
    pub op_id: i32,
    pub uid: u32,
    pub team: i32,
    pub role: u8, // 1=main 2=siege
}

pub fn team_binds(dir: &str, op_id: i32) -> Vec<TeamBind> {
    let Ok(text) = fs::read_to_string(teams_path(dir)) else {
        return Vec::new();
    };
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 4 && f[0].parse().ok() == Some(op_id)).then(|| TeamBind {
                op_id,
                uid: u32_at(&f, 1),
                team: i32_at(&f, 2),
                role: u32_at(&f, 3) as u8,
            })
        })
        .collect()
}

pub fn bind_team(dir: &str, op_id: i32, uid: u32, team: i32, role: u8) -> bool {
    let Some(o) = find(dir, op_id) else {
        return false;
    };
    let total_cap = if role == 1 { o.main_total } else { o.siege_total };
    if total_cap == 0 {
        return false;
    }
    let per_cap = if role == 1 { o.main_per.max(1) } else { o.siege_per.max(1) };
    let mut rows = team_binds(dir, op_id);
    if rows.iter().any(|b| b.uid == uid && b.team == team) {
        return false;
    }
    if rows.iter().filter(|b| b.role == role).count() as u32 >= total_cap {
        return false;
    }
    if rows.iter().filter(|b| b.uid == uid && b.role == role).count() as u32 >= per_cap {
        return false;
    }
    rows.push(TeamBind { op_id, uid, team, role });
    let mut out = String::from("# op_id\tuid\tteam\trole\n");
    for b in &rows {
        out.push_str(&format!("{}\t{}\t{}\t{}\n", b.op_id, b.uid, b.team, b.role));
    }
    let _ = fs::write(teams_path(dir), out);
    true
}

pub fn team_counts(dir: &str, op_id: i32) -> (u32, u32) {
    let rows = team_binds(dir, op_id);
    (
        rows.iter().filter(|b| b.role == 1).count() as u32,
        rows.iter().filter(|b| b.role == 2).count() as u32,
    )
}

pub fn json(dir: &str, o: &Op, with_progress: bool) -> String {
    let targets = o.targets.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let groups = o.groups.iter().map(|g| g.to_string()).collect::<Vec<_>>();
    let members = o.members.iter().map(|u| u.to_string()).collect::<Vec<_>>();
    let mut s = format!(
        "{{\"id\":{},\"guild_id\":{},\"mark_id\":{},\"kind\":\"{}\",\"creator_uid\":{},\"creator_ai\":{},\"anchor_wid\":{},\"targets\":[{}],\"scope\":{},\"groups\":[{}],\"members\":[{}],\"radius\":{},\"fort\":{{\"total\":{},\"main\":{},\"reserve\":{},\"min_level\":{},\"allow_existing\":{},\"deadline\":{}}},\"schedule\":{{\"build_deadline\":{},\"attack_start\":{},\"attack_end\":{}}},\"army\":{{\"main_per\":{},\"siege_per\":{},\"main_total\":{},\"siege_total\":{},\"min_troops\":{},\"min_main_attack\":{},\"min_main_intel\":{},\"min_main_power\":{},\"min_siege\":{},\"min_siege_troops\":{},\"dual_role\":{}}},\"allow_late_join\":{},\"state\":\"{}\",\"revision\":{},\"created_at\":{},\"updated_at\":{},\"fail_reason\":\"{}\"",
        o.id,
        o.guild_id,
        o.mark_id,
        o.kind_name(),
        o.creator_uid,
        o.creator_ai as u8,
        o.anchor_wid,
        targets.join(","),
        o.scope,
        groups.join(","),
        members.join(","),
        o.radius,
        o.fort_total,
        o.fort_main,
        o.fort_reserve,
        o.fort_min_level,
        o.allow_existing as u8,
        o.build_deadline,
        o.build_deadline,
        o.attack_start,
        o.attack_end,
        o.main_per,
        o.siege_per,
        o.main_total,
        o.siege_total,
        o.min_troops,
        o.min_main_attack,
        o.min_main_intel,
        o.min_main_power,
        o.min_siege,
        o.min_siege_troops,
        o.dual_role as u8,
        o.allow_late_join as u8,
        o.state_name(),
        o.revision,
        o.created_at,
        o.updated_at,
        esc(&o.fail_reason)
    );
    if with_progress {
        let (fm, fr) = fort_progress(dir, o);
        let (mt, st) = team_counts(dir, o.id);
        s.push_str(&format!(
            ",\"progress\":{{\"forts_main\":{fm},\"forts_reserve\":{fr},\"main_teams\":{mt},\"siege_teams\":{st},\"summary\":\"{}\"}}",
            esc(&o.summary())
        ));
    }
    s.push('}');
    s
}

pub fn events_path(dir: &str) -> String {
    format!("{dir}/guild_operation_events.jsonl")
}

pub fn event(dir: &str, op_id: i32, uid: u32, kind: &str, detail: &str, now: u64) {
    let line = format!(
        "{{\"time\":{now},\"op\":{op_id},\"uid\":{uid},\"event\":\"{}\",\"detail\":\"{}\"}}\n",
        esc(kind),
        esc(detail)
    );
    let _ = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(events_path(dir))
        .and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> String {
        let d = crate::testutil::tmp(&format!("sd_op_{tag}"));
        let _ = fs::create_dir_all(&d);
        crate::game::guild::save_members_for_test(
            d.to_str().unwrap(),
            7,
            &[(100001, "甲", 1), (100002, "乙", 0), (100003, "丙", 0)],
        );
        d.to_str().unwrap().to_string()
    }

    fn base(_dir: &str, mark: i32, now: u64) -> Op {
        Op {
            guild_id: 7,
            mark_id: mark,
            kind: KIND_CITY,
            creator_uid: 100001,
            anchor_wid: 120880,
            targets: vec![120890],
            scope: SCOPE_ALL,
            radius: 10,
            fort_total: 3,
            fort_main: 2,
            fort_reserve: 1,
            fort_min_level: 2,
            allow_existing: true,
            build_deadline: now + 3600,
            attack_start: now + 7200,
            attack_end: now + 9000,
            main_per: 1,
            siege_per: 1,
            main_total: 6,
            siege_total: 4,
            min_troops: 3000,
            min_main_attack: 100,
            min_main_intel: 80,
            min_main_power: 200,
            min_siege: 60,
            min_siege_troops: 3000,
            state: STATE_RECRUITING,
            ..Default::default()
        }
    }

    #[test]
    fn validate_area_and_time() {
        let d = tmp("time");
        let now = 1000;
        let mut o = base(&d, 1, now);
        assert!(validate(&mut o, now).is_ok());
        assert!(o.in_area(120889));
        assert!(!o.in_area(120891 + 1));
        assert!(!o.in_area(120700));
        o.fort_reserve = 0;
        assert_eq!(validate(&mut o, now), Err("fort_sum"));
        o = base(&d, 2, now);
        o.attack_start = now;
        assert_eq!(validate(&mut o, now), Err("bad_time"));
        o = base(&d, 3, now);
        o.radius = 41;
        assert_eq!(validate(&mut o, now), Err("bad_radius"));
        o = base(&d, 4, now);
        o.scope = SCOPE_GROUPS;
        assert_eq!(validate(&mut o, now), Err("bad_participants"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn create_limit_and_scope_resolution() {
        let d = tmp("scope");
        let now = 1000;
        let o = create(&d, base(&d, 11, now), now).unwrap();
        assert_eq!(o.id, 1);
        assert_eq!(resolve_participants(&d, &o), vec![100001, 100002, 100003]);
        let g = crate::game::guild_group::create(&d, 7, "主力组", 100001, &[], now).unwrap();
        crate::game::guild_group::add_member(&d, 7, g.id, 100002);
        let mut o2 = base(&d, 12, now + 10);
        o2.scope = SCOPE_GROUPS;
        o2.groups = vec![g.id];
        let o2 = create(&d, o2, now + 10).unwrap();
        assert_eq!(resolve_participants(&d, &o2), vec![100001, 100002]);
        // 空出活动位，验证指定成员规则
        set_state(&d, o2.id, STATE_CANCELLED, "test", now + 15);
        let mut o3 = base(&d, 13, now + 20);
        o3.scope = SCOPE_MEMBERS;
        o3.members = vec![100003, 999];
        let o3 = create(&d, o3, now + 20).unwrap();
        assert_eq!(resolve_participants(&d, &o3), vec![100003]);
        let o4 = base(&d, 14, now + 30);
        assert_eq!(create(&d, o4, now + 30).err(), Some("limit"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn s10_no_siege_passes_quota() {
        // 11-27 实测回归：S1,0（1 主队 0 攻城队）曾被 siege_per 强制抬成 1，
        // validate 以 0<1 误拒 quota，标记发布永远失败。
        let d = tmp("s10");
        let now = 1_795_800_000; // 2026-11-27 前后，任务时间 Y20261128 在未来
        let mut o = base(&d, 31, now);
        // 真实发布路径从 ..Default::default() 起步（per=0/0），不是 base 夹具。
        o.main_per = 0;
        o.siege_per = 0;
        o.fort_main = 1;
        o.fort_reserve = 0;
        o.fort_total = 1;
        let spec = "@OP T1030874 R10 F1,0 L1 S1,0 N2500 A0 I0 P0 G5 X500 K2 O0 Y20261128 H204500";
        apply_text_request(&mut o, spec, now);
        assert_eq!(o.main_total, 1);
        assert_eq!(o.siege_total, 0);
        assert_eq!(o.main_per, 1);
        assert_eq!(o.siege_per, 0, "攻城队为 0 时 siege_per 必须保持 0");
        assert!(validate(&mut o, now).is_ok(), "S1,0 不应被 quota 误拒");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn state_and_summary() {
        let d = tmp("state");
        let now = 1_000;
        let mut o = base(&d, 21, now);
        o.kind = KIND_PASS;
        o.attack_start = 43_200;
        o.attack_end = 43_200 + 1800;
        let o = create(&d, o, now).unwrap();
        assert!(o.summary().contains("2主1备Lv2"));
        assert!(o.summary().to_string().contains("20:00"));
        assert!(set_state(&d, o.id, STATE_CANCELLED, "leader cancel", now));
        assert_eq!(find(&d, o.id).unwrap().state, STATE_CANCELLED);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn text_request_from_native_description() {
        let d = tmp("text");
        let now = 10_000;
        let g = crate::game::guild_group::create(&d, 7, "主力组", 100001, &[], now).unwrap();
        crate::game::guild_group::add_member(&d, 7, g.id, 100002);
        let content = format!(
            "主力集结 @OP T120890 R12 F2,1 L2 S6,4 N3000 A100 I80 P200 S60 O1:{} H2000",
            g.id
        );
        assert!(is_text_request(&content));
        assert!(is_text_request("@OP攻城"));
        let mut o = base(&d, 41, now);
        apply_text_request(&mut o, &content, now);
        assert_eq!(o.kind, KIND_CITY);
        assert_eq!(o.targets, vec![120890]);
        assert_eq!(o.radius, 12);
        assert_eq!((o.fort_main, o.fort_reserve, o.fort_total), (2, 1, 3));
        assert_eq!((o.main_total, o.siege_total), (6, 4));
        assert_eq!((o.main_per, o.siege_per), (1, 1));
        assert_eq!((o.min_troops, o.min_main_attack, o.min_siege), (3000, 100, 60));
        assert_eq!(o.scope, SCOPE_GROUPS);
        assert_eq!(o.groups, vec![g.id]);
        assert!(o.attack_start > now && o.build_deadline > now);
        assert!(create(&d, o, now).is_ok());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn enhanced_request_and_optout() {        let d = tmp("enh");
        let now = 10_000;
        let g1 = crate::game::guild_group::create(&d, 7, "一队", 100001, &[], now).unwrap();
        let g2 = crate::game::guild_group::create(&d, 7, "二队", 100001, &[], now).unwrap();
        crate::game::guild_group::add_member(&d, 7, g1.id, 100001);
        crate::game::guild_group::add_member(&d, 7, g2.id, 100002);
        let text = format!(r#"[120880,"集结","东门",{{"kind":"pass","scope":"groups","groups":[{},{}],"radius":12,"fort_main":2,"fort_reserve":1,"fort_min_level":2,"main_total":6,"siege_total":4,"min_troops":3000,"min_main_attack":100,"attack_start":27100,"attack_end":28900,"build_deadline":26200}}]"#, g1.id, g2.id);
        assert!(is_enhanced(&text));
        let mut o = base(&d, 31, now);
        apply_request(&mut o, &text, now);
        assert_eq!(o.kind, KIND_PASS);
        assert_eq!(o.scope, SCOPE_GROUPS);
        assert_eq!(o.groups, vec![g1.id, g2.id]);
        assert_eq!(o.radius, 12);
        assert_eq!(o.fort_main + o.fort_reserve, 3);
        assert_eq!(o.attack_start, 27_100);
        let o = create(&d, o, now).unwrap();
        assert_eq!(resolve_participants(&d, &o), vec![100001, 100002]);
        set_optout(&d, o.id, 100002, true);
        assert_eq!(resolve_participants(&d, &o), vec![100001]);

        set_optout(&d, o.id, 100002, false);
        assert_eq!(resolve_participants(&d, &o), vec![100001, 100002]);
        // 建设截止已过且时限内无可执行进度 -> expired
        let mut late = base(&d, 32, now);
        late.attack_start = now + 9_000;
        late.attack_end = now + 10_000;
        late.build_deadline = now - 1;
        late.state = STATE_PREPARING;
        assert_eq!(derive_state(&d, &late, now), STATE_EXPIRED);
        let _ = fs::remove_dir_all(&d);
    }
}



