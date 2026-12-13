#!/usr/bin/env python3
"""清空 AI 玩家的预设/平移领地与对应旧战报，让 AI 从当前主城用 try_conquer 自己发育。

用法：
    python tools/reset_ai_lands.py [data_dir]

默认 data_dir = 本脚本上一级目录的 data/。执行前会把 characters.txt / battles.txt
原样备份为 *.bak_ai_reset_<时间戳>，不会触碰人类账号（第一列不以 ai_ 开头）。
"""
import sys
import time
from pathlib import Path

DATA = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "data"
chars = DATA / "characters.txt"
battles = DATA / "battles.txt"
ts = time.strftime("%Y%m%d_%H%M%S")


def read(p):
    with open(p, "r", encoding="utf-8", newline="") as f:
        return f.read()


def write(p, text):
    with open(p, "w", encoding="utf-8", newline="") as f:
        f.write(text)


def backup(p):
    b = p.with_name(p.name + ".bak_ai_reset_" + ts)
    write(b, read(p))
    return b


if not chars.exists() or not battles.exists():
    print(f"找不到存档文件：{chars} / {battles}")
    sys.exit(1)

state = DATA / "ai_state.txt"
guilds = DATA / "guilds.txt"
chat = DATA / "union_chat.txt"

bak_c = backup(chars)
bak_b = backup(battles)
extra = [p for p in (state, guilds, chat) if p.exists()]
for p in extra:
    backup(p)

# 1) 清空所有 ai_ 账号的领地字段（第 9 列，0-based index 8）
text = read(chars)
out = []
cleared = {}
for line in text.splitlines(keepends=True):
    body = line.rstrip("\r\n")
    if body.startswith("ai_"):
        f = body.split("\t")
        if len(f) >= 9 and f[8].strip():
            n = len([x for x in f[8].split(";") if x.strip()])
            cleared[f[0]] = n
            f[8] = ""
            eol = "\n" if line.endswith("\n") else ""
            line = "\t".join(f) + eol
    out.append(line)
write(chars, "".join(out))

# 2) 删除所有 ai_ 账号的旧战报（坐标是平移前的，与当前主城对不上）
blines = read(battles).splitlines(keepends=True)
bout = [l for l in blines if not l.startswith("ai_")]
removed = len(blines) - len(bout)
write(battles, "".join(bout))

# 3) 清掉卡住的跨州攻城指令（否则全公会一直去打够不着的远城，挤占发育）
#    ai_state.txt 第 8 列是 guild_intent
if state.exists():
    s = read(state)
    out = []
    intents = 0
    revived = 0
    for line in s.splitlines(keepends=True):
        body = line.rstrip("\r\n")
        if body.startswith("ai_"):
            f = body.split("\t")
            changed = False
            if len(f) >= 8 and f[7] != "0":
                intents += 1
                f[7] = "0"
                changed = True
            # 历史上 count 调小被停用的号，count 调回后 reconcile 不会自动激活；
            # 这里统一置 active=1（第 5 列），让全部 AI 一起发育。
            if len(f) >= 5 and f[4] == "0":
                revived += 1
                f[4] = "1"
                f[5] = "0"  # next_tick=0 → 下次 tick 立即行动
                changed = True
            if changed:
                eol = "\n" if line.endswith("\n") else ""
                line = "\t".join(f) + eol
        out.append(line)
    write(state, "".join(out))
else:
    intents = 0
    revived = 0

# 公会公告里残留的 [AI指令] attack_city 清成中性文本，避免重设 guild_intent
if guilds.exists():
    g = read(guilds)
    out = []
    notices = 0
    for line in g.splitlines(keepends=True):
        body = line.rstrip("\r\n")
        f = body.split("\t")
        if len(f) >= 7 and "[AI指令]" in f[6]:
            f[6] = "暂无指令"
            notices += 1
            eol = "\n" if line.endswith("\n") else ""
            line = "\t".join(f) + eol
        out.append(line)
    write(guilds, "".join(out))
else:
    notices = 0

# 联盟频道里残留的 [AI指令] 行直接删除（历史记录无保留价值）
if chat.exists():
    clines = read(chat).splitlines(keepends=True)
    cout = [l for l in clines if "[AI指令]" not in l]
    chat_removed = len(clines) - len(cout)
    write(chat, "".join(cout))
else:
    chat_removed = 0

print(f"备份：{bak_c.name}、{bak_b.name}" + (f" 及 {len(extra)} 个状态文件" if extra else ""))
print(f"清空领地：{cleared}")
print(f"删除 AI 旧战报：{removed} 条")
print(f"清除卡住的攻城指令：guild_intent={intents}、公会公告={notices}、频道={chat_removed} 条")
print(f"重新激活被停用的 AI：{revived} 个")
print("完成。启动服务后 AI 会从当前主城用 try_conquer 真实占领。")
