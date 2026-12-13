"""S38：501/502 → arms/profile.rs；871/872 → arms/progress.rs。"""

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

c, a, end = locate(lines, "            501 => {", "            ", ["guild_number::set_base"])
print(f"501: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "            // 个人介绍 501 → `exec/arms/profile.rs::set_intro`（S38）。",
    "            501 => {",
    "                let (r, refresh) = crate::exec::arms::profile::set_intro(cfg, user, peer, &text);",
    "                if refresh { cx.refresh_attr = true; }",
    "                r",
    "            }",
]

c, a, end = locate(lines, "            502 => {", "            ", ["GET_USER_PROFILE"])
print(f"502: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "            // 读个人资料 502 → `exec/arms/profile.rs::get`（S38）。",
    "            502 => crate::exec::arms::profile::get(cfg, user),",
]

c, a, end = locate(lines, "            871 =>", "            ", []) if False else (None, None, None)
# 871 是单行臂
a = next(i for i, l in enumerate(lines) if l.startswith("            871 => crate::game::world::progress_json"))
print(f"871: 行 {a+1}")
c = a
while lines[c - 1].strip().startswith("//"):
    c -= 1
lines[c:a + 1] = [
    "            // 天下大势状态 871 → `exec/arms/progress.rs::info`（S38）。",
    "            871 => crate::exec::arms::progress::info(cfg, user),",
]

c, a, end = locate(lines, "            872 => {", "            ", ["user.res[0] += 200"])
print(f"872: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "            // 天下大势奖励 872 → `exec/arms/progress.rs::reward`（S38）。",
    "            872 => {",
    "                let (r, refresh) = crate::exec::arms::progress::reward(cfg, user, peer, &text);",
    "                if refresh { cx.refresh_attr = true; }",
    "                r",
    "            }",
]

save(lines)
print("done")
