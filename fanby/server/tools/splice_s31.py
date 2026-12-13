"""S31：把 21（地块面板）、91（战报一键已读）、750|751（税收）三条臂搬出去。

21 与 91 缩进 16 空格、在文件前半段；750|751 缩进 12 空格、在后半段。
三条要分三次切片，每次都断言命中块内容。
"""
import io

P = r"E:\f2\fanby\server\src\exec\dispatch.rs"

def load():
    return io.open(P, encoding="utf-8").read().split("\n")

def save(lines):
    io.open(P, "w", encoding="utf-8", newline="").write("\n".join(lines))

def block(lines, head, marker_list, indent):
    a = next(i for i, l in enumerate(lines) if l == head)
    end = next(i for i in range(a, len(lines)) if lines[i] == indent + "}")
    blk = "\n".join(lines[a:end + 1])
    for marker in marker_list:
        assert marker in blk, (head, marker)
    # 连带上方注释
    c = a
    while lines[c - 1].strip().startswith("//"):
        c -= 1
    return c, a, end

# --- 21 地块面板 ---
lines = load()
c, a, end = block(lines, "                21 => {", ["city_panel", "land_owner_of", "GARRISON_MAX"], "                ")
print(f"21: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "                // 地块面板 21 → `exec/arms/land_pick.rs`（S31）。",
    "                21 => crate::exec::arms::land_pick::field_info(user, cfg, peer, &text),",
]
save(lines)

# --- 91 战报一键已读 ---
lines = load()
c, a, end = block(lines, "            91 => {", ["reports_read", "mark all battle reports read"], "            ")
print(f"91: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "            // SET_BATTLE_REPORT_ALL_READ（一键已读）→ `exec/arms/battle_read.rs`（S31）。",
    "            91 => crate::exec::arms::battle_read::mark_all_read(user, cfg, peer),",
]
save(lines)

# --- 750|751 税收 ---
lines = load()
c, a, end = block(lines, "            750 | 751 => {", ["revenue_info", "Tb_user_revenue", "TAX_CD"], "            ")
print(f"750|751: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "            // 内政税收 750 REVENUE / 751 REVENUE_CLEAR_CD → `exec/arms/tax.rs`（S31）。",
    "            750 | 751 => crate::exec::arms::tax::revenue(s, peer, cfg, user, cmd.cmd_id, &text)?,",
]
save(lines)
print("done")
