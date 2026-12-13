"""S34：202/204/208/211 邮件 → exec/arms/mail.rs；22 守军数 → land_pick::militia。"""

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

# 202 是单行臂
a = next(i for i, l in enumerate(lines) if l.startswith("                202 => crate::game::mail::inbox_json"))
print(f"202: 行 {a+1}")
lines[a] = (
    "                // 收件箱 202 → `exec/arms/mail.rs`（S34）。\n"
    "                202 => crate::exec::arms::mail::inbox(cfg, user),"
)

c, a, end = locate(lines, "                204 => {", "                ", ["mark_read", "detail_json"])
print(f"204: 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "                // 邮件已读+详情 204 → `exec/arms/mail.rs`（S34）。",
    "                204 => crate::exec::arms::mail::read(cfg, user, peer, &text),",
]

c, a, end = locate(lines, "                208 => {", "                ", ["mail::claim"])
print(f"208: 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "                // 邮件领取附件 208 → `exec/arms/mail.rs`（S34）。",
    "                208 => crate::exec::arms::mail::claim(cfg, user, peer, &text),",
]

c, a, end = locate(lines, "                211 => {", "                ", ["set_all_read"])
print(f"211: 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "                // 邮件全部已读 211 → `exec/arms/mail.rs`（S34）。",
    "                211 => crate::exec::arms::mail::all_read(cfg, user, peer),",
]

c, a, end = locate(lines, "                22 => {", "                ", ["garrison_count", "npc recruit info"])
print(f"22: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "                // GET_NPC_RECRUIT_INFO_CMD(22) → `exec/arms/land_pick.rs::militia`（S34）。",
    "                22 => crate::exec::arms::land_pick::militia(user, peer, &text),",
]

save(lines)
print("done")
