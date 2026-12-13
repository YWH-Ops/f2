# S25: 清理 dead_code。
#   del  = 已被等价实现取代的死代码（后台/回包里已有同名逻辑），直接删
#   keep = 命令/优化点还没接上的协议面，保留但加 #[allow(dead_code)] + 原因
# 删除只按「顶层 fn/const 起始行 → 同缩进的收尾 }」搬运，不碰其它行。
import os, re, sys

ROOT = r"E:\f2\fanby\server"

DEL = [
    (r"src\exec\reply\world.rs",     "city_elem"),            # 被 city_fields 取代
    (r"src\exec\reply\world.rs",     "land_elem"),            # 被 land_fields 取代
    (r"src\game\guild\members.rs",   "official_rows_json"),   # 110 臂已在 json.rs 内联实现
    (r"src\game\guild\relations.rs", "relation_guilds_json"), # 632 臂已在 json.rs 内联实现
    (r"src\logic\replies.rs",        "mail_detail_reply"),    # 204 走 mail::detail_json
    (r"src\game\battle.rs",          "base36"),               # 旧战报编码残留
    (r"src\game\combat.rs",          "engine_name"),          # 引擎名已有 log 输出
    (r"src\flow\fort.rs",            "esc"),                  # fort 内部残留
]

KEEP = [
    (r"src\flow\fort.rs",            "upgrade_seconds",       "要塞升级：客户端 cmd 未接"),
    (r"src\flow\fort.rs",            "upgrade",               "要塞升级：客户端 cmd 未接"),
    (r"src\flow\fort.rs",            "json_of_guild",         "要塞列表回包：现走 reply::fort_rows_json"),
    (r"src\flow\fort.rs",            "append_log",            "要塞操作日志：日志文件未启用"),
    (r"src\game\mail.rs",            "unread_count",          "未读角标：客户端未发对应 cmd"),
    (r"src\game\world.rs",           "changed_rows_rect",     "心跳增量推城行：性能优化，未启用"),
    (r"src\game\exercise.rs",        "exercise_push",         "训练表推送：现随登录包整表下发"),
    (r"src\game\guild_mark.rs",      "find",                  "按坐标查标记：客户端未发"),
    (r"src\game\guild_mark.rs",      "find_id",               "按 id 查标记：现用 of_guild + 遍历"),
    (r"src\game\guild_group.rs",     "name_of",               "编组名查询：现随列表一起下发"),
    (r"src\game\guild_group.rs",     "group_id_of_uid",       "成员所属编组：客户端未发"),
    (r"src\game\guild\members.rs",   "leader_of",             "会长查询：现用 member_of + position"),
    (r"src\game\guild\members.rs",   "ai_leave_guild",        "AI 退会：AI 侧只建会/入会"),
]

def find_fn(lines, name):
    pat = re.compile(r"^(?:pub(?:\(crate\))?\s+)?fn\s+" + re.escape(name) + r"\b")
    for i, ln in enumerate(lines):
        if pat.match(ln):
            return i
    return None

def fn_end(lines, start):
    # 顶层 fn：收尾行是第 0 列的 }
    for j in range(start + 1, len(lines)):
        if lines[j] == "}":
            return j
    return None

def drop(path, name):
    lines = open(path, encoding="utf-8").read().split("\n")
    i = find_fn(lines, name)
    if i is None:
        return f"跳过 {name}: 找不到"
    j = fn_end(lines, i)
    if j is None:
        return f"跳过 {name}: 找不到收尾"
    # 连同紧贴在上面的文档注释/空行一起去掉
    k = i
    while k > 0 and (lines[k - 1].lstrip().startswith("///") or lines[k - 1].lstrip().startswith("//")):
        k -= 1
    removed = j - k + 1
    del lines[k:j + 1]
    # 收尾后多余空行归一
    while k < len(lines) and k > 0 and lines[k] == "" and lines[k - 1] == "":
        del lines[k]
    open(path, "w", encoding="utf-8", newline="\n").write("\n".join(lines))
    return f"删除 {os.path.basename(path)}::{name} ({removed} 行)"

def annotate(path, name, reason):
    lines = open(path, encoding="utf-8").read().split("\n")
    i = find_fn(lines, name)
    if i is None:
        return f"跳过 {name}: 找不到"
    if any("allow(dead_code)" in l for l in lines[max(0, i - 3):i]):
        return f"已有标注 {name}"
    indent = re.match(r"^\s*", lines[i]).group(0) if False else ""
    lines.insert(i, "#[allow(dead_code)] // " + reason)
    open(path, "w", encoding="utf-8", newline="\n").write("\n".join(lines))
    return f"标注 {os.path.basename(path)}::{name}"

for rel, name in DEL:
    print(drop(os.path.join(ROOT, rel), name))
for rel, name, why in KEEP:
    print(annotate(os.path.join(ROOT, rel), name, why))
