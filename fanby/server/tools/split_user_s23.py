# S23: 把 src/logic/user.rs（2,276 行）切成 logic/user/ 子模块。
# 与 S22 同一套做法：切点落在现有分节/条目边界，条目一律开 pub(crate)，
# mod.rs 汇总再导出，旧路径 crate::logic::user::X 零改动。
import os, re, sys

ROOT = r"E:\f2\fanby\server"
SRC = os.path.join(ROOT, "src", "logic", "user.rs")
OUT = os.path.join(ROOT, "src", "logic", "user")

lines = open(SRC, encoding="utf-8").read().split("\n")
N = len(lines)
if N < 2000:
    print("行数异常:", N); sys.exit(2)

PARTS = [
    ("city",    308, 968,  "城建/资源地/征兵/结算（impl UserCtx）"),
    ("rules",   969, 1072, "建造时长与数值表（含英雄血量公式）"),
    ("born",    1073, 1242, "出生时间/新手保护/钻石（含落盘辅助）"),
    ("battle",  1243, 1595, "战报读写/PVP/战斗卡/战报体"),
    ("files",   1596, 1778, "建造队列、建筑、要塞部队的读写"),
    ("archive", 1779, N,    "UserCtx 构造、存档 load/save/row"),
]
HEAD = (1, 307)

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
        "// 子模块（S23 拆分，切点落在原文件的分节/条目边界上）",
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
    print(f"{fn:14} {n:5}")
print("源行数", N, "拆分完成")
os.remove(SRC)
print("已删除旧 user.rs")
