# S24: 把 src/exec/reply.rs（1,991 行，全部是顶层函数/常量）切成 exec/reply/ 子模块。
# 切点全部对齐「条目起始行（含其上方文档注释）」，避免注释被切走。
import os, re, sys

ROOT = r"E:\f2\fanby\server"
SRC = os.path.join(ROOT, "src", "exec", "reply.rs")
OUT = os.path.join(ROOT, "src", "exec", "reply")

lines = open(SRC, encoding="utf-8").read().split("\n")
N = len(lines)
if N < 1800:
    print("行数异常:", N); sys.exit(2)

PARTS = [
    ("report", 32,   184,  "战报行 / 战报体（cmd 10 列表与详情）"),
    ("power",  185,  221,  "势力值（MIGHT_* 表 + UserCtx::forces_power）"),
    ("user",   222,  346,  "pb_user 与登录 JSON 包"),
    ("packet", 347,  463,  "reply_pb 与请求体解析"),
    ("init",   464,  524,  "登录初始化 JSON（userGameInfo / 州列表）"),
    ("push",   525,  715,  "主动推送（世界视图、公会推送、视口落盘）"),
    ("world",  716,  1005, "世界广播与地图行拼装（城/地/雾/部队）"),
    ("map",    1006, 1512, "2008 世界视图 / 小地图 / 要塞行 / 行指纹"),
    ("shell",  1513, N,    "推送表 / 出生点 / 建筑行 / 模板替换"),
]
HEAD = (1, 31)

USE_LINE = re.compile(r"^use .*;\s*$")
IMPORTS = [
    (re.compile(r"\bHashMap\b"),  "use std::collections::HashMap;"),
    (re.compile(r"\bHashSet\b"),  "use std::collections::HashSet;"),
    (re.compile(r"\b(OnceLock|Mutex|MutexGuard)\b"), "use std::sync::{Mutex, MutexGuard, OnceLock};"),
    (re.compile(r"\bfs::"),       "use std::fs;"),
    (re.compile(r"\blog_line\b"), "use crate::gateway::http::log_line;"),
    (re.compile(r"\bpb::"),       "use crate::exec::pb;"),
]

def body(a, b):
    return lines[a - 1:b]

def decl_pub(text):
    out = []
    for ln in text:
        if re.match(r"^(fn|struct|enum|const|static|type) ", ln):
            ln = "pub(crate) " + ln
        elif re.match(r"^    fn ", ln):
            ln = "    pub(crate) " + ln.lstrip()
        out.append(ln)
    return out

def strip_uses(text):
    return [ln for ln in text if not USE_LINE.match(ln)]

os.makedirs(OUT, exist_ok=True)
written = []

root = body(*HEAD)
mods = ["", "// ---------------------------------------------------------------------------",
        "// 子模块（S24 拆分，切点对齐条目起始行）",
        "// ---------------------------------------------------------------------------",
        ""]
mods += [f"mod {name};" for name, a, b, doc in PARTS] + [""]
mods += [f"pub(crate) use {name}::*;" for name, a, b, doc in PARTS] + [""]
content = "\n".join(root + mods)
open(os.path.join(OUT, "mod.rs"), "w", encoding="utf-8", newline="\n").write(content)
written.append(("mod.rs", content.count("\n") + 1))

for name, a, b, doc in PARTS:
    text = decl_pub(body(a, b))
    kept = strip_uses(text)
    blob = "\n".join(kept)
    head = ["// " + doc, ""]
    for rx, imp in IMPORTS:
        if rx.search(blob):
            head.append(imp)
    head += ["", "use super::*;", ""]
    content = "\n".join(head + kept).rstrip("\n") + "\n"
    open(os.path.join(OUT, name + ".rs"), "w", encoding="utf-8", newline="\n").write(content)
    written.append((name + ".rs", content.count("\n")))

def norm(ln):
    ln = ln.strip()
    if ln.startswith("pub(crate) "):
        ln = ln[len("pub(crate) "):]
    return ln

src_sig = [norm(ln) for ln in lines if ln.strip() and not ln.strip().startswith("use ")]
dst_sig = []
for fn, _ in written:
    dst_sig += [norm(ln) for ln in open(os.path.join(OUT, fn), encoding="utf-8").read().split("\n") if ln.strip()]
missing = [ln for ln in src_sig if ln not in dst_sig]
if missing:
    print("丢失 %d 行，首条：%s" % (len(missing), missing[0])); sys.exit(2)

for fn, n in written:
    print(f"{fn:12} {n:5}")
print("源行数", N, "拆分完成")
os.remove(SRC)
print("已删除旧 reply.rs")
