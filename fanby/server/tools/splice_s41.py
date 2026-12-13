"""S41：2 / 3 → arms/character.rs；641 → arms/nation.rs。"""

import io

P = r"E:\f2\fanby\server\src\exec\dispatch.rs"

lines = io.open(P, encoding="utf-8").read().split("\n")


def locate(head, indent, markers):
    a = next(i for i, l in enumerate(lines) if l == head)
    end = next(i for i in range(a, len(lines)) if lines[i] == indent + "}")
    blk = "\n".join(lines[a:end + 1])
    for m in markers:
        assert m in blk, (head, m)
    c = a
    if lines[c - 1].strip().startswith("//"):
        c -= 1
    return c, a, end


c, a, end = locate("                3 => {", "                ", ["json_string_at", "replies_for"])
print(f"3: 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "                // 改名 3 → `exec/arms/character.rs::rename`（S41）。",
    "                3 => crate::exec::arms::character::rename(cfg, user, &text),",
]

c, a, end = locate("                2 => {", "                ", ["spawn_for_region", "seed_base_skills", "write_born"])
print(f"2: 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "                // 创建角色 2 → `exec/arms/character.rs::create`（S41）。",
    "                2 => crate::exec::arms::character::create(cfg, user, &text),",
]

c, a, end = locate("            641 => {", "            ", ["nine_grid_owned", "write_player_state"])
print(f"641: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "            // 建立势力 641 → `exec/arms/nation.rs::establish`（S41）。",
    "            641 => {",
    "                let (r, created) = crate::exec::arms::nation::establish(cfg, user, peer);",
    "                if created { cx.nation_new = true; }",
    "                r",
    "            }",
]

io.open(P, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("done")
