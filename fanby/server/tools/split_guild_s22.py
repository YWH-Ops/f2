# S22: 把 src/game/guild.rs（2,596 行）按已有分节切成 game/guild/ 子模块。
# 切点全部落在分节注释上，条目边界不动，避免属性/文档注释被切断。
import os, re, sys

ROOT = r"E:\f2\fanby\server"
SRC = os.path.join(ROOT, "src", "game", "guild.rs")
OUT = os.path.join(ROOT, "src", "game", "guild")

lines = open(SRC, encoding="utf-8").read().split("\n")
N = len(lines)
if N < 2500:
    print("行数异常:", N); sys.exit(2)

PARTS = [
    ("store",     300, 667, "存储读写：GuildStore + guilds.txt/user_guild.txt 读写"),
    ("pb",        668, 1071, "PB 编码器（字段号照抄 _peek/Msg.proto）+ 读类 cmd 回包"),
    ("json",      1072, 1680, "JSON 回包（写类 cmd）：加入/退出/审批/捐献/公告/编组等"),
    ("rank",      1681, 1892, "排行榜 cmd 700（个人/公会/州）"),
    ("relations", 1893, 2015, "公会关系（631/632/2131）"),
    ("members",   2016, N,    "官员/成员/编号/领地归属/同步与测试"),
]
HEAD = 1, 299

USE_LINE = re.compile(r"^use .*;\s*$")
IMPORTS = [
    (re.compile(r"\bHashMap\b"),  "use std::collections::HashMap;"),
    (re.compile(r"\b(OnceLock|Mutex|MutexGuard)\b"), "use std::sync::{Mutex, MutexGuard, OnceLock};"),
    (re.compile(r"\bfs::"),       "use std::fs;"),
    (re.compile(r"\blog_line\b"), "use crate::gateway::http::log_line;"),
    (re.compile(r"\bpb::"),       "use crate::exec::pb;"),
]

def body(a, b):
    return lines[a - 1:b]

def decl_pub(text, is_store=False):
    out = []
    for ln in text:
        if re.match(r"^(fn|struct|enum|const|static|type) ", ln):
            ln = "pub(crate) " + ln
        elif re.match(r"^    fn ", ln):
            # impl 块里的方法：跨模块要能被兄弟模块调用
            ln = "    pub(crate) " + ln.lstrip()
        if '"../../data/' in ln:
            ln = ln.replace('"../../data/', '"../../../data/')
        out.append(ln)
    return out

def strip_uses(text):
    return [ln for ln in text if not USE_LINE.match(ln)]

os.makedirs(OUT, exist_ok=True)
written = []

# ---- mod.rs：原文件头（含 use）+ 数据结构 + 子模块声明 ----
root = body(*HEAD)                      # use 行保留在 mod.rs
mods = ["", "// ---------------------------------------------------------------------------",
        "// 子模块（S22 拆分，切点落在原文件的分节注释上）",
        "// ---------------------------------------------------------------------------",
        ""]
mods += [f"mod {name};" for name, a, b, doc in PARTS]
mods += [""]
mods += [f"pub(crate) use {name}::*;" for name, a, b, doc in PARTS]
mods += [""]
content = "\n".join(root + mods)
open(os.path.join(OUT, "mod.rs"), "w", encoding="utf-8", newline="\n").write(content)
written.append(("mod.rs", content.count("\n") + 1))

# ---- 各子模块 ----
for name, a, b, doc in PARTS:
    text = decl_pub(body(a, b))
    kept = [ln for ln in text]          # 子模块里通常没有 use 行；有也重发
    blob = "\n".join(strip_uses(kept))
    head = ["// " + doc, ""]
    for rx, imp in IMPORTS:
        if rx.search(blob):
            head.append(imp)
    head += ["", "use super::*;", ""]
    content = "\n".join(head + strip_uses(kept)).rstrip("\n") + "\n"
    open(os.path.join(OUT, name + ".rs"), "w", encoding="utf-8", newline="\n").write(content)
    written.append((name + ".rs", content.count("\n")))

# ---- 校验：非空行一条不少（忽略 use 行与 pub(crate) 前缀差异）----
def norm(ln):
    ln = ln.strip()
    if ln.startswith("pub(crate) "):
        ln = ln[len("pub(crate) "):]
    return ln.replace('"../../../data/', '"../../data/')

src_sig = [norm(ln) for ln in lines if ln.strip() and not ln.strip().startswith("use ")]
dst_sig = []
for fn, _ in written:
    dst_sig += [norm(ln) for ln in open(os.path.join(OUT, fn), encoding="utf-8").read().split("\n") if ln.strip()]
missing = [ln for ln in src_sig if ln not in dst_sig]
if missing:
    print("丢失 %d 行，首条：%s" % (len(missing), missing[0])); sys.exit(2)

for fn, n in written:
    print(f"{fn:16} {n:5}")
print("源行数", N, "拆分完成")
os.remove(SRC)
print("已删除旧 guild.rs")
