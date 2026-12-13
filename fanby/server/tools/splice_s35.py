"""S35：10/11 战报 → exec/arms/report.rs；504 引导 → exec/arms/guide.rs。

注意：每个列表元素只能是一行（S34 的坑：元素里带 \n 会被注释回扫吞掉）。
"""

import io

P = r"E:\f2\fanby\server\src\exec\dispatch.rs"


def load():
    return io.open(P, encoding="utf-8").read().split("\n")


def save(lines):
    io.open(P, "w", encoding="utf-8", newline="").write("\n".join(lines))


def locate(lines, head, indent, markers):
    a = next(i for i, l in enumerate(lines) if l == head)
    end = next(i for i in range(a, len(lines)) if lines[i] == indent + "}")
    blk = "\n".join(lines[a:end + 1])
    for m in markers:
        assert m in blk, (head, m)
    c = a
    while lines[c - 1].strip().startswith("//"):
        c -= 1
    return c, a, end


lines = load()

c, a, end = locate(lines, "                10 => {", "                ", ["reports_read", "battles.last()"])
print(f"10: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "                // 战报列表心跳 10 → `exec/arms/report.rs::list`（S35）。",
    "                10 => crate::exec::arms::report::list(user, cfg),",
]

c, a, end = locate(lines, "                11 => {", "                ", ["reports_read", "json_int_at"])
print(f"11: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "                // 单条战报 11 → `exec/arms/report.rs::detail`（S35）。",
    "                11 => crate::exec::arms::report::detail(user, cfg, &text),",
]

c, a, end = locate(lines, "                504 => {", "                ", ["phase > user.guide", "guide record raw="])
print(f"504: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "                // 引导 checkpoint 504 → `exec/arms/guide.rs::record`（S35）。",
    "                504 => crate::exec::arms::guide::record(user, cfg, peer, &text),",
]

save(lines)
print("done")
