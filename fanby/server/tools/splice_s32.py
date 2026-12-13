"""S32：把 13|14|15（建造/升级/降级）与 16（取消）、19（立即完成）搬出去。

三条臂都在 12 空格缩进区，体内 16 空格。分别断言特征串再写盘。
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

c, a, end = locate(
    lines,
    "            13 | 14 | 15 => {",
    "            ",
    ["build_max_level", "start_build_job", "first % 100"],
)
print(f"13|14|15: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "            // BUILDING_BUILD(13) / UPGRADE(14) / DEGRADE(15) → `exec/arms/build.rs`（S32）。",
    "            13 | 14 | 15 => {",
    "                let (r, refresh) = crate::exec::arms::build::upsert(user, cfg, peer, cmd.cmd_id, &text);",
    "                if refresh { cx.refresh_attr = true; }",
    "                r",
    "            }",
]

c, a, end = locate(lines, "            16 => {", "            ", ["cancel_build_job"])
print(f"16: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "            // 取消建造 16 → `exec/arms/build.rs`（S32）。",
    "            16 => {",
    "                let (r, refresh) = crate::exec::arms::build::cancel(user, cfg);",
    "                if refresh { cx.refresh_attr = true; }",
    "                r",
    "            }",
]

c, a, end = locate(lines, "            19 => {", "            ", ["finish_build_now"])
print(f"19: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "            // 立即完成 19 → `exec/arms/build.rs`（S32）。",
    "            19 => {",
    "                let (r, refresh) = crate::exec::arms::build::finish_now(user, cfg);",
    "                if refresh { cx.refresh_attr = true; }",
    "                r",
    "            }",
]

save(lines)
print("done")
