// 公会关系（631/632/2131）


use super::*;

// 公会关系（631/632/2131）与官员（110/122/123/124）
// ---------------------------------------------------------------------------

/// 设置关系。规则与客户端一致：友好/敌对各最多 5 个、同一目标 10 分钟内
/// 不能重复改、不能对自己设置。返回 Err 时是给玩家看的短文案。
pub fn set_relation(
    data_dir: &str,
    gid: i32,
    target: i32,
    kind: u8,
    now: u64,
) -> Result<(), &'static str> {
    if gid <= 0 {
        return Err("未加入公会");
    }
    if target <= 0 || target == gid {
        return Err("目标公会无效");
    }
    if kind > 2 {
        return Err("关系类型无效");
    }
    let mut s = store(data_dir);
    if !s.guilds.iter().any(|g| g.id == target) {
        return Err("目标公会不存在");
    }
    let list = s.relations.entry(gid).or_default();
    // 同一目标的 10 分钟冷却（含取消关系）。
    if let Some(old) = list.iter().find(|r| r.target == target) {
        if now < old.set_at + 600 {
            return Err("关系变更冷却中");
        }
    }
    if kind == 0 {
        list.retain(|r| r.target != target);
    } else {
        if list.iter().filter(|r| r.kind == kind).count() >= 5
            && !list.iter().any(|r| r.target == target && r.kind == kind)
        {
            return Err("该类型关系已达上限");
        }
        if let Some(old) = list.iter_mut().find(|r| r.target == target) {
            old.kind = kind;
            old.set_at = now;
        } else {
            list.push(Relation { target, kind, set_at: now });
        }
    }
    s.save();
    Ok(())
}

pub fn relations_of(data_dir: &str, gid: i32) -> Vec<Relation> {
    store(data_dir)
        .relations
        .get(&gid)
        .cloned()
        .unwrap_or_default()
}

/// 任意方向敌对都算敌对（客户端只看己方地图，但服务端战斗资格要双向可判）。
pub fn hostile_between(data_dir: &str, a: i32, b: i32) -> bool {
    if a <= 0 || b <= 0 || a == b {
        return false;
    }
    let s = store(data_dir);
    let one = |g: i32, t: i32| {
        s.relations
            .get(&g)
            .map(|v| v.iter().any(|r| r.target == t && r.kind == 2))
            .unwrap_or(false)
    };
    one(a, b) || one(b, a)
}

/// 2131 / 登录 userGameInfo[4] 的关系数组：每项
/// `{id, target_union_id, relationship, next_time, union_name}`。
pub fn relations_json(data_dir: &str, gid: i32) -> String {
    if gid <= 0 {
        return "[]".to_string();
    }
    let s = store(data_dir);
    let rel = s.relations.get(&gid).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for r in rel {
        let name = s
            .guilds
            .iter()
            .find(|g| g.id == r.target)
            .map(|g| g.name.clone())
            .unwrap_or_default();
        out.push(format!(
            "{{\"id\":{},\"target_union_id\":{},\"relationship\":{},\"next_time\":{},\"union_name\":\"{}\"}}",
            gid * 1000 + r.target,
            r.target,
            r.kind,
            r.set_at + 600,
            esc(&name)
        ));
    }
    format!("[{}]", out.join(","))
}
