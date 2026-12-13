#!/usr/bin/env python3
"""把 AI 账号彻底重置为「未落地」状态，下次启动由 reconcile 按 ai_plan.txt
重新落地（1 级、0 地、1 张卡、born=现在 → 48h 新手免战），用于观察 AI 真实
成长节奏。人类账号不动。

用法：
    python tools/reset_ai_spawn.py [data_dir]

默认 data_dir = 本脚本上一级目录的 data/。执行前把涉及文件备份为
*.bak_ai_spawn_<时间戳>（ characters.txt / ai_state.txt / player_state.txt /
builds.txt / battles.txt / guilds.txt / union_chat.txt / mail.txt ）。
"""
import sys
import time
from pathlib import Path

DATA = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "data"
ts = time.strftime("%Y%m%d_%H%M%S")
AI_UID_BASE = 200_000


def read(p):
    with open(p, "r", encoding="utf-8", newline="") as f:
        return f.read()


def write(p, text):
    with open(p, "w", encoding="utf-8", newline="") as f:
        f.write(text)


def backup(p):
    b = p.with_name(p.name + ".bak_ai_spawn_" + ts)
    write(b, read(p))
    return b


chars = DATA / "characters.txt"
state = DATA / "ai_state.txt"
player = DATA / "player_state.txt"
builds = DATA / "builds.txt"
battles = DATA / "battles.txt"
guilds = DATA / "guilds.txt"
user_guild = DATA / "user_guild.txt"
chat = DATA / "union_chat.txt"
mail = DATA / "mail.txt"

for p in (chars, state, player, builds, battles, guilds, user_guild, chat, mail):
    if not p.exists():
        print(f"找不到 {p}，退出")
        sys.exit(1)

for p in (chars, state, player, builds, battles, guilds, chat, mail):
    backup(p)

# 1) characters.txt：删掉所有 ai_ 账号行
lines = read(chars).splitlines(keepends=True)
out, removed_chars = [], 0
for line in lines:
    body = line.rstrip("\r\n")
    if body.startswith("ai_"):
        removed_chars += 1
        continue
    out.append(line)
write(chars, "".join(out))

# 2) ai_state.txt：只留表头（第一行非注释行）
slines = read(state).splitlines(keepends=True)
header = ""
for line in slines:
    if line.startswith("# account"):
        header = line
        break
write(state, header if header else "")

# 3) player_state.txt：行首可能是账号（ai_xxx）也可能是 uid，两者都清
plines = read(player).splitlines(keepends=True)
out, removed_player = [], 0
for line in plines:
    body = line.rstrip("\r\n")
    f = body.split("\t")
    head = f[0].strip()
    if head.startswith("ai_") or (head.isdigit() and int(head) >= AI_UID_BASE):
        removed_player += 1
        continue
    out.append(line)
write(player, "".join(out))

# 4) builds.txt：删 ai_ 行
blines = read(builds).splitlines(keepends=True)
out, removed_builds = [], 0
for line in blines:
    if line.rstrip("\r\n").startswith("ai_"):
        removed_builds += 1
        continue
    out.append(line)
write(builds, "".join(out))

# 5) battles.txt：删 ai_ 行
blines = read(battles).splitlines(keepends=True)
out, removed_battles = [], 0
for line in blines:
    if line.rstrip("\r\n").startswith("ai_"):
        removed_battles += 1
        continue
    out.append(line)
write(battles, "".join(out))

# 6) guilds.txt：成员列表里去掉 AI（uid >= AI_UID_BASE）
glines = read(guilds).splitlines(keepends=True)
out, removed_members = [], 0
for line in glines:
    body = line.rstrip("\r\n")
    f = body.split("\t")
    if len(f) >= 12 and not body.startswith("#"):
        mem = f[11].split(";")
        keep = []
        for m in mem:
            uid = m.split(":")[0]
            if uid.isdigit() and int(uid) >= AI_UID_BASE:
                removed_members += 1
                continue
            keep.append(m)
        f[11] = ";".join(keep)
        eol = "\n" if line.endswith("\n") else ""
        line = "\t".join(f) + eol
    out.append(line)
write(guilds, "".join(out))

# 7) user_guild.txt：删 ai_ 映射（否则 AI 还认为自己属于旧公会，不会再入会）
ulines = read(user_guild).splitlines(keepends=True)
out, removed_ug = [], 0
for line in ulines:
    if line.rstrip("\r\n").startswith("ai_"):
        removed_ug += 1
        continue
    out.append(line)
write(user_guild, "".join(out))

# 8) union_chat.txt / mail.txt：删 AI 相关行（ai_ 开头或含 ai_）
for p in (chat, mail):
    lines = read(p).splitlines(keepends=True)
    kept = [l for l in lines if "ai_" not in l]
    write(p, "".join(kept))
    if p == chat:
        removed_chat = len(lines) - len(kept)
    else:
        removed_mail = len(lines) - len(kept)

print(f"删除 AI 账号：characters={removed_chars} player_state={removed_player} builds={removed_builds}")
print(f"删除 AI 战报：battles={removed_battles}")
print(f"移出公会成员：{removed_members} 个；清 user_guild 映射={removed_ug}；联盟频道={removed_chat} 行；邮件={removed_mail} 行")
print("完成。启动服务后 AI 会按 data/ai_plan.txt 重新落地。")
