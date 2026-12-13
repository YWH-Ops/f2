"""S42：301 → arms/recruit.rs；400 → arms/task.rs；1001 → arms/ai_host.rs。"""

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


c, a, end = locate("                301 => {", "                ", ["recruit_one", "CARD_BAG_MAX", "700101"])
print(f"301: 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "                // 抽卡 301 → `exec/arms/recruit.rs::draw`（S42）。",
    "                301 => {",
    "                    let (r, refresh) =",
    "                        crate::exec::arms::recruit::draw(cfg, user, peer, &text);",
    "                    if refresh { cx.refresh_attr = true; }",
    "                    r",
    "                }",
]

c, a, end = locate("                400 => {", "                ", ["task::grant", "[0]"])
print(f"400: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "                // 任务奖励 400 → `exec/arms/task.rs::award`（S42）。",
    "                400 => {",
    "                    let (r, refresh) = crate::exec::arms::task::award(cfg, user, peer, &text);",
    "                    if refresh { cx.refresh_attr = true; }",
    "                    r",
    "                }",
]

c, a, end = locate("                1001 => {", "                ", ["ai::set_host", "handle_ready"])
print(f"1001: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "                // AI 托管开关 1001 → `exec/arms/ai_host.rs::toggle`（S42）。",
    "                1001 => crate::exec::arms::ai_host::toggle(cfg, user, peer, &text),",
]

io.open(P, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("done")
