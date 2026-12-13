# S25 收尾：给「协议/表结构里保留、当前链路不读」的字段与常量加 allow(dead_code) + 原因，
# 并在 struct 定义上放一条统一说明（逐字段加会让结构体定义难以阅读）。
import re, os

ROOT = r"E:\f2\fanby\server"

WHY = "// 表/协议保留字段：解析时填充，当前链路不读；删掉会丢原始数据"
STRUCTS = [
    (r"src\game\battle.rs",   "Outcome",  WHY),
    (r"src\game\battle.rs",   "Unit",     WHY),
    (r"src\game\exercise.rs", "ExLevel",  WHY),
    (r"src\game\land.rs",     "LandDef",  WHY),
    (r"src\game\world.rs",    "Progress", WHY),
    (r"src\game\xianxia.rs",  "Unit",     WHY),
    (r"src\load\tables.rs",   "XHero",    WHY),
    (r"src\load\tables.rs",   "XSkill",   WHY),
]
CONSTS = [
    (r"src\flow\fort.rs",  "FORT_UPGRADE_SECONDS", "// 要塞升级：客户端 cmd 未接"),
    (r"src\game\tax.rs",   "TAX_CLEAR_CD_MONEY",   "// 原版数值表：对应功能未接"),
    (r"src\game\tax.rs",   "TAX_FORCE_MONEY",      "// 原版数值表：对应功能未接"),
    (r"src\perm\roles.rs", "OFFICER",              "// 职位常量：现用数字 3/4"),
    (r"src\perm\roles.rs", "OFFICER_2",            "// 职位常量：现用数字 3/4"),
]

def insert_before(path, line_idx, text):
    p = os.path.join(ROOT, path)
    lines = open(p, encoding="utf-8").read().split("\n")
    if any("allow(dead_code)" in l for l in lines[max(0, line_idx - 3):line_idx]):
        return f"已有标注 {path}:{line_idx+1}"
    lines.insert(line_idx, text)
    open(p, "w", encoding="utf-8", newline="\n").write("\n".join(lines))
    return f"标注 {os.path.basename(path)}:{line_idx+1}"

for rel, name, why in STRUCTS:
    p = os.path.join(ROOT, rel)
    lines = open(p, encoding="utf-8").read().split("\n")
    target = None
    for i, ln in enumerate(lines):
        if re.match(r"^(pub(?:\(crate\))?\s+)?struct\s+" + re.escape(name) + r"\b", ln):
            target = i
            break
    if target is None:
        print("找不到 struct", rel, name); continue
    # 插在 derive/文档注释之前
    k = target
    while k > 0 and lines[k - 1].lstrip().startswith(("#[", "///", "//")):
        k -= 1
    print(insert_before(rel, k, "#[allow(dead_code)] " + why))

for rel, name, why in CONSTS:
    p = os.path.join(ROOT, rel)
    lines = open(p, encoding="utf-8").read().split("\n")
    target = None
    for i, ln in enumerate(lines):
        if re.match(r"^(pub(?:\(crate\))?\s+)?const\s+" + re.escape(name) + r"\b", ln):
            target = i
            break
    if target is None:
        print("找不到 const", rel, name); continue
    k = target
    while k > 0 and lines[k - 1].lstrip().startswith(("///", "//")):
        k -= 1
    print(insert_before(rel, k, "#[allow(dead_code)] " + why))
